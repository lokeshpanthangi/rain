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
mod web;

use std::fmt::Write as _;

use crate::eval::{Check, Ctx};
use crate::proxy::Proxy;

const KEY_VAR: &str = "RAIN_EVAL_ANTHROPIC_KEY";

#[derive(Debug)]
struct Args {
    live: bool,
    model: String,
    only: Vec<String>,
    runs: usize,
    out: std::path::PathBuf,
}

fn args() -> Args {
    let mut a = Args {
        live: false,
        model: "claude-haiku-5-5".into(),
        only: Vec::new(),
        runs: 1,
        out: "evals/out".into(),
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
            "--out" => a.out = it.next().map(Into::into).unwrap_or(a.out),
            "--list" => {
                for c in cases::all() {
                    println!("{:18} {}", c.name, c.about);
                }
                std::process::exit(0);
            }
            other => {
                eprintln!(
                    "unknown argument {other}\nusage: mira-evals [--live] [--model M] [--case a,b] [--runs N] [--out DIR] [--list]"
                );
                std::process::exit(2);
            }
        }
    }
    a
}

#[derive(Debug)]
struct Outcome {
    case: &'static str,
    about: &'static str,
    run: usize,
    checks: Vec<Check>,
    turns: Vec<(String, String)>,
    cost_usd: f64,
    rounds: usize,
    seconds: f32,
    tokens: (u64, u64),
    browser_steps: usize,
    /// Model calls that failed, with their HTTP status and why.
    errors: Vec<String>,
    stops: Vec<String>,
    /// What happened, round by round, for reading a failure.
    trace: Vec<String>,
}

fn main() {
    let a = args();
    let key = if a.live {
        match std::env::var(KEY_VAR) {
            Ok(k) if !k.trim().is_empty() => k,
            _ => {
                eprintln!(
                    "--live needs the {KEY_VAR} environment variable (in GitHub: a repository secret with that name)."
                );
                std::process::exit(2);
            }
        }
    } else {
        "offline".into()
    };

    let mut outcomes = Vec::new();
    for case in cases::all() {
        if !a.only.is_empty() && !a.only.iter().any(|n| n == case.name) {
            continue;
        }
        if !a.live && case.script.is_none() {
            continue;
        }
        for run in 1..=a.runs {
            eprintln!("· {} (run {run})", case.name);
            let proxy = match (a.live, case.script) {
                (true, _) => Proxy::live(),
                (false, Some(script)) => Proxy::scripted(script()),
                (false, None) => continue,
            };
            let mut ctx = Ctx::new(
                case.name,
                proxy,
                &a.model,
                &key,
                case.order_card,
                case.jobs_on,
            );
            let started = std::time::Instant::now();
            (case.drive)(&mut ctx);
            let result = ctx.finish();
            let checks = (case.score)(&result);
            outcomes.push(Outcome {
                case: case.name,
                about: case.about,
                run,
                turns: result
                    .turns
                    .iter()
                    .map(|t| (t.asked.clone(), t.text.clone()))
                    .collect(),
                cost_usd: result.cost_usd,
                rounds: result.rounds.len(),
                seconds: started.elapsed().as_secs_f32(),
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
            });
        }
    }

    let report = render(&a, &outcomes);
    let _ = std::fs::create_dir_all(&a.out);
    let path = a.out.join(if a.live {
        "report-live.md"
    } else {
        "report-offline.md"
    });
    if let Err(e) = std::fs::write(&path, &report) {
        eprintln!("couldn't write {}: {e}", path.display());
    }
    let json = serde_json::json!(outcomes
        .iter()
        .map(|o| serde_json::json!({
            "case": o.case, "run": o.run, "cost_usd": o.cost_usd, "rounds": o.rounds, "seconds": o.seconds,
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
    if let Ok(summary) = std::env::var("GITHUB_STEP_SUMMARY") {
        let _ = std::fs::write(summary, &report);
    }
    println!("{report}");
}

#[cfg(test)]
/// Runs one case with its scripted model and scores it.
fn run_offline(case: &cases::Case) -> Vec<Check> {
    let script = case.script.expect("an offline case has a script");
    let mut ctx = Ctx::new(
        case.name,
        Proxy::scripted(script()),
        "claude-haiku-5-5",
        "offline",
        case.order_card,
        case.jobs_on,
    );
    (case.drive)(&mut ctx);
    (case.score)(&ctx.finish())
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

fn render(a: &Args, outcomes: &[Outcome]) -> String {
    let mut s = String::new();
    let mode = if a.live {
        format!("live, {}", a.model)
    } else {
        "offline, scripted model".into()
    };
    let _ = writeln!(s, "# Mira evals ({mode})\n");
    let total: usize = outcomes.iter().map(|o| o.checks.len()).sum();
    let passed: usize = outcomes
        .iter()
        .map(|o| o.checks.iter().filter(|c| c.pass).count())
        .sum();
    let cost: f64 = outcomes.iter().map(|o| o.cost_usd).sum();
    let _ = writeln!(
        s,
        "{passed}/{total} checks passed · about ${cost:.2} spent\n"
    );
    let _ = writeln!(
        s,
        "| Case | Run | Result | Rounds | Time |\n|---|---|---|---|---|"
    );
    for o in outcomes {
        let p = o.checks.iter().filter(|c| c.pass).count();
        let mark = if p == o.checks.len() { "pass" } else { "FAIL" };
        let _ = writeln!(
            s,
            "| {} | {} | {mark} {p}/{} | {} | {:.0}s |",
            o.case,
            o.run,
            o.checks.len(),
            o.rounds,
            o.seconds
        );
    }
    for o in outcomes {
        let _ = writeln!(s, "\n## {} (run {})\n\n{}\n", o.case, o.run, o.about);
        for (q, r) in &o.turns {
            let _ = writeln!(
                s,
                "> **you:** {q}\n>\n> **Mira:** {}\n",
                eval::short(&r.replace('\n', " ⏎ "), 400)
            );
        }
        let _ = writeln!(
            s,
            "{} model calls ({}), {} browser steps, {}k tokens in / {}k out, ${:.3}\n",
            o.rounds,
            o.stops.join(" "),
            o.browser_steps,
            o.tokens.0 / 1000,
            o.tokens.1 / 1000,
            o.cost_usd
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
        let _ = writeln!(
            s,
            "\n<details><summary>What happened, step by step</summary>\n\n```"
        );
        for line in &o.trace {
            let _ = writeln!(s, "{}", line.replace("```", "'''"));
        }
        let _ = writeln!(s, "```\n</details>");
    }
    s
}

#[cfg(test)]
mod tests {
    /// The scripted runs of cases where RAIN's code already does the right
    /// thing pass every check, so the harness scores what it means to.
    /// (amazon_cod is left out: it fails on a RAIN bug, see the README.)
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
            let failed: Vec<String> = super::run_offline(&case)
                .into_iter()
                .filter(|c| !c.pass)
                .map(|c| format!("{}: {} ({})", case.name, c.name, c.evidence))
                .collect();
            assert!(failed.is_empty(), "{failed:#?}");
        }
    }
}
