//! Open models the person can download and run on the phone itself.
//!
//! The list is short and checked by hand: each entry names the exact file,
//! where it comes from, its SHA-256 and its licence, so nothing else can be
//! fetched or run in its place. The app downloads the file in the background
//! into [`RainCore::set_models_dir`], then [`RainCore::install_phone_model`]
//! checks the hash before the model can be picked.
//!
//! The files run in llama.cpp, inside the core, on 64-bit phones. Replies
//! never leave the phone.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{ChatTurn, RainError, Role};

/// How a model expects its chat to be written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// Gemma 4: `<|turn>role … <turn|>`.
    Gemma4,
    /// ChatML: `<|im_start|>role … <|im_end|>` (Qwen).
    ChatMl,
}

/// One entry in the hand-checked list.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub about: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    /// Size of the file, rounded, for the list and the Wi-Fi warning.
    pub size_mb: u64,
    /// Phone memory it needs to run without the phone struggling.
    pub ram_gb: u64,
    pub licence: &'static str,
    pub licence_note: Option<&'static str>,
    pub format: Format,
    /// Sampling the makers suggest.
    pub temperature: f32,
    pub top_p: f32,
    pub min_p: f32,
    /// Whether this build's engine can run the file yet.
    pub runs_here: bool,
}

/// The models RAIN offers, checked against their makers' own pages
/// (Dec 15, 2026). Gemma 4 E2B is the pick unless the phone is short of
/// memory.
pub(crate) const CATALOG: &[Entry] = &[
    Entry {
        id: "gemma-4-e2b",
        name: "Gemma 4 E2B",
        maker: "Google",
        about: "The best all-rounder for a phone",
        url: "https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF/resolve/main/gemma-4-E2B-it-Q4_K_M.gguf",
        sha256: "740185b21d22ceb83a11c3aa62ad5842ef32c70f6096d756bbee85a1e4ec34b8",
        size_mb: 3_110,
        ram_gb: 6,
        licence: "Apache 2.0",
        licence_note: None,
        format: Format::Gemma4,
        temperature: 1.0,
        top_p: 0.95,
        min_p: 0.0,
        runs_here: true,
    },
    Entry {
        id: "qwen3.5-4b",
        name: "Qwen3.5 4B",
        maker: "Alibaba Qwen",
        about: "Sharper answers, for phones with plenty of memory",
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        size_mb: 2_740,
        ram_gb: 8,
        licence: "Apache 2.0",
        licence_note: None,
        format: Format::ChatMl,
        temperature: 0.7,
        top_p: 0.8,
        min_p: 0.0,
        runs_here: true,
    },
];

/// A model the person can download, as the picker shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PhoneModel {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub about: String,
    /// Where the app downloads the file from.
    pub url: String,
    /// Rounded size of the download, in megabytes.
    pub size_mb: u64,
    /// Phone memory it needs, in gigabytes.
    pub ram_gb: u64,
    pub licence: String,
    /// Something the person should know about the licence before downloading.
    pub licence_note: Option<String>,
    /// The file is on the phone and checked.
    pub downloaded: bool,
    /// The one to suggest for this phone.
    pub recommended: bool,
    /// This phone has the memory for it.
    pub fits: bool,
    /// This build can run it. When false, the picker shows it but offers no download.
    pub runs_here: bool,
}

pub(crate) fn entry(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|e| e.id == id)
}

/// Which model to suggest for a phone with `ram_gb` of memory.
pub(crate) fn recommended_for(ram_gb: u64) -> &'static str {
    // Gemma is the one model to suggest; Qwen needs more memory.
    let _ = ram_gb;
    "gemma-4-e2b"
}

/// Phones report a little less than the memory on the box; round up.
pub(crate) fn ram_gb(ram_bytes: u64) -> u64 {
    const GB: u64 = 1_000_000_000;
    // A "6 GB" phone tells apps about 5.5 GB.
    (ram_bytes + GB / 2) / GB
}

pub(crate) fn file_in(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.gguf"))
}

pub(crate) fn list(dir: Option<&Path>, ram_bytes: u64) -> Vec<PhoneModel> {
    let gb = ram_gb(ram_bytes);
    let pick = recommended_for(gb);
    CATALOG
        .iter()
        .map(|e| PhoneModel {
            id: e.id.into(),
            name: e.name.into(),
            maker: e.maker.into(),
            about: e.about.into(),
            url: e.url.into(),
            size_mb: e.size_mb,
            ram_gb: e.ram_gb,
            licence: e.licence.into(),
            licence_note: e.licence_note.map(str::to_owned),
            downloaded: dir.is_some_and(|d| file_in(d, e.id).is_file()),
            recommended: e.id == pick,
            fits: gb >= e.ram_gb,
            runs_here: e.runs_here && engine::AVAILABLE,
        })
        .collect()
}

fn bad(reason: impl Into<String>) -> RainError {
    RainError::InvalidInput {
        reason: reason.into(),
    }
}

/// Checks a downloaded file against the list and moves it into place.
pub(crate) fn install(dir: &Path, id: &str, downloaded: &Path) -> Result<(), RainError> {
    let entry = entry(id).ok_or_else(|| bad("RAIN doesn't know that model."))?;
    if !entry.runs_here || entry.sha256.is_empty() {
        let _ = fs::remove_file(downloaded);
        return Err(bad(format!("{} can't run in this build yet.", entry.name)));
    }
    let hash =
        sha256_of(downloaded).map_err(|e| bad(format!("Couldn't read the download: {e}")))?;
    if !hash.eq_ignore_ascii_case(entry.sha256) {
        let _ = fs::remove_file(downloaded);
        return Err(bad(format!(
            "The {} download didn't match the maker's file, so it was removed. Try again.",
            entry.name
        )));
    }
    fs::create_dir_all(dir).map_err(|e| bad(format!("Couldn't make the models folder: {e}")))?;
    let target = file_in(dir, id);
    if fs::rename(downloaded, &target).is_err() {
        // Another disk: copy, then remove the download.
        fs::copy(downloaded, &target).map_err(|e| bad(format!("Couldn't keep the model: {e}")))?;
        let _ = fs::remove_file(downloaded);
    }
    Ok(())
}

pub(crate) fn delete(dir: &Path, id: &str) -> Result<(), RainError> {
    entry(id).ok_or_else(|| bad("RAIN doesn't know that model."))?;
    let target = file_in(dir, id);
    engine::unload(&target);
    match fs::remove_file(&target) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(bad(format!("Couldn't remove the model: {e}"))),
    }
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Writes the chat the way the model was trained to read it, ending where
/// the model's reply starts, with its thinking turned off.
pub(crate) fn prompt(format: Format, instructions: &str, turns: &[ChatTurn]) -> String {
    let mut out = String::new();
    match format {
        Format::Gemma4 => {
            if !instructions.trim().is_empty() {
                out.push_str("<|turn>system\n");
                out.push_str(instructions.trim());
                out.push_str("<turn|>\n");
            }
            for turn in turns {
                let role = if turn.role == Role::Assistant {
                    "model"
                } else {
                    "user"
                };
                out.push_str("<|turn>");
                out.push_str(role);
                out.push('\n');
                out.push_str(turn.text.trim());
                out.push_str("<turn|>\n");
            }
            out.push_str("<|turn>model\n");
        }
        Format::ChatMl => {
            if !instructions.trim().is_empty() {
                out.push_str("<|im_start|>system\n");
                out.push_str(instructions.trim());
                out.push_str("<|im_end|>\n");
            }
            for turn in turns {
                let role = if turn.role == Role::Assistant {
                    "assistant"
                } else {
                    "user"
                };
                out.push_str("<|im_start|>");
                out.push_str(role);
                out.push('\n');
                out.push_str(turn.text.trim());
                out.push_str("<|im_end|>\n");
            }
            out.push_str("<|im_start|>assistant\n<think>\n\n</think>\n\n");
        }
    }
    out
}

/// Strips what the person shouldn't see: thinking the model did anyway, and
/// its turn markers.
pub(crate) fn clean(reply: &str) -> String {
    let mut text = reply.to_owned();
    for (open, close) in [("<think>", "</think>"), ("<|channel>", "<channel|>")] {
        while let Some(start) = text.find(open) {
            match text[start..].find(close) {
                Some(end) => text.replace_range(start..start + end + close.len(), ""),
                None => text.truncate(start),
            }
        }
    }
    for marker in ["<turn|>", "<|im_end|>", "<end_of_turn>", "<|endoftext|>"] {
        if let Some(at) = text.find(marker) {
            text.truncate(at);
        }
    }
    text.trim().to_owned()
}

/// Passes the reply on as it is written, holding back anything that might
/// be the start of a thinking block or a marker.
pub(crate) struct Shown {
    raw: String,
    sent: usize,
}

impl Shown {
    pub fn new() -> Self {
        Self {
            raw: String::new(),
            sent: 0,
        }
    }

    /// Adds a piece and returns the new text that's safe to show.
    pub fn push(&mut self, piece: &str) -> String {
        self.raw.push_str(piece);
        let cleaned = clean_partial(&self.raw);
        if cleaned.len() > self.sent && cleaned.is_char_boundary(self.sent) {
            let fresh = cleaned[self.sent..].to_owned();
            self.sent = cleaned.len();
            fresh
        } else {
            String::new()
        }
    }

    pub fn finish(self) -> String {
        clean(&self.raw)
    }
}

/// Like [`clean`], but leaves out a tail that could still become a marker.
fn clean_partial(raw: &str) -> String {
    let mut text = raw.to_owned();
    for (open, close) in [("<think>", "</think>"), ("<|channel>", "<channel|>")] {
        while let Some(start) = text.find(open) {
            match text[start..].find(close) {
                Some(end) => text.replace_range(start..start + end + close.len(), ""),
                None => text.truncate(start),
            }
        }
    }
    for marker in ["<turn|>", "<|im_end|>", "<end_of_turn>", "<|endoftext|>"] {
        if let Some(at) = text.find(marker) {
            text.truncate(at);
        }
    }
    // Hold back from a trailing '<' that may open a marker.
    if let Some(at) = text.rfind('<')
        && !text[at..].contains('>')
    {
        text.truncate(at);
    }
    let start = text.len() - text.trim_start().len();
    text[start..].to_owned()
}

/// Runs a downloaded model and writes a reply. `on_text` gets each new
/// piece; returning false stops the reply there.
pub(crate) fn generate(
    dir: &Path,
    id: &str,
    instructions: &str,
    turns: &[ChatTurn],
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<String, RainError> {
    let entry = entry(id).ok_or(RainError::NoLocalModel)?;
    let path = file_in(dir, id);
    if !path.is_file() {
        return Err(RainError::Model {
            reason: format!(
                "{} isn't on this phone yet. Download it in Settings.",
                entry.name
            ),
        });
    }
    if !entry.runs_here || !engine::AVAILABLE {
        return Err(RainError::Model {
            reason: format!("{} can't run on this phone.", entry.name),
        });
    }
    let mut shown = Shown::new();
    engine::run(&path, entry, instructions, turns, &mut |piece| {
        let fresh = shown.push(piece);
        fresh.is_empty() || on_text(&fresh)
    })
    .map_err(|reason| RainError::Model { reason })?;
    Ok(shown.finish())
}

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
mod engine {
    //! llama.cpp, kept loaded between replies so the next one starts quickly.

    use std::num::NonZeroU32;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    use llama_cpp_2::context::LlamaContext;
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::llama_backend::LlamaBackend;
    use llama_cpp_2::llama_batch::LlamaBatch;
    use llama_cpp_2::model::LlamaModel;
    use llama_cpp_2::model::params::LlamaModelParams;
    use llama_cpp_2::sampling::LlamaSampler;
    use llama_cpp_2::token::LlamaToken;

    use super::{Entry, prompt};
    use crate::ChatTurn;

    pub const AVAILABLE: bool = true;

    /// Room for the chat plus the reply.
    const CONTEXT: u32 = 4_096;
    /// Longest reply, in tokens.
    const MAX_REPLY: usize = 1_024;

    static BACKEND: OnceLock<Result<LlamaBackend, String>> = OnceLock::new();
    /// The model and what it last read, kept between replies so the next
    /// reply reads only what's new (the chat's start, the instructions and
    /// earlier messages, stays in the context's memory).
    struct Loaded {
        // Fields drop in order: the context borrows the model, so it goes first.
        ctx: Option<LlamaContext<'static>>,
        /// The tokens the context holds, in order.
        cached: Vec<LlamaToken>,
        path: PathBuf,
        model: Box<LlamaModel>,
    }

    /// One model in memory at a time; replies take turns.
    static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);
    /// Tokens the last reply reused from the one before (for tests).
    pub static LAST_REUSED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn backend() -> Result<&'static LlamaBackend, String> {
        BACKEND
            .get_or_init(|| {
                llama_cpp_2::send_logs_to_tracing(
                    llama_cpp_2::LogOptions::default().with_logs_enabled(false),
                );
                LlamaBackend::init().map_err(|e| format!("The on-phone engine didn't start: {e}"))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    pub fn unload(path: &Path) {
        let mut loaded = LOADED.lock().unwrap_or_else(|p| p.into_inner());
        if loaded.as_ref().is_some_and(|l| l.path == path) {
            *loaded = None;
        }
    }

    /// Threads for writing the reply and for reading the prompt. Writing is
    /// limited by memory speed, so the phone's few big cores do it best;
    /// reading uses more.
    fn threads() -> (i32, i32) {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        ((cores / 2).clamp(2, 4) as i32, cores.clamp(2, 8) as i32)
    }

    /// How many tokens at the start the two lists share.
    fn shared(a: &[LlamaToken], b: &[LlamaToken]) -> usize {
        a.iter().zip(b).take_while(|(x, y)| x == y).count()
    }

    pub fn run(
        path: &Path,
        entry: &Entry,
        instructions: &str,
        turns: &[ChatTurn],
        on_piece: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String> {
        let backend = backend()?;
        let mut guard = LOADED.lock().unwrap_or_else(|p| p.into_inner());
        if guard.as_ref().is_none_or(|l| l.path != path) {
            *guard = None; // free the old one first: phones have little memory
            let params = LlamaModelParams::default();
            let model = LlamaModel::load_from_file(backend, path, &params)
                .map_err(|e| format!("Couldn't load {}: {e}", entry.name))?;
            *guard = Some(Loaded {
                ctx: None,
                cached: Vec::new(),
                path: path.to_owned(),
                model: Box::new(model),
            });
        }
        let Some(loaded) = guard.as_mut() else {
            return Err("The model isn't loaded.".into());
        };
        if loaded.ctx.is_none() {
            let (threads, batch_threads) = threads();
            let params = LlamaContextParams::default()
                .with_n_ctx(NonZeroU32::new(CONTEXT))
                .with_n_batch(512)
                .with_n_threads(threads)
                .with_n_threads_batch(batch_threads);
            // SAFETY: the model is boxed, so it stays at one address while
            // `Loaded` lives, and `ctx` is declared before `model`, so the
            // context is dropped (and is never moved out) before the model.
            let ptr: *const LlamaModel = &raw const *loaded.model;
            let model: &'static LlamaModel = unsafe { &*ptr };
            let ctx = model
                .new_context(backend, params)
                .map_err(|e| format!("Couldn't start {}: {e}", entry.name))?;
            loaded.ctx = Some(ctx);
            loaded.cached.clear();
        }
        let model: &LlamaModel = &loaded.model;
        let vocab = model.vocab();

        // Drop the oldest turns until the chat and a reply fit.
        let room = CONTEXT as usize - MAX_REPLY;
        let mut start = 0;
        let mut tokens = loop {
            let text = prompt(entry.format, instructions, &turns[start..]);
            let tokens = vocab.tokenize(text.as_bytes(), true, true);
            if tokens.len() <= room || start + 1 >= turns.len() {
                break tokens;
            }
            start += 1;
        };
        if tokens.len() > room {
            // One message longer than the room: keep its end.
            tokens.drain(..tokens.len() - room);
        }

        let Some(ctx) = loaded.ctx.as_mut() else {
            return Err("The model isn't loaded.".into());
        };
        // Reuse what the context already read; at least the last token is
        // read again, so there's something to write the reply from.
        let mut keep = shared(&loaded.cached, &tokens).min(tokens.len() - 1);
        let removed = keep > 0
            && ctx
                .clear_kv_cache_seq(Some(0), Some(keep as u32), None)
                .unwrap_or(false);
        if !removed {
            // Some models (Qwen3.5's mixed layers) can't drop just the end.
            ctx.clear_kv_cache();
            keep = 0;
        }
        loaded.cached.truncate(keep);
        LAST_REUSED.store(keep, std::sync::atomic::Ordering::Relaxed);

        let mut batch = LlamaBatch::new(512, 1);
        let last = tokens.len() - 1;
        for chunk_start in (keep..tokens.len()).step_by(512) {
            batch.clear();
            let end = (chunk_start + 512).min(tokens.len());
            for (i, token) in tokens[chunk_start..end].iter().enumerate() {
                let pos = chunk_start + i;
                batch
                    .add(*token, pos as i32, &[0], pos == last)
                    .map_err(|e| e.to_string())?;
            }
            if let Err(e) = ctx.decode(&mut batch) {
                loaded.cached.clear();
                ctx.clear_kv_cache();
                return Err(format!("The model stopped: {e}"));
            }
            loaded.cached.extend_from_slice(&tokens[chunk_start..end]);
        }

        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(7);
        let mut sampler = LlamaSampler::chain_simple([
            LlamaSampler::penalties(model.n_vocab(), 64, 1.05, 0.0, 0.0),
            LlamaSampler::top_k(64),
            LlamaSampler::top_p(entry.top_p, 1),
            LlamaSampler::min_p(entry.min_p, 1),
            LlamaSampler::temp(entry.temperature),
            LlamaSampler::dist(seed),
        ]);

        let mut piece = Vec::with_capacity(16);
        let mut pending: Vec<u8> = Vec::new();
        for pos in (tokens.len() as i32..).take(MAX_REPLY) {
            let token = sampler.sample(ctx, batch.n_tokens() - 1);
            sampler.accept(token);
            if vocab.is_eog(token) {
                break;
            }
            piece.clear();
            vocab.token_to_piece_into(token, &mut piece, true, None);
            pending.extend_from_slice(&piece);
            // A character can span tokens: pass on only whole characters.
            let valid = match std::str::from_utf8(&pending) {
                Ok(_) => pending.len(),
                Err(e) => e.valid_up_to(),
            };
            if valid > 0 {
                let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
                pending.drain(..valid);
                if !on_piece(&text) {
                    break;
                }
            }
            batch.clear();
            batch
                .add(token, pos, &[0], true)
                .map_err(|e| e.to_string())?;
            if let Err(e) = ctx.decode(&mut batch) {
                loaded.cached.clear();
                ctx.clear_kv_cache();
                return Err(format!("The model stopped: {e}"));
            }
            loaded.cached.push(token);
        }
        Ok(())
    }
}

#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
mod engine {
    //! 32-bit phones haven't the memory for these models.

    use std::path::Path;

    use super::Entry;
    use crate::ChatTurn;

    pub const AVAILABLE: bool = false;

    pub fn unload(_path: &Path) {}

    pub fn run(
        _path: &Path,
        _entry: &Entry,
        _instructions: &str,
        _turns: &[ChatTurn],
        _on_piece: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String> {
        Err("This phone can't run downloaded models.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(role: Role, text: &str) -> ChatTurn {
        ChatTurn {
            role,
            text: text.into(),
        }
    }

    /// Run with a small ChatML model (CI uses SmolLM2 135M):
    /// `RAIN_TEST_GGUF=model.gguf cargo test -p rain-core keeps_what_it_read -- --ignored`.
    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    #[test]
    #[ignore]
    fn the_engine_keeps_what_it_read_between_replies() {
        use std::sync::atomic::Ordering;
        let path =
            std::path::PathBuf::from(std::env::var("RAIN_TEST_GGUF").expect("RAIN_TEST_GGUF"));
        let entry = entry("qwen3.5-4b").expect("a ChatML entry");
        let instructions = "You are a kind, brief helper on a phone. ".repeat(30);
        let mut turns = vec![turn(Role::User, "Say hello in five words.")];
        let mut timings = Vec::new();
        // A long chat: past the context, the oldest turns give way and the
        // engine starts over without failing.
        for round in 0..24 {
            let mut reply = String::new();
            let started = std::time::Instant::now();
            engine::run(&path, entry, &instructions, &turns, &mut |piece| {
                reply.push_str(piece);
                reply.len() < 300
            })
            .expect("reply");
            timings.push(started.elapsed());
            let reused = engine::LAST_REUSED.load(Ordering::Relaxed);
            println!(
                "round {round}: reused {reused} tokens, {:?}",
                timings[round]
            );
            if (1..6).contains(&round) {
                // The instructions and the chat so far were read once only.
                assert!(reused > 200, "round {round} reused {reused}");
            }
            turns.push(turn(Role::Assistant, reply.trim()));
            turns.push(turn(
                Role::User,
                &format!("Thanks. Now tell me one fact about the number {round}, please, in a sentence or two."),
            ));
        }
    }

    #[test]
    fn the_list_picks_by_memory() {
        let small = list(None, 3_800_000_000);
        assert!(
            small
                .iter()
                .any(|m| m.id == "gemma-4-e2b" && m.recommended && !m.fits)
        );
        assert!(small.iter().any(|m| m.id == "qwen3.5-4b" && !m.fits));
        let roomy = list(None, 7_600_000_000);
        assert!(
            roomy
                .iter()
                .any(|m| m.id == "gemma-4-e2b" && m.recommended && m.fits)
        );
        assert!(roomy.iter().any(|m| m.id == "qwen3.5-4b" && m.fits));
        assert_eq!(roomy.iter().filter(|m| m.recommended).count(), 1);
        // Only models free for paid apps are offered.
        let ids: Vec<_> = roomy.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["gemma-4-e2b", "qwen3.5-4b"]);
        assert!(
            roomy
                .iter()
                .all(|m| m.licence == "Apache 2.0" && m.runs_here)
        );
    }

    #[test]
    fn every_runnable_model_has_a_hash_and_a_maker_url() {
        for e in CATALOG.iter().filter(|e| e.runs_here) {
            assert_eq!(e.sha256.len(), 64, "{}", e.id);
            assert!(e.url.starts_with("https://huggingface.co/"), "{}", e.id);
            assert!(e.url.ends_with(".gguf"), "{}", e.id);
        }
    }

    #[test]
    fn prompts_end_where_the_reply_starts_with_thinking_off() {
        let turns = [
            turn(Role::User, "Hi"),
            turn(Role::Assistant, "Hello"),
            turn(Role::User, "Plan my day"),
        ];
        let g = prompt(Format::Gemma4, "Be brief.", &turns);
        assert!(g.starts_with("<|turn>system\nBe brief.<turn|>\n"));
        assert!(g.contains("<|turn>model\nHello<turn|>\n"));
        assert!(g.ends_with("<|turn>user\nPlan my day<turn|>\n<|turn>model\n"));
        assert!(!g.contains("<|think|>"));
        let c = prompt(Format::ChatMl, "Be brief.", &turns);
        assert!(c.starts_with("<|im_start|>system\nBe brief.<|im_end|>\n"));
        assert!(c.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"));
    }

    #[test]
    fn thinking_and_markers_never_show() {
        assert_eq!(clean("<think>hmm</think>Hello<|im_end|>"), "Hello");
        assert_eq!(clean("<|channel>thought\nx<channel|>Sure.<turn|>"), "Sure.");
        let mut shown = Shown::new();
        let mut out = String::new();
        for piece in ["<thi", "nk>plan", "</think>", "Hi", " there", "<", "turn|>"] {
            out.push_str(&shown.push(piece));
        }
        assert_eq!(out, "Hi there");
        assert_eq!(shown.finish(), "Hi there");
    }

    #[test]
    fn a_download_that_doesnt_match_is_removed() {
        let dir = std::env::temp_dir().join(format!("rain-models-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("dir");
        let part = dir.join("gemma.part");
        fs::write(&part, b"not the model").expect("write");
        let err = install(&dir, "gemma-4-e2b", &part).expect_err("hash differs");
        assert!(err.to_string().contains("didn't match"));
        assert!(!part.exists());
        assert!(!file_in(&dir, "gemma-4-e2b").exists());
        assert!(install(&dir, "something-else", &part).is_err());
        delete(&dir, "gemma-4-e2b").expect("deleting what isn't there is fine");
        let _ = fs::remove_dir_all(&dir);
    }
}
