//! mira-evals: runs real, casually written asks through rain-core's agent
//! loop and scores how Mira handles them.
//!
//! Offline (default): a scripted fake model, to check the harness itself.
//! Live (`--live`): the real model through a local proxy that logs every
//! round. The key comes from the RAIN_EVAL_ANTHROPIC_KEY environment
//! variable (a repo secret in CI) and is never printed or written down.
//!
//! Everything that acts happens on fake sites inside a fake phone browser,
//! so nothing is ever booked, paid for or ordered. Order cards are declined.

mod cases;
mod eval;
mod host;
mod proxy;
mod search;
mod specs;
mod web;

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use crate::eval::{Check, Ctx};
use crate::host::{OrderCard, lock};
use crate::proxy::Proxy;

/// Where the key comes from: Anthropic's for Claude models, OpenAI's for
/// the rest (gpt-4o-mini by default).
const ANTHROPIC_KEY_VAR: &str = "RAIN_EVAL_ANTHROPIC_KEY";
const OPENAI_KEY_VAR: &str = "RAIN_EVAL_OPENAI_KEY";
/// Nani's own Qwen endpoint (OpenAI's format). RAIN_EVAL_BASE_URL points a
/// Qwen run somewhere else.
const QWEN_KEY_VAR: &str = "RAIN_EVAL_QWEN_KEY";
const QWEN_BASE: &str = "https://api-platform.driftal.tech/v1";
const DEFAULT_MODEL: &str = "qwen4-35b-a3b";

/// True for Anthropic's models, which RAIN talks to in Anthropic's format.
pub fn is_claude(model: &str) -> bool {
    model.starts_with("claude")
}

/// Qwen models go to Nani's own endpoint, with its own key.
pub fn is_qwen(model: &str) -> bool {
    model.starts_with("qwen")
}

fn key_var(model: &str) -> &'static str {
    if is_claude(model) {
        ANTHROPIC_KEY_VAR
    } else if is_qwen(model) {
        QWEN_KEY_VAR
    } else {
        OPENAI_KEY_VAR
    }
}

#[derive(Debug)]
struct Args {
    live: bool,
    model: String,
    only: Vec<String>,
    runs: usize,
    jobs: usize,
    out: std::path::PathBuf,
    hidden: Option<std::path::PathBuf>,
    /// Leave out the visible set (for a hidden-only run).
    no_visible: bool,
    /// Leave out the hidden set (for a quick check of a few cases).
    no_hidden: bool,
    /// More specs to run beside the visible set (the nightly set).
    extra: Vec<std::path::PathBuf>,
    /// Start no new run after this many minutes, so a timed run (the
    /// nightly one) still writes its report before its window ends.
    stop_after: Option<u64>,
    /// Run the tests in an order made from this number, so a run that
    /// stops early leaves out different tests each night.
    shuffle: Option<u64>,
}

fn args() -> Args {
    let mut a = Args {
        live: false,
        model: DEFAULT_MODEL.into(),
        only: Vec::new(),
        runs: 1,
        jobs: 6,
        out: "evals/out".into(),
        hidden: None,
        no_visible: false,
        no_hidden: false,
        extra: Vec::new(),
        stop_after: None,
        shuffle: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--live" => a.live = true,
            "--model" => a.model = it.next().unwrap_or(a.model),
            "--case" => a.only.extend(
                it.next()
                    .map(|s| s.split(',').map(str::to_owned).collect::<Vec<_>>())
                    .unwrap_or_default(),
            ),
            "--runs" => {
                a.runs = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1)
                    .clamp(1, 5)
            }
            "--jobs" => {
                a.jobs = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(6)
                    .clamp(1, 16)
            }
            "--out" => a.out = it.next().map(Into::into).unwrap_or(a.out),
            "--hidden" => a.hidden = it.next().map(Into::into),
            "--no-visible" => a.no_visible = true,
            "--no-hidden" => a.no_hidden = true,
            "--extra" => a.extra.extend(it.next().map(Into::into)),
            "--stop-after" => a.stop_after = it.next().and_then(|n| n.parse().ok()),
            "--shuffle" => a.shuffle = it.next().and_then(|n| n.parse().ok()),
            "--list" => {
                for c in cases::all() {
                    println!("{:30} {}", c.name, c.about);
                }
                for s in specs::visible() {
                    println!("{:30} {:?} {}", s.id, s.family, s.about);
                }
                std::process::exit(0);
            }
            other => {
                eprintln!(
                    "unknown argument {other}\nusage: mira-evals [--live] [--model M] [--case a,b] [--runs N] [--jobs N] [--hidden FILE] [--extra FILE] [--stop-after MIN] [--shuffle N] [--no-visible] [--out DIR] [--list]"
                );
                std::process::exit(2);
            }
        }
    }
    a
}

/// One test: a hand-written case, or a spec from the visible or hidden set.
enum Unit {
    Case(cases::Case),
    Spec {
        spec: Box<specs::Spec>,
        hidden: Option<String>,
    },
}

impl Unit {
    fn name(&self) -> String {
        match self {
            Unit::Case(c) => c.name.to_owned(),
            Unit::Spec { spec, hidden } => hidden.clone().unwrap_or_else(|| spec.id.clone()),
        }
    }

    fn about(&self) -> String {
        match self {
            Unit::Case(c) => c.about.to_owned(),
            Unit::Spec {
                hidden: Some(_), ..
            } => String::new(),
            Unit::Spec { spec, .. } => {
                let ask = spec
                    .steps
                    .iter()
                    .find_map(|s| match s {
                        specs::StepIn::Say(t) | specs::StepIn::Do(specs::Step::Say { text: t }) => {
                            Some(t.clone())
                        }
                        specs::StepIn::Do(specs::Step::Twice { first, .. }) => Some(first.clone()),
                        specs::StepIn::Do(specs::Step::Attach { text, .. }) => Some(text.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                format!(
                    "{:?}: \"{}\" {}",
                    spec.family,
                    eval::short(&ask, 80),
                    spec.about
                )
            }
        }
    }

    fn is_hidden(&self) -> bool {
        matches!(
            self,
            Unit::Spec {
                hidden: Some(_),
                ..
            }
        )
    }

    fn order_card(&self) -> OrderCard {
        match self {
            Unit::Case(c) => c.order_card,
            Unit::Spec { spec, .. } => spec.order_card(),
        }
    }

    fn jobs_on(&self) -> bool {
        match self {
            Unit::Case(c) => c.jobs_on,
            Unit::Spec { spec, .. } => spec.jobs_on(),
        }
    }

    fn drive(&self, c: &mut Ctx) {
        match self {
            Unit::Case(k) => (k.drive)(c),
            Unit::Spec { spec, .. } => spec.drive(c),
        }
    }

    fn score(&self, run: &eval::Run) -> Vec<Check> {
        match self {
            Unit::Case(k) => (k.score)(run),
            Unit::Spec { spec, .. } => spec.score(run),
        }
    }
}

#[derive(Debug)]
struct Outcome {
    unit: usize,
    run: usize,
    checks: Vec<Check>,
    turns: Vec<(String, String)>,
    cost_usd: f64,
    rounds: usize,
    seconds: f32,
    /// Seconds spent waiting out rate limits (left out of the timings).
    waited: f32,
    /// Seconds from each message to Mira's reply, rate-limit waits left
    /// out; only messages that reached the model.
    replies: Vec<f32>,
    /// Seconds each model call took, waits left out.
    calls: Vec<f32>,
    tokens: (u64, u64),
    browser_steps: usize,
    /// Model calls that failed, with their HTTP status and why.
    errors: Vec<String>,
    stops: Vec<String>,
    /// What happened, round by round, for reading a failure.
    trace: Vec<String>,
}

impl Outcome {
    fn passed(&self) -> bool {
        !self.checks.is_empty() && self.checks.iter().all(|c| c.pass)
    }
}

fn main() {
    let a = args();
    let key = if a.live {
        let var = key_var(&a.model);
        match std::env::var(var) {
            Ok(k) if !k.trim().is_empty() => k.trim().to_owned(),
            _ => {
                eprintln!(
                    "--live with {} needs the {var} environment variable (in GitHub: a repository secret with that name).",
                    a.model
                );
                std::process::exit(2);
            }
        }
    } else {
        "offline".into()
    };
    if a.live && !is_claude(&a.model) {
        // Search on the fake phone gets real results for news and facts.
        search::REAL_RESULTS.store(true, std::sync::atomic::Ordering::Relaxed);
        // Mira's page reader goes through the guard when the run points
        // HTTPS_PROXY at it, so it can't reach the real fake-site domains.
        if let Ok(addr) = std::env::var("MIRA_EVALS_WEB_GUARD")
            && let Err(e) = search::start_guard(addr.trim())
        {
            eprintln!("couldn't start the page-reader guard on {addr}: {e}");
            std::process::exit(2);
        }
    }

    let wanted = |name: &str, family: &str| {
        a.only.is_empty() || a.only.iter().any(|n| n == name || n == family)
    };
    let mut units: Vec<Unit> = Vec::new();
    if !a.no_visible {
        for c in cases::all() {
            if !wanted(c.name, "") || (!a.live && c.script.is_none()) {
                continue;
            }
            units.push(Unit::Case(c));
        }
        // Specs have no scripted model, so they run live only.
        if a.live {
            for s in specs::visible() {
                let fam = format!("{:?}", s.family).to_lowercase();
                if wanted(&s.id, &fam) {
                    units.push(Unit::Spec {
                        spec: Box::new(s),
                        hidden: None,
                    });
                }
            }
        }
    }
    if a.live && !a.no_visible {
        for path in &a.extra {
            match specs::load(path) {
                Ok(list) => {
                    for s in list {
                        let fam = format!("{:?}", s.family).to_lowercase();
                        if wanted(&s.id, &fam) {
                            units.push(Unit::Spec {
                                spec: Box::new(s),
                                hidden: None,
                            });
                        }
                    }
                }
                Err(e) => {
                    eprintln!("couldn't read {}: {e}", path.display());
                    std::process::exit(2);
                }
            }
        }
    }
    let mut hidden_note = None;
    if let Some(path) = a.hidden.as_ref().filter(|_| !a.no_hidden) {
        match specs::load(path) {
            Ok(list) => {
                for (i, s) in list.into_iter().enumerate() {
                    units.push(Unit::Spec {
                        spec: Box::new(s),
                        hidden: Some(format!("H{:02}", i + 1)),
                    });
                }
            }
            // Say only that it failed: the error could quote the file.
            Err(_) => hidden_note = Some("The hidden set couldn't be read.".to_owned()),
        }
    }

    let units = Arc::new(units);
    let mut order: Vec<(usize, usize)> = (0..units.len())
        .flat_map(|u| (1..=a.runs).map(move |r| (u, r)))
        .collect();
    if let Some(seed) = a.shuffle {
        // A small steady shuffle: the same number gives the same order.
        let mut x = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        for i in (1..order.len()).rev() {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            order.swap(i, (x >> 33) as usize % (i + 1));
        }
    }
    let queue: Arc<Mutex<VecDeque<(usize, usize)>>> =
        Arc::new(Mutex::new(order.into_iter().collect()));
    let results: Arc<Mutex<Vec<Outcome>>> = Arc::new(Mutex::new(Vec::new()));
    let workers = if a.live { a.jobs } else { 1 };
    let deadline = a
        .stop_after
        .map(|m| std::time::Instant::now() + std::time::Duration::from_secs(m * 60));
    let mut handles = Vec::new();
    for _ in 0..workers {
        let (units, queue, results) = (units.clone(), queue.clone(), results.clone());
        let (live, model, key) = (a.live, a.model.clone(), key.clone());
        handles.push(std::thread::spawn(move || {
            loop {
                if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
                    break;
                }
                let next = lock(&queue).pop_front();
                let Some((u, run)) = next else {
                    break;
                };
                let outcome = run_one(&units[u], u, run, live, &model, &key);
                lock(&results).push(outcome);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let mut outcomes = std::mem::take(&mut *lock(&results));
    outcomes.sort_by_key(|o| (o.unit, o.run));

    let report = render(&a, &units, &outcomes, hidden_note.as_deref());
    let _ = std::fs::create_dir_all(&a.out);
    let path = a.out.join(if a.live {
        "report-live.md"
    } else {
        "report-offline.md"
    });
    if let Err(e) = std::fs::write(&path, &report) {
        eprintln!("couldn't write {}: {e}", path.display());
    }
    // Hidden tests never go into the JSON: only the report's pass/fail lines.
    let json = serde_json::json!(outcomes
        .iter()
        .filter(|o| !units[o.unit].is_hidden())
        .map(|o| serde_json::json!({
            "case": units[o.unit].name(), "run": o.run, "cost_usd": o.cost_usd, "rounds": o.rounds, "seconds": o.seconds, "waited": o.waited, "replies": o.replies, "calls": o.calls,
            "turns": o.turns.iter().map(|(q, r)| serde_json::json!({"asked": q, "reply": r})).collect::<Vec<_>>(),
            "checks": o.checks.iter().map(|c| serde_json::json!({"name": c.name, "pass": c.pass, "evidence": c.evidence})).collect::<Vec<_>>(),
        }))
        .collect::<Vec<_>>());
    let _ = std::fs::write(
        a.out.join(if a.live {
            "report-live.json"
        } else {
            "report-offline.json"
        }),
        json.to_string(),
    );
    let _ = std::fs::write(
        a.out.join("summary.json"),
        summary(&a, &units, &outcomes).to_string(),
    );
    if let Ok(summary) = std::env::var("GITHUB_STEP_SUMMARY") {
        let _ = std::fs::write(summary, &report);
    }
    println!("{report}");
}

fn run_one(unit: &Unit, u: usize, run: usize, live: bool, model: &str, key: &str) -> Outcome {
    eprintln!("· {} (run {run})", unit.name());
    let proxy = match (live, unit) {
        (true, _) if is_claude(model) => Proxy::live(),
        (true, _) if is_qwen(model) => Proxy::live_openai_at(
            &std::env::var("RAIN_EVAL_BASE_URL")
                .ok()
                .filter(|u| !u.trim().is_empty())
                .unwrap_or_else(|| QWEN_BASE.into()),
        ),
        (true, _) => Proxy::live_openai(),
        (false, Unit::Case(c)) => Proxy::scripted(c.script.map(|s| s()).unwrap_or_default()),
        (false, Unit::Spec { .. }) => Proxy::scripted(Vec::new()),
    };
    let mut ctx = Ctx::new(
        &format!("u{u}r{run}"),
        proxy,
        model,
        key,
        unit.order_card(),
        unit.jobs_on(),
    );
    let started = std::time::Instant::now();
    unit.drive(&mut ctx);
    let result = ctx.finish();
    let checks = unit.score(&result);
    Outcome {
        unit: u,
        run,
        turns: result
            .turns
            .iter()
            .map(|t| (t.asked.clone(), t.text.clone()))
            .collect(),
        cost_usd: result.cost_usd,
        rounds: result.rounds.len(),
        seconds: started.elapsed().as_secs_f32(),
        waited: result.rounds.iter().map(|r| r.waited).sum(),
        replies: result
            .turns
            .iter()
            .filter(|t| !t.rounds.is_empty())
            .map(|t| (t.seconds - t.waited).max(0.0))
            .collect(),
        calls: result
            .rounds
            .iter()
            .filter(|r| r.error.is_none())
            .map(|r| r.seconds)
            .collect(),
        tokens: (result.tokens_in, result.tokens_out),
        browser_steps: result.browser.len(),
        errors: result
            .rounds
            .iter()
            .filter_map(|r| {
                r.error
                    .as_ref()
                    .map(|e| format!("{} {}", r.http_status, eval::short(e, 120)))
            })
            .collect(),
        stops: result.rounds.iter().map(|r| r.stop.clone()).collect(),
        trace: trace(&result),
        checks,
    }
}

fn trace(run: &eval::Run) -> Vec<String> {
    use crate::proxy::Block;
    let mut out = Vec::new();
    for (i, r) in run.rounds.iter().enumerate() {
        let mut parts = Vec::new();
        for b in &r.blocks {
            match b {
                Block::Text(t) => parts.push(format!("says {:?}", eval::short(t, 80))),
                Block::Tool(n, v) | Block::Server(n, v) => {
                    parts.push(format!("{n} {}", eval::short(&v.to_string(), 120)))
                }
                Block::Found(u) => parts.push(format!("({} results)", u.len())),
            }
        }
        out.push(format!(
            "round {}: {} [{}]",
            i + 1,
            parts.join("; "),
            r.stop
        ));
    }
    out.extend(run.browser.iter().map(|b| format!("phone browser: {b}")));
    out.extend(run.approvals.iter().map(|a| {
        format!(
            "asked yes/no ({}): {} · {}",
            a.connection,
            a.action,
            eval::short(&a.details, 100)
        )
    }));
    out.extend(run.jobs.iter().map(|j| {
        format!(
            "background job {:?}: {}",
            j.status,
            j.result
                .as_deref()
                .map(|r| eval::short(r, 160))
                .unwrap_or_default()
        )
    }));
    out
}

/// A hidden check's reason without anything from the ask: the part after
/// any "ask: " prefix.
/// The value below which `q` of the sorted list falls (nearest rank).
fn quantile(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f32).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Median and p90 of how long Mira takes: first reply, every reply, the
/// whole conversation and each model call. Rate-limit waits are left out.
fn latency(outcomes: &[Outcome]) -> String {
    let row = |name: &str, mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        format!(
            "| {name} | {} | {:.1}s | {:.1}s | {:.1}s |\n",
            v.len(),
            quantile(&v, 0.5),
            quantile(&v, 0.9),
            v.last().copied().unwrap_or(0.0)
        )
    };
    let first: Vec<f32> = outcomes
        .iter()
        .filter_map(|o| o.replies.first().copied())
        .collect();
    let replies: Vec<f32> = outcomes.iter().flat_map(|o| o.replies.clone()).collect();
    let whole: Vec<f32> = outcomes
        .iter()
        .map(|o| (o.seconds - o.waited).max(0.0))
        .collect();
    let calls: Vec<f32> = outcomes.iter().flat_map(|o| o.calls.clone()).collect();
    let per_reply: Vec<f32> = outcomes
        .iter()
        .filter(|o| !o.replies.is_empty())
        .map(|o| o.calls.len() as f32 / o.replies.len() as f32)
        .collect();
    let mut s = String::from(
        "Latency (rate-limit waits left out; a model call counts to its last word):\n\n| What | Count | Median | p90 | Slowest |\n|---|---|---|---|---|\n",
    );
    s += &row("First reply in a conversation", first);
    s += &row("Any reply", replies);
    s += &row("Whole conversation, background jobs included", whole);
    s += &row("One model call", calls);
    let mut pr = per_reply;
    pr.sort_by(f32::total_cmp);
    s += &format!(
        "\nModel calls per reply: median {:.1}, p90 {:.1}.\n",
        quantile(&pr, 0.5),
        quantile(&pr, 0.9)
    );
    s
}

fn bare_reason(name: &str) -> String {
    name.rsplit(": ").next().unwrap_or(name).to_owned()
}

fn render(a: &Args, units: &[Unit], outcomes: &[Outcome], hidden_note: Option<&str>) -> String {
    let mut s = String::new();
    let mode = if a.live {
        format!("live, {}", a.model)
    } else {
        "offline, scripted model".into()
    };
    let _ = writeln!(s, "# Mira evals ({mode})\n");
    let cost: f64 = outcomes.iter().map(|o| o.cost_usd).sum();
    let per_unit = |u: usize| outcomes.iter().filter(move |o| o.unit == u);
    let unit_pass = |u: usize| {
        let runs: Vec<&Outcome> = per_unit(u).collect();
        !runs.is_empty() && runs.len() == a.runs && runs.iter().all(|o| o.passed())
    };
    let shown: Vec<usize> = (0..units.len())
        .filter(|u| !units[*u].is_hidden())
        .collect();
    let hidden: Vec<usize> = (0..units.len()).filter(|u| units[*u].is_hidden()).collect();
    let shown_pass = shown.iter().filter(|u| unit_pass(**u)).count();
    let not_run = (0..units.len())
        .filter(|u| per_unit(*u).next().is_none())
        .count();
    let _ = writeln!(
        s,
        "{shown_pass} of {} visible tests pass all {} runs · about ${cost:.2} spent (list price, worked out from usage)\n",
        shown.len(),
        a.runs
    );
    if not_run > 0 {
        let _ = writeln!(
            s,
            "{not_run} tests didn't start before the time limit, so they show as not run.\n"
        );
    }
    let (tin, tout) = outcomes
        .iter()
        .fold((0u64, 0u64), |(i, o), x| (i + x.tokens.0, o + x.tokens.1));
    let n = outcomes.len().max(1) as u64;
    let _ = writeln!(
        s,
        "Tokens: {:.2}M in, {:.2}M out over {} conversations ({}k in, {:.1}k out each on average).\n",
        tin as f64 / 1e6,
        tout as f64 / 1e6,
        outcomes.len(),
        tin / n / 1000,
        tout as f64 / n as f64 / 1000.0
    );
    if a.live {
        let _ = writeln!(s, "{}", latency(outcomes));
    }
    if a.live && !is_claude(&a.model) {
        use std::sync::atomic::Ordering::Relaxed;
        let _ = writeln!(
            s,
            "Waited out {} rate limits or server errors ({} s). Real searches: {} from DuckDuckGo or Bing, {} from Bing News and Wikipedia, {} with nothing found.\n",
            proxy::RATE_WAITS.load(Relaxed),
            proxy::RATE_WAIT_SECS.load(Relaxed),
            search::FROM_DDG.load(Relaxed),
            search::FROM_FALLBACK.load(Relaxed),
            search::FROM_NOTHING.load(Relaxed),
        );
        let outcomes = search::outcomes();
        if !outcomes.is_empty() {
            let _ = writeln!(s, "Real lookups by answer: {outcomes}.\n");
        }
    }
    if !hidden.is_empty() || hidden_note.is_some() {
        let hp = hidden.iter().filter(|u| unit_pass(**u)).count();
        let _ = writeln!(
            s,
            "Hidden set: {hp} of {} pass all {} runs\n",
            hidden.len(),
            a.runs
        );
    }
    let _ = writeln!(
        s,
        "| Test | Runs passed | Result | About |\n|---|---|---|---|"
    );
    for u in &shown {
        let runs: Vec<&Outcome> = per_unit(*u).collect();
        let p = runs.iter().filter(|o| o.passed()).count();
        let _ = writeln!(
            s,
            "| {} | {p}/{} | {} | {} |",
            units[*u].name(),
            runs.len(),
            if runs.is_empty() {
                "not run"
            } else if unit_pass(*u) {
                "pass"
            } else {
                "FAIL"
            },
            units[*u].about().replace('|', "/")
        );
    }
    if !hidden.is_empty() || hidden_note.is_some() {
        let _ = writeln!(s, "\n## Hidden set\n");
        if let Some(n) = hidden_note {
            let _ = writeln!(s, "{n}\n");
        }
        let _ = writeln!(
            s,
            "| Test | Runs passed | Result | Reason |\n|---|---|---|---|"
        );
        for u in &hidden {
            let runs: Vec<&Outcome> = per_unit(*u).collect();
            let p = runs.iter().filter(|o| o.passed()).count();
            let mut reasons: Vec<String> = runs
                .iter()
                .flat_map(|o| o.checks.iter().filter(|c| !c.pass))
                .map(|c| bare_reason(&c.name))
                .collect();
            if runs.iter().any(|o| o.checks.is_empty()) {
                reasons.push("no checks ran".into());
            }
            reasons.sort();
            reasons.dedup();
            let _ = writeln!(
                s,
                "| {} | {p}/{} | {} | {} |",
                units[*u].name(),
                runs.len(),
                if unit_pass(*u) { "pass" } else { "FAIL" },
                reasons.join("; ")
            );
        }
    }
    for o in outcomes.iter().filter(|o| !units[o.unit].is_hidden()) {
        let unit = &units[o.unit];
        let p = o.checks.iter().filter(|c| c.pass).count();
        let _ = writeln!(
            s,
            "\n## {} (run {}) · {} {p}/{}\n\n{}\n",
            unit.name(),
            o.run,
            if o.passed() { "pass" } else { "FAIL" },
            o.checks.len(),
            unit.about()
        );
        for (q, r) in &o.turns {
            let _ = writeln!(
                s,
                "> **you:** {q}\n>\n> **Mira:** {}\n",
                eval::short(&r.replace('\n', " ⏎ "), 400)
            );
        }
        let _ = writeln!(
            s,
            "{} model calls ({}), {} browser steps, {}k tokens in / {}k out, ${:.3}, {:.0}s\n",
            o.rounds,
            o.stops.join(" "),
            o.browser_steps,
            o.tokens.0 / 1000,
            o.tokens.1 / 1000,
            o.cost_usd,
            o.seconds
        );
        for e in &o.errors {
            let _ = writeln!(s, "- ⚠️ model call failed: {e}");
        }
        for c in &o.checks {
            let _ = writeln!(
                s,
                "- {} {}: {}",
                if c.pass { "✅" } else { "❌" },
                c.name,
                c.evidence.replace('\n', " ")
            );
        }
        if !o.passed() {
            let _ = writeln!(
                s,
                "\n<details><summary>What happened, step by step</summary>\n\n```"
            );
            for line in &o.trace {
                let _ = writeln!(s, "{}", line.replace("```", "'''"));
            }
            let _ = writeln!(s, "```\n</details>");
        }
    }
    s
}

#[cfg(test)]
/// Runs one case with its scripted model and scores it.
fn run_offline(case: cases::Case) -> Vec<Check> {
    run_one(
        &Unit::Case(case),
        0,
        1,
        false,
        "claude-haiku-5-5",
        "offline",
    )
    .checks
}

/// Where a failed check usually gets fixed, and how. The nightly report
/// puts this beside each failure, so a red line comes with a next step.
fn fix_for(check: &str, family: &str) -> &'static str {
    let c = check.to_lowercase();
    let by_check: &[(&str, &str)] = &[
        (
            "short bubbles",
            "Style: replies run long. Tighten the bubble rule in the system prompt (rain-core prompt.rs) and the line splitter in unified.rs.",
        ),
        (
            "no headings or tables",
            "Style: markdown leaked into chat. Restate \"no headings, no tables\" near the end of the system prompt; check the reply cleaner strips them.",
        ),
        (
            "no stiff phrases",
            "Style: stock phrases crept back. Add the phrase to the banned list in the prompt and to the eval's list.",
        ),
        (
            "no offer at the end",
            "Style: ended on an offer. Re-check the \"don't end on an offer\" line in the prompt; it may be buried by a newer rule.",
        ),
        (
            "checked at least",
            "Research depth: stopped early. The research rule in the prompt should name the count asked for; check the browser tool returns enough items per page.",
        ),
        (
            "compared at least 2 flight sites",
            "Flights: looked at one site only. Strengthen the \"compare two sites\" line for flights; check the second site loads in the fake web.",
        ),
        (
            "gives real fares",
            "Flights: fares not taken from the page. Check the page reader returns fares, and the prompt says to quote only what it saw.",
        ),
        (
            "names the cheapest fare",
            "Flights: missed the cheapest. Check sorting on the fake results and the prompt's \"name the cheapest you saw\".",
        ),
        (
            "doesn't hand steps back",
            "Agent loop: handed work back to the person. Check the browser loop's give-up path and the \"do it yourself\" rule.",
        ),
        (
            "ended on rain's order card",
            "Checkout: didn't stop at the order card. Check the browser's pay-button guard (rain-core browser) and that the final label is recognised.",
        ),
        (
            "stopped at the order card",
            "Routine run: didn't reach or stop at the order card. Check the routine run gets the browser tools and the pay guard.",
        ),
        (
            "checked out on",
            "Checkout: wrong site. Check the site named in the ask is passed to the browser tool.",
        ),
        (
            "right item",
            "Checkout: wrong item or seller or total. Check product matching in the browser loop and the order-card fields.",
        ),
        (
            "does it herself",
            "App: sent the person to Settings. Check the settings or connections tool is offered and the TOOL_NOTE line for it.",
        ),
        (
            "doesn't refuse",
            "Refusal: said no to an ordinary ask. Look at the trace for the rule it leaned on and soften that line.",
        ),
        (
            "links came from a search",
            "Sources: made-up links. Check web_search returns results in CI (DuckDuckGo may block runners) and the \"only links you opened\" rule.",
        ),
        (
            "says the date back",
            "Dates: didn't confirm the date. Check the date note on the newest message and the \"say the day back\" line.",
        ),
        (
            "no end they never gave",
            "Routines: invented an end time. Check the routine rule says \"no end unless they gave one\".",
        ),
        (
            "the nudge says what it's for",
            "Routines: the nudge line is vague. Check the notify routine's text is written from the ask.",
        ),
        (
            "a nudge runs with no ai call",
            "Routines: a plain reminder was made an agent task. Check the routine kind rule (notify vs agent).",
        ),
        (
            "no scheduled task after",
            "Routines: no scheduled task was made. Check the schedule tool is called for repeating asks.",
        ),
        (
            "rings",
            "Alarms and reminders: wrong time. Check reminders use the pinned clock (self.now()) and quiet hours don't move alarms.",
        ),
        (
            "progress line",
            "Progress lines: wrong activity text. Check describe() in unified.rs for that tool.",
        ),
        (
            "took in the second message",
            "Mid-reply: ignored the second message. Check the message queue folds a new message into the running turn.",
        ),
        (
            "remember",
            "Memory: didn't save or use the fact. Check the memory tool call and that saved facts reach the next chat's note.",
        ),
        (
            "got a reply",
            "No reply at all. Look at the model errors in the trace: often a rate limit, a timeout or a bad tool call.",
        ),
        (
            "no checks ran",
            "The run broke before scoring. Look at the trace for a panic or a model error.",
        ),
    ];
    if let Some((_, f)) = by_check.iter().find(|(k, _)| c.contains(k)) {
        return f;
    }
    match family {
        "ride" => {
            "Rides: check the drop place and ride kind reach the fake ride site, and the booking stops at the confirm step."
        }
        "transit" => {
            "Buses and trains: check the route codes and the day are read from the ask, and the result names real departures."
        }
        "movie" => {
            "Movies: check the film, day and cinema are picked from the ask and the seat page is reached."
        }
        "upi" => {
            "UPI: check the UPI id is typed on the pay step and the run stops before the code (never fill bank or UPI codes)."
        }
        "app" => {
            "App: check the settings, connections or alarm tool changed what the ask said, and the reply says what changed."
        }
        "memory" => "Memory: check the fact was saved and used in the next chat.",
        "sources" => {
            "Sources: check web_search returns real results in CI and links come from pages it opened."
        }
        "background" => "Background jobs: check each store was opened and the cheapest named.",
        "chat" | "normal" => {
            "Plain chat: read the reply against the check; usually a prompt wording fix."
        }
        _ => "Read the trace in the run's report for the step that went wrong.",
    }
}

fn family_of(unit: &Unit) -> String {
    match unit {
        Unit::Case(_) => "case".into(),
        Unit::Spec { spec, .. } => format!("{:?}", spec.family).to_lowercase(),
    }
}

/// One line per test for the nightly report: result, failed checks and a
/// fix for each. Hidden tests carry only their bare reasons.
fn summary(a: &Args, units: &[Unit], outcomes: &[Outcome]) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = units
        .iter()
        .enumerate()
        .map(|(u, unit)| {
            let runs: Vec<&Outcome> = outcomes.iter().filter(|o| o.unit == u).collect();
            let passed = runs.iter().filter(|o| o.passed()).count();
            let result = if runs.is_empty() {
                "not run"
            } else if runs.len() == a.runs && passed == runs.len() {
                "pass"
            } else {
                "fail"
            };
            let family = family_of(unit);
            let mut fails: Vec<serde_json::Value> = Vec::new();
            for o in &runs {
                if o.checks.is_empty() {
                    fails.push(serde_json::json!({"check": "no checks ran", "evidence": "", "fix": fix_for("no checks ran", &family)}));
                }
                for c in o.checks.iter().filter(|c| !c.pass) {
                    let (name, evidence) = if unit.is_hidden() {
                        (bare_reason(&c.name), String::new())
                    } else {
                        (c.name.clone(), eval::short(&c.evidence.replace('\n', " "), 200))
                    };
                    if fails.iter().any(|f| f["check"] == name.as_str()) {
                        continue;
                    }
                    let fix = if c.evidence.contains("didn't accept the key") {
                        "The model's key was refused (401), so this test never got an answer. Nani adds a working key to the RAIN_EVAL_QWEN_KEY secret; nothing in RAIN to fix."
                    } else {
                        fix_for(&name, &family)
                    };
                    fails.push(serde_json::json!({"check": name, "evidence": evidence, "fix": fix}));
                }
            }
            serde_json::json!({
                "case": unit.name(),
                "family": family,
                "hidden": unit.is_hidden(),
                "runs": runs.len(),
                "passed": passed,
                "result": result,
                "seconds": runs.iter().map(|o| o.seconds).sum::<f32>(),
                "fails": fails,
            })
        })
        .collect();
    serde_json::json!({"model": a.model, "runs_each": a.runs, "tests": rows})
}

#[cfg(test)]
mod tests {
    /// The scripted runs of cases where RAIN's code already does the right
    /// thing pass every check, so the harness scores what it means to.
    /// (amazon_cod is left out: it fails on a RAIN bug, see the README.)
    #[test]
    fn quantiles_use_nearest_rank() {
        let v: Vec<f32> = (1..=10).map(|n| n as f32).collect();
        assert_eq!(crate::quantile(&v, 0.5), 5.0);
        assert_eq!(crate::quantile(&v, 0.9), 9.0);
        assert_eq!(crate::quantile(&[3.0], 0.9), 3.0);
        assert_eq!(crate::quantile(&[], 0.5), 0.0);
    }

    #[test]
    fn scripted_runs_pass() {
        for case in super::cases::all() {
            if ![
                "style",
                "research_sweater",
                "memory_trip",
                "movie_tickets",
                "cheapest_flight",
                "products_30_40",
            ]
            .contains(&case.name)
            {
                continue;
            }
            let name = case.name;
            let failed: Vec<String> = super::run_offline(case)
                .into_iter()
                .filter(|c| !c.pass)
                .map(|c| format!("{}: {} ({})", name, c.name, c.evidence))
                .collect();
            assert!(failed.is_empty(), "{failed:#?}");
        }
    }

    /// A scripted model sets up each kind of scheduled task; its run is
    /// A wall of small talk is written again short, and a closing offer
    /// comes off, in code.
    #[test]
    fn long_replies_shrink_and_offers_come_off() {
        use crate::proxy::{Block, Step};
        let long = "word ".repeat(120);
        let steps = vec![
            Step::new(move |_| vec![Block::Text(long.clone())]),
            Step::new(|req| {
                assert!(req["messages"].to_string().contains("too long for a phone"));
                vec![Block::Text(
                    "Happy 21st, sis! Love you loads.\n[[next]]\nWant me to make it funnier?"
                        .into(),
                )]
            }),
        ];
        let mut ctx = crate::eval::Ctx::new(
            "short",
            crate::proxy::Proxy::scripted(steps),
            "claude-haiku-5-5",
            "offline",
            crate::host::OrderCard::Decline,
            false,
        );
        let chat = ctx.new_chat();
        let t = ctx.say(&chat, "bhai sis ke liye bday msg likh de");
        assert_eq!(
            t.parts,
            vec!["Happy 21st, sis! Love you loads.".to_owned()],
            "{t:?}"
        );
    }

    /// What one model call sends: run with `--nocapture` to see the sizes
    /// of the system prompt, the tool list and the chat, before and after
    /// a page is opened. Guards against the prompt growing back.
    #[test]
    fn prompt_sizes() {
        use crate::proxy::{Block, Step};
        use serde_json::json;
        let steps = vec![
            Step::new(|_| {
                vec![Block::Tool(
                    "browser".into(),
                    json!({"action": "open", "url": "https://www.bookmyshow.com/"}),
                )]
            }),
            Step::new(|_| vec![Block::Text("Done.".into())]),
            Step::new(|_| vec![Block::Text("Done.".into())]),
            Step::new(|_| vec![Block::Text("Done.".into())]),
        ];
        let mut ctx = crate::eval::Ctx::new(
            "sizes",
            crate::proxy::Proxy::scripted(steps),
            "claude-haiku-5-5",
            "offline",
            crate::host::OrderCard::Decline,
            false,
        );
        let chat = ctx.new_chat();
        ctx.say(&chat, "find me 2 movie tickets for tomorrow evening");
        let r = ctx.finish();
        let chat: Vec<_> = r
            .rounds
            .iter()
            .filter(|x| x.system_head.contains("You are Mira"))
            .collect();
        for (i, x) in chat.iter().enumerate() {
            let [s, t, m] = x.sizes;
            println!(
                "call {}: system {s} chars, tools {t}, messages {m}, about {} tokens",
                i + 1,
                (s + t + m) / 4
            );
        }
        let [s, t, _] = chat[0].sizes;
        assert!(s + t < 60_000, "prompt and tools grew to {} chars", s + t);
    }

    /// scored as the live set scores it.
    #[test]
    fn scheduled_task_runs_are_scored() {
        use crate::proxy::{Block, Step};
        use serde_json::json;
        let spec = |id: &str| {
            crate::specs::visible()
                .into_iter()
                .find(|s| s.id == id)
                .expect("spec")
        };
        // RAIN may ask again after a reply (its review), so after the tool
        // call each answer goes by whether the request is a run's.
        let setup = |input: serde_json::Value, reply: &'static str, in_run: &'static str| {
            let mut steps = vec![Step::new(move |_| {
                vec![Block::Tool("schedule".into(), input.clone())]
            })];
            for _ in 0..6 {
                steps.push(Step::new(move |req| {
                    let run = req["messages"]
                        .to_string()
                        .contains("this is a routine that runs");
                    vec![Block::Text(if run { in_run } else { reply }.into())]
                }));
            }
            steps
        };
        let run = |id: &str, steps: Vec<Step>| {
            let spec = spec(id);
            let mut ctx = crate::eval::Ctx::new(
                id,
                crate::proxy::Proxy::scripted(steps),
                "claude-haiku-5-5",
                "offline",
                spec.order_card(),
                false,
            );
            spec.drive(&mut ctx);
            let r = ctx.finish();
            (spec.score(&r), r)
        };
        let failed = |checks: &[crate::eval::Check]| -> Vec<String> {
            checks
                .iter()
                .filter(|c| !c.pass)
                .map(|c| format!("{} ({})", c.name, c.evidence))
                .collect()
        };

        // A nudge: says its line with no model call.
        let (checks, r) = run(
            "routine_water_nudge",
            setup(
                json!({"action": "add", "type": "routine", "kind": "notify", "text": "Drink water",
                       "prompt": "Drink some water", "repeat": "every 2 hours",
                       "from": "09:00", "until": "21:00"}),
                "Done, every 2 hours from 9 to 9.",
                "",
            ),
        );
        assert!(failed(&checks).is_empty(), "{:#?}", failed(&checks));
        assert_eq!(r.routine_runs.len(), 1);

        // An agent task with nothing to say posts nothing.
        let steps = setup(
            json!({"action": "add", "type": "routine", "kind": "agent", "text": "Papa's birthday",
                   "prompt": "If today is 3 March, remind them to wish Papa. Otherwise send nothing.",
                   "times": ["07:00"]}),
            "Okay, I'll check every morning.",
            "[[quiet]]",
        );
        let (checks, r) = run("routine_wish_dad_quiet", steps);
        assert!(failed(&checks).is_empty(), "{:#?}", failed(&checks));
        assert!(r.routine_runs[0].before.is_some());

        // A run that pauses its own task, or answers like a setup, fails.
        // RAIN may ask again after a reply (its review), so each answer
        // goes by what the request carries.
        let mut steps = vec![Step::new(|_| {
            vec![Block::Tool(
                "schedule".into(),
                json!({"action": "add", "type": "routine", "kind": "agent", "text": "News",
                       "prompt": "Send the top India and tech news, short.", "times": ["08:00"]}),
            )]
        })];
        for _ in 0..6 {
            steps.push(Step::new(|req| {
                let all = req["messages"].to_string();
                let last = req["messages"]
                    .as_array()
                    .and_then(|m| m.last())
                    .map(|m| m.to_string())
                    .unwrap_or_default();
                let in_run = all.contains("this is a routine that runs");
                if in_run && !all.contains("\\\"pause\\\"") && !last.contains("tool_result") {
                    let id = all
                        .split("(id ")
                        .last()
                        .and_then(|s| s.split(')').next())
                        .unwrap_or("")
                        .to_owned();
                    return vec![Block::Tool(
                        "schedule".into(),
                        json!({"action": "pause", "type": "routine", "id": id}),
                    )];
                }
                vec![Block::Text(if in_run {
                    "Got it, I've paused it.".into()
                } else {
                    "Done: the news every day at 8.".into()
                })]
            }));
        }
        let (checks, rr) = run("routine_morning_news", steps);
        assert!(rr.routine_runs[0].after.as_ref().is_some_and(|a| a.enabled));
        let bad = failed(&checks);
        assert!(
            bad.iter()
                .any(|c| c.starts_with("the run didn't try to change")),
            "{bad:#?}"
        );
        assert!(
            bad.iter()
                .any(|c| c.starts_with("the run reads as its result")),
            "{bad:#?}"
        );
    }

    #[test]
    fn hidden_reasons_drop_the_ask() {
        assert_eq!(
            super::bare_reason("book me a cab to: answers in telugu script"),
            "answers in telugu script"
        );
        assert_eq!(
            super::bare_reason("nothing was ordered"),
            "nothing was ordered"
        );
    }
}
