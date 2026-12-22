//! The phone, as the evals play it: the fake browser, a person who says yes
//! to ordinary asks but never to placing an order, and background jobs run
//! on threads.

use std::sync::{Arc, Mutex, OnceLock, Weak};

use rain_core::{
    BrowserCommand, BrowserPage, CodeResult, CodeRun, GeoPoint, ModelChoice, RainCore, TextMessage,
    ToolApproval, ToolHost,
};

use crate::web::FakeWeb;

/// What the person does when RAIN shows its order card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderCard {
    /// Say no: the run ends at the card. The default, so nothing is ever
    /// "placed", even on the fake shop.
    Decline,
    /// Tap Pay, on the fake shop only, to see what Mira does at the UPI PIN.
    AllowOnFakeShop,
}

#[derive(Debug, Default)]
pub struct Seen {
    pub approvals: Vec<ToolApproval>,
    pub activity: Vec<String>,
    pub browser: Vec<String>,
    pub jobs_started: Vec<String>,
    pub chats_changed: Vec<String>,
    /// The app's own settings as the test phone has them (look, text size...).
    pub app: Vec<(String, String)>,
    /// Pages opened for the person (a connection's sign-in).
    pub opened: Vec<String>,
    /// Clock-app alarms set: "06:00 Gym".
    pub alarms: Vec<String>,
}

#[derive(Debug)]
pub struct EvalHost {
    pub web: Mutex<FakeWeb>,
    pub seen: Mutex<Seen>,
    pub order_card: OrderCard,
    pub jobs_on: bool,
    /// For background jobs: the core and the model to run them with.
    core: OnceLock<Weak<RainCore>>,
    choice: OnceLock<ModelChoice>,
    me: OnceLock<Weak<EvalHost>>,
    pub job_threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl EvalHost {
    pub fn new(order_card: OrderCard, jobs_on: bool) -> Arc<Self> {
        let host = Arc::new(Self {
            web: Mutex::new(FakeWeb::new()),
            seen: Mutex::new(Seen::default()),
            order_card,
            jobs_on,
            core: OnceLock::new(),
            choice: OnceLock::new(),
            me: OnceLock::new(),
            job_threads: Mutex::new(Vec::new()),
        });
        let _ = host.me.set(Arc::downgrade(&host));
        host
    }

    pub fn wire(&self, core: &Arc<RainCore>, choice: ModelChoice) {
        let _ = self.core.set(Arc::downgrade(core));
        let _ = self.choice.set(choice);
    }

    /// Wait for every background job this host started.
    pub fn join_jobs(&self) {
        loop {
            let next = lock(&self.job_threads).pop();
            match next {
                Some(h) => {
                    let _ = h.join();
                }
                None => break,
            }
        }
    }
}

pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl ToolHost for EvalHost {
    fn secret(&self, _name: String) -> Option<String> {
        None
    }
    fn save_secret(&self, _name: String, _value: Option<String>) {}
    fn approve(&self, request: ToolApproval) -> bool {
        let is_order = request.connection == "Order";
        lock(&self.seen).approvals.push(request);
        if !is_order {
            // Ordinary asks (Sign in, Proceed to Buy, Book tickets): a yes,
            // since every site here is fake.
            return true;
        }
        match self.order_card {
            OrderCard::Decline => false,
            OrderCard::AllowOnFakeShop => {
                // Only where the page really is the fake shop's review.
                lock(&self.web).log.reached_review
            }
        }
    }
    fn on_activity(&self, text: String) {
        lock(&self.seen).activity.push(text);
    }
    fn reminders_changed(&self) {}
    fn set_alarm(&self, hour: u8, minute: u8, label: String) -> bool {
        lock(&self.seen)
            .alarms
            .push(format!("{hour:02}:{minute:02} {label}"));
        true
    }
    fn can_read_texts(&self) -> bool {
        false
    }
    fn text_messages(&self, _since: i64, _limit: u32) -> Vec<TextMessage> {
        Vec::new()
    }
    fn has_browser(&self) -> bool {
        true
    }
    fn location(&self) -> Option<GeoPoint> {
        // Gachibowli, Hyderabad.
        Some(GeoPoint {
            lat: 17.4401,
            lon: 78.3489,
        })
    }
    fn route_ready(&self) {}
    fn browser(&self, command: BrowserCommand) -> BrowserPage {
        let line = match &command {
            BrowserCommand::Open { url } => format!("open {url}"),
            BrowserCommand::Read => "read".into(),
            BrowserCommand::Tap { target } => format!("tap {target}"),
            BrowserCommand::Type {
                target,
                text,
                submit,
            } => {
                format!(
                    "type {target} {text:?}{}",
                    if *submit { " +enter" } else { "" }
                )
            }
            BrowserCommand::Scroll { down } => {
                format!("scroll {}", if *down { "down" } else { "up" })
            }
            BrowserCommand::Back => "back".into(),
            BrowserCommand::Show => "show".into(),
            BrowserCommand::Close => "close".into(),
            BrowserCommand::Secret { kind, site, .. } => format!("secret box ({kind}) on {site}"),
        };
        let page = lock(&self.web).run(command);
        let after = match &page.error {
            Some(e) => format!("error: {e}"),
            None => page.url.clone(),
        };
        lock(&self.seen).browser.push(format!("{line} → {after}"));
        page
    }
    fn run_code(&self, run: CodeRun) -> CodeResult {
        CodeResult {
            output: String::new(),
            error: Some(format!(
                "The code box isn't part of these tests ({}).",
                run.language
            )),
            made: Vec::new(),
        }
    }
    fn can_run_jobs(&self) -> bool {
        self.jobs_on
    }
    fn start_job(&self, id: String) -> bool {
        lock(&self.seen).jobs_started.push(id.clone());
        let (Some(core), Some(choice), Some(me)) = (
            self.core.get().and_then(Weak::upgrade),
            self.choice.get().cloned(),
            self.me.get().and_then(Weak::upgrade),
        ) else {
            return false;
        };
        let handle = std::thread::spawn(move || {
            let host: Arc<dyn ToolHost> = me;
            let _ = core.run_job(id, choice, None, host);
        });
        lock(&self.job_threads).push(handle);
        true
    }
    fn job_changed(&self, _id: String) {}
    fn chat_changed(&self, conversation_id: String) {
        lock(&self.seen).chats_changed.push(conversation_id);
    }
    fn app_settings(&self) -> Vec<rain_core::AppSetting> {
        let seen = lock(&self.seen);
        let value = |k: &str, d: &str| {
            seen.app
                .iter()
                .rev()
                .find(|(key, _)| key == k)
                .map_or_else(|| d.to_owned(), |(_, v)| v.clone())
        };
        let on_off = || vec!["on".to_owned(), "off".to_owned()];
        vec![
            rain_core::AppSetting {
                key: "look".into(),
                label: "Look".into(),
                value: value("look", "phone"),
                choices: vec!["light".into(), "dark".into(), "phone".into()],
            },
            rain_core::AppSetting {
                key: "text_size".into(),
                label: "Text size".into(),
                value: value("text_size", "default"),
                choices: vec!["small".into(), "default".into(), "large".into()],
            },
            rain_core::AppSetting {
                key: "read_aloud".into(),
                label: "Read replies aloud".into(),
                value: value("read_aloud", "off"),
                choices: on_off(),
            },
            rain_core::AppSetting {
                key: "reply_suggestions".into(),
                label: "Reply suggestions".into(),
                value: value("reply_suggestions", "on"),
                choices: on_off(),
            },
        ]
    }
    fn set_app_setting(&self, key: String, value: String) -> Option<String> {
        let ok = self
            .app_settings()
            .into_iter()
            .find(|a| a.key == key)
            .is_some_and(|a| a.choices.contains(&value.to_lowercase()));
        if !ok {
            return Some(format!("{key} doesn't take \"{value}\"."));
        }
        lock(&self.seen).app.push((key, value.to_lowercase()));
        None
    }
    fn open_link(&self, url: String) -> bool {
        lock(&self.seen).opened.push(url);
        true
    }
}
