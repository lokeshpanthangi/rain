//! The phone core end to end: storage, memory, routines, and model calls
//! against a tiny local HTTP server that replays recorded replies, so no
//! test ever reaches a paid API.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use rain_core::{
    ChatTurn, LocalModel, ModelChoice, Provider, RainCore, RainError, ReplyListener, Role,
};

// --- helpers -----------------------------------------------------------------

fn core() -> (Arc<RainCore>, tempdir::Dir) {
    let dir = tempdir::Dir::new();
    let core = RainCore::open(dir.path("rain.db")).expect("open");
    (core, dir)
}

mod tempdir {
    /// A folder removed when dropped.
    pub struct Dir(std::path::PathBuf);

    impl Dir {
        pub fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "rain-core-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or_default()
            ));
            std::fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }

        pub fn path(&self, name: &str) -> String {
            self.0.join(name).to_string_lossy().into_owned()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Collects what the core streams. Stops after `stop_after` pieces if set.
#[derive(Default)]
struct Collect {
    pieces: Mutex<Vec<String>>,
    stop_after: Option<usize>,
}

impl ReplyListener for Collect {
    fn on_text(&self, text: String) -> bool {
        let mut pieces = self.pieces.lock().expect("lock");
        pieces.push(text);
        self.stop_after.is_none_or(|n| pieces.len() < n)
    }
}

impl Collect {
    fn joined(&self) -> String {
        self.pieces.lock().expect("lock").concat()
    }
}

fn echo() -> ModelChoice {
    ModelChoice {
        provider: Provider::Echo,
        model: String::new(),
        api_key: None,
        base_url: None,
    }
}

/// Serves one HTTP response, then hands back the request it got.
fn serve_once(status: &str, headers: &[(&str, &str)], body: &str) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let mut response = format!("HTTP/1.1 {status}\r\nconnection: close\r\n");
    for (name, value) in headers {
        response.push_str(&format!("{name}: {value}\r\n"));
    }
    response.push_str(&format!("content-length: {}\r\n\r\n{body}", body.len()));
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        let mut head = String::new();
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("read");
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = v.trim().parse().expect("length");
            }
            head.push_str(&line);
            if line == "\r\n" || line.is_empty() {
                break;
            }
        }
        let mut body = vec![0u8; length];
        reader.read_exact(&mut body).expect("body");
        let mut stream = stream;
        stream.write_all(response.as_bytes()).expect("write");
        head + &String::from_utf8_lossy(&body)
    });
    (base, handle)
}

fn sse(events: &[&str]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

const CLAUDE_REPLY: &[&str] = &[
    r#"{"type":"message_start","message":{"usage":{"input_tokens":1000,"cache_read_input_tokens":0,"output_tokens":1}}}"#,
    r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}"#,
    r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" there"}}"#,
    r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2000}}"#,
    r#"{"type":"message_stop"}"#,
];

fn claude(base: &str) -> ModelChoice {
    ModelChoice {
        provider: Provider::Anthropic,
        model: String::new(),
        api_key: Some("sk-ant-test".into()),
        base_url: Some(base.into()),
    }
}

// --- chats ---------------------------------------------------------------------

#[test]
fn chats_are_made_named_listed_and_deleted() {
    let (core, _dir) = core();
    let first = core.create_conversation().expect("create");
    let second = core.create_conversation().expect("create");
    assert_eq!(first.title, "New chat");

    core.rename_conversation(first.id.clone(), "  Groceries ".into())
        .expect("rename");
    let list = core.list_conversations().expect("list");
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|c| c.title == "Groceries"));

    assert!(matches!(
        core.rename_conversation(first.id.clone(), " ".into()),
        Err(RainError::InvalidInput { .. })
    ));
    core.delete_conversation(second.id.clone()).expect("delete");
    assert!(matches!(
        core.delete_conversation(second.id.clone()),
        Err(RainError::NotFound)
    ));
    assert!(matches!(core.messages(second.id), Err(RainError::NotFound)));
    assert_eq!(core.list_conversations().expect("list").len(), 1);
}

#[test]
fn echo_replies_stream_and_both_sides_are_saved() {
    let (core, _dir) = core();
    let chat = core.create_conversation().expect("create");
    let listener = Arc::new(Collect::default());
    let reply = core
        .send_message(
            chat.id.clone(),
            "Plan the weekend\nwith details".into(),
            echo(),
            listener.clone(),
            None,
        )
        .expect("send");
    assert_eq!(reply.role, Role::Assistant);
    assert_eq!(listener.joined(), reply.text);
    assert!(reply.text.starts_with("You said: Plan the weekend"));

    let messages = core.messages(chat.id.clone()).expect("messages");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, Role::User);
    assert_eq!(messages[1].model.as_deref(), Some("echo"));

    let list = core.list_conversations().expect("list");
    assert_eq!(list[0].title, "Plan the weekend");
    assert!(
        list[0]
            .preview
            .as_deref()
            .is_some_and(|p| p.starts_with("You said"))
    );

    // Echo isn't a model call, so it isn't counted.
    assert_eq!(core.usage_since(0).expect("usage").calls, 0);
}

#[test]
fn blank_messages_and_unknown_chats_are_refused() {
    let (core, _dir) = core();
    let chat = core.create_conversation().expect("create");
    let listener = Arc::new(Collect::default());
    assert!(matches!(
        core.send_message(chat.id, "   ".into(), echo(), listener.clone(), None),
        Err(RainError::InvalidInput { .. })
    ));
    assert!(matches!(
        core.send_message("nope".into(), "hi".into(), echo(), listener, None),
        Err(RainError::NotFound)
    ));
}

#[test]
fn stopping_a_reply_keeps_what_arrived() {
    let (core, _dir) = core();
    let chat = core.create_conversation().expect("create");
    let listener = Arc::new(Collect {
        stop_after: Some(2),
        ..Collect::default()
    });
    let reply = core
        .send_message(chat.id, "one two three".into(), echo(), listener, None)
        .expect("send");
    assert_eq!(reply.text, "You said:");
}

// --- cloud models --------------------------------------------------------------

#[test]
fn claude_replies_stream_with_memory_in_the_instructions_and_usage_counted() {
    let (core, _dir) = core();
    core.add_memory("I like short answers".into())
        .expect("note");
    let chat = core.create_conversation().expect("create");
    let (base, server) = serve_once(
        "200 OK",
        &[("content-type", "text/event-stream")],
        &sse(CLAUDE_REPLY),
    );
    let listener = Arc::new(Collect::default());
    let reply = core
        .send_message(chat.id, "hi".into(), claude(&base), listener.clone(), None)
        .expect("send");
    assert_eq!(reply.text, "Hello there");
    assert_eq!(listener.joined(), "Hello there");
    assert_eq!(reply.model.as_deref(), Some("claude-haiku-5-5"));

    let request = server.join().expect("server");
    assert!(request.starts_with("POST /v1/messages "));
    let lower = request.to_ascii_lowercase();
    assert!(lower.contains("x-api-key: sk-ant-test"));
    assert!(lower.contains("anthropic-version: 2026-10-21"));
    assert!(request.contains("I like short answers"));
    assert!(request.contains(r#""stream":true"#), "{request}");

    // Haiku 5.5: 1000 input at $0.10/M plus 2000 output at $0.50/M = $0.0011.
    let usage = core.usage_since(0).expect("usage");
    assert_eq!(usage.calls, 1);
    assert_eq!(usage.input_tokens, 1000);
    assert_eq!(usage.output_tokens, 2000);
    assert_eq!(usage.cost_micro_usd, 1100);
    assert_eq!(usage.unpriced_calls, 0);
}

#[test]
fn openai_compatible_servers_stream_too() {
    let (core, _dir) = core();
    let chat = core.create_conversation().expect("create");
    let body = sse(&[
        r#"{"choices":[{"delta":{"content":"Hi"}}]}"#,
        r#"{"choices":[{"delta":{"content":"!"},"finish_reason":"stop"}]}"#,
        r#"{"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":2}}"#,
        "[DONE]",
    ]);
    let (base, server) = serve_once("200 OK", &[("content-type", "text/event-stream")], &body);
    let choice = ModelChoice {
        provider: Provider::OpenAi,
        model: "home-model".into(),
        api_key: None,
        base_url: Some(format!("{base}/v1")),
    };
    let reply = core
        .send_message(
            chat.id,
            "hello".into(),
            choice,
            Arc::new(Collect::default()),
            None,
        )
        .expect("send");
    assert_eq!(reply.text, "Hi!");
    let request = server.join().expect("server");
    assert!(request.starts_with("POST /v1/chat/completions "));
    assert!(request.contains(r#""max_tokens""#));

    // A model with no known price is counted but not costed.
    let usage = core.usage_since(0).expect("usage");
    assert_eq!(usage.calls, 1);
    assert_eq!(usage.unpriced_calls, 1);
    assert_eq!(usage.cost_micro_usd, 0);
}

#[test]
fn rate_limits_come_back_with_the_wait() {
    let (core, _dir) = core();
    let chat = core.create_conversation().expect("create");
    let (base, _server) = serve_once(
        "429 Too Many Requests",
        &[("retry-after", "7"), ("content-type", "application/json")],
        r#"{"type":"error","error":{"type":"rate_limit_error","message":"slow down"}}"#,
    );
    let err = core
        .send_message(
            chat.id.clone(),
            "hi".into(),
            claude(&base),
            Arc::new(Collect::default()),
            None,
        )
        .expect_err("limited");
    match err {
        RainError::RateLimited {
            message,
            retry_after_secs,
        } => {
            assert!(message.contains("slow down"));
            assert_eq!(retry_after_secs, Some(7));
        }
        other => panic!("expected a rate limit, got {other:?}"),
    }
    // The person's message stays, so they can send again.
    assert_eq!(core.messages(chat.id).expect("messages").len(), 1);
}

#[test]
fn a_missing_key_or_model_is_explained() {
    let (core, _dir) = core();
    let chat = core.create_conversation().expect("create");
    let no_key = ModelChoice {
        provider: Provider::Anthropic,
        model: String::new(),
        api_key: Some("  ".into()),
        base_url: None,
    };
    let err = core
        .send_message(
            chat.id.clone(),
            "hi".into(),
            no_key,
            Arc::new(Collect::default()),
            None,
        )
        .expect_err("no key");
    assert!(err.to_string().contains("Anthropic key"));

    let no_model = ModelChoice {
        provider: Provider::Gemini,
        model: String::new(),
        api_key: Some("k".into()),
        base_url: None,
    };
    let err = core
        .send_message(
            chat.id,
            "hi".into(),
            no_model,
            Arc::new(Collect::default()),
            None,
        )
        .expect_err("no model");
    assert!(err.to_string().contains("model name"));
}

// --- on-device model -------------------------------------------------------------

struct FakeLocal {
    available: bool,
    seen: Mutex<Option<(String, Vec<ChatTurn>)>>,
}

impl LocalModel for FakeLocal {
    fn is_available(&self) -> bool {
        self.available
    }

    fn generate(
        &self,
        instructions: String,
        turns: Vec<ChatTurn>,
        listener: Arc<dyn ReplyListener>,
    ) -> Result<String, RainError> {
        *self.seen.lock().expect("lock") = Some((instructions, turns));
        listener.on_text("From ".into());
        listener.on_text("the phone".into());
        Ok("From the phone".into())
    }
}

#[test]
fn the_phones_own_model_gets_instructions_and_turns() {
    let (core, _dir) = core();
    core.add_memory("My cat is Miso".into()).expect("note");
    let chat = core.create_conversation().expect("create");
    let local = Arc::new(FakeLocal {
        available: true,
        seen: Mutex::new(None),
    });
    let on_device = ModelChoice {
        provider: Provider::OnDevice,
        model: String::new(),
        api_key: None,
        base_url: None,
    };
    let listener = Arc::new(Collect::default());
    let reply = core
        .send_message(
            chat.id,
            "hi".into(),
            on_device.clone(),
            listener.clone(),
            Some(local.clone()),
        )
        .expect("send");
    assert_eq!(reply.text, "From the phone");
    assert_eq!(listener.joined(), "From the phone");
    let (instructions, turns) = local.seen.lock().expect("lock").clone().expect("called");
    assert!(instructions.contains("My cat is Miso"));
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].role, Role::User);
    // Counted as a call, at no cost.
    let usage = core.usage_since(0).expect("usage");
    assert_eq!(
        (usage.calls, usage.cost_micro_usd, usage.unpriced_calls),
        (1, 0, 0)
    );

    let unavailable = Arc::new(FakeLocal {
        available: false,
        seen: Mutex::new(None),
    });
    let chat = core.create_conversation().expect("create");
    assert!(matches!(
        core.send_message(
            chat.id.clone(),
            "hi".into(),
            on_device.clone(),
            Arc::new(Collect::default()),
            Some(unavailable)
        ),
        Err(RainError::NoLocalModel)
    ));
    assert!(matches!(
        core.send_message(
            chat.id,
            "hi".into(),
            on_device,
            Arc::new(Collect::default()),
            None
        ),
        Err(RainError::NoLocalModel)
    ));
}

#[test]
fn turns_alternate_even_after_a_failed_reply() {
    let (core, _dir) = core();
    let chat = core.create_conversation().expect("create");
    // A rate-limited first try leaves the person's message without a reply.
    let (base, _s) = serve_once("429 Too Many Requests", &[], "{}");
    let _ = core.send_message(
        chat.id.clone(),
        "first".into(),
        claude(&base),
        Arc::new(Collect::default()),
        None,
    );

    let local = Arc::new(FakeLocal {
        available: true,
        seen: Mutex::new(None),
    });
    let on_device = ModelChoice {
        provider: Provider::OnDevice,
        model: String::new(),
        api_key: None,
        base_url: None,
    };
    core.send_message(
        chat.id,
        "second".into(),
        on_device,
        Arc::new(Collect::default()),
        Some(local.clone()),
    )
    .expect("send");
    let (_, turns) = local.seen.lock().expect("lock").clone().expect("called");
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].text, "first\n\nsecond");
}

// --- memory ------------------------------------------------------------------------

#[test]
fn memory_notes_are_kept_searched_and_changed() {
    let (core, _dir) = core();
    let tea = core
        .add_memory("Prefers green tea in the morning".into())
        .expect("add");
    core.add_memory("Sister's birthday is in March".into())
        .expect("add");
    assert_eq!(core.memory_notes().expect("notes").len(), 2);

    let found = core.search_memory("tea".into()).expect("search");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, tea.id);
    // Prefix match, and odd characters don't break the search.
    assert_eq!(core.search_memory("birth".into()).expect("search").len(), 1);
    assert!(
        core.search_memory("\"(*".into())
            .expect("search")
            .is_empty()
    );

    core.update_memory(tea.id.clone(), "Prefers coffee now".into())
        .expect("update");
    assert!(core.search_memory("tea".into()).expect("search").is_empty());
    assert_eq!(
        core.search_memory("coffee".into()).expect("search").len(),
        1
    );

    core.delete_memory(tea.id.clone()).expect("delete");
    assert!(
        core.search_memory("coffee".into())
            .expect("search")
            .is_empty()
    );
    assert!(matches!(
        core.delete_memory(tea.id),
        Err(RainError::NotFound)
    ));
    assert!(
        core.current_instructions()
            .expect("instructions")
            .contains("Sister's birthday")
    );
}

// --- routines ------------------------------------------------------------------------

#[test]
fn routines_come_due_run_into_their_own_chat_and_move_on() {
    let (core, _dir) = core();
    assert!(matches!(
        core.add_routine("Too often".into(), "x".into(), 5),
        Err(RainError::InvalidInput { .. })
    ));
    let routine = core
        .add_routine("Morning plan".into(), "What should I do today?".into(), 60)
        .expect("add");
    let soon = routine.next_run_at;
    assert!(core.due_routines(soon - 1).expect("due").is_empty());
    assert_eq!(core.due_routines(soon).expect("due").len(), 1);

    let reply = core
        .run_routine(
            routine.id.clone(),
            echo(),
            Arc::new(Collect::default()),
            None,
        )
        .expect("run");
    assert!(reply.text.contains("What should I do today?"));

    let after = core.routines().expect("routines").remove(0);
    let chat = after.conversation_id.clone().expect("chat made");
    assert!(after.last_run_at.is_some());
    assert_eq!(
        after.next_run_at,
        after.last_run_at.unwrap_or_default() + 3600
    );
    let list = core.list_conversations().expect("list");
    assert_eq!(list[0].title, "Morning plan");

    // The second run reuses the chat.
    core.run_routine(
        routine.id.clone(),
        echo(),
        Arc::new(Collect::default()),
        None,
    )
    .expect("run");
    assert_eq!(core.messages(chat).expect("messages").len(), 4);

    // Switched off, it's never due.
    core.update_routine(
        routine.id.clone(),
        "Morning plan".into(),
        "Plan".into(),
        60,
        false,
    )
    .expect("update");
    assert!(core.due_routines(i64::MAX).expect("due").is_empty());
    core.delete_routine(routine.id).expect("delete");
    assert!(core.routines().expect("routines").is_empty());
}

// --- settings ----------------------------------------------------------------------

#[test]
fn settings_keep_preferences_but_never_keys() {
    let (core, _dir) = core();
    assert_eq!(core.setting("provider".into()).expect("read"), None);
    core.set_setting("provider".into(), "anthropic".into())
        .expect("set");
    core.set_setting("provider".into(), "gemini".into())
        .expect("set");
    assert_eq!(
        core.setting("provider".into()).expect("read").as_deref(),
        Some("gemini")
    );
    assert!(matches!(
        core.set_setting("anthropic_api_key".into(), "sk".into()),
        Err(RainError::InvalidInput { .. })
    ));
}

#[test]
fn data_survives_reopening_the_file() {
    let dir = tempdir::Dir::new();
    let path = dir.path("rain.db");
    {
        let core = RainCore::open(path.clone()).expect("open");
        core.add_memory("kept".into()).expect("add");
    }
    let core = RainCore::open(path).expect("reopen");
    assert_eq!(core.memory_notes().expect("notes")[0].text, "kept");
}
