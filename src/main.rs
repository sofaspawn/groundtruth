mod active;
mod claims;
mod history;
mod hooks;
mod inference;
mod intent;
mod markdown;
mod projects;
mod revisions;
mod static_scan;
mod test_signals;
mod turn;
use hooks::Agent;
mod model;
mod repo;
mod rules;
mod session;
mod ui;

use anyhow::{Result, bail};
use model::{EventKind, Report};
use repo::Repo;
use std::{
    io::{self, IsTerminal, Write},
    path::Path,
    process::ExitCode,
};

const HELP: &str = "groundtruth                 Open the project selector
groundtruth verify --last    Run up to four supported checks on the current tree
groundtruth verify --check 'python3 app.py prints \"hello\"'
groundtruth verify --binary SHA256
groundtruth verify --demo   Exercise the running welcome flow in isolation
groundtruth plan --last ollama|openai|anthropic MODEL [--allow-network]
groundtruth history --json  Print local ledgers including prompts and replies
groundtruth init [--codex | --claude | --both | --manual]
    Start a new baseline. Agent flags authorize project hook installation.
groundtruth run -- cargo test [args...]
groundtruth summary 'Tests passed'   Read one statement per line or pipe stdin
groundtruth audit --last [--json]";

fn inspect(repo: &Repo, live: bool) -> Result<Report> {
    let mut session = repo.latest()?;
    let count = session.events.len();
    let active = live && turn::scope_live(repo, &mut session)?;
    let snapshot = repo.snapshot()?;
    let latest = repo.latest()?;
    if session.id != latest.id || count != latest.events.len() {
        bail!("Session updated during inspection. Retrying on next refresh.");
    }
    let mut report = rules::audit(session, &snapshot);
    if active {
        report.status = "Current prompt"
    }
    Ok(report)
}

fn main() -> Result<ExitCode> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    if matches!(words.as_slice(), ["--help" | "-h" | "help"]) {
        println!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    if words.is_empty() {
        ui::run()?;
        return Ok(ExitCode::SUCCESS);
    }
    if let ["verify", "--binary", expected] = words.as_slice() {
        println!(
            "{}",
            serde_json::to_string_pretty(&active::binary(expected)?)?
        );
        return Ok(ExitCode::SUCCESS);
    }
    if words == ["verify", "--demo"] {
        println!(
            "{}",
            serde_json::to_string_pretty(&active::welcome(&Default::default())?)?
        );
        return Ok(ExitCode::SUCCESS);
    }
    let repo = Repo::open(Path::new("."))?;
    match words.as_slice() {
        ["verify", "--last"] => {
            let h = history::load(&repo);
            let r = h
                .receipts
                .first()
                .ok_or_else(|| anyhow::anyhow!("No recorded turn"))?;
            let mut results = vec![];
            for (f, p) in active::targets(r).take(4) {
                results.push(active::record(
                    &repo,
                    &active::identity(r),
                    &f.title,
                    &p,
                    &Default::default(),
                )?)
            }
            println!("{}", serde_json::to_string_pretty(&results)?);
        }
        ["verify", "--check", text] => {
            let f = active::record(
                &repo,
                "manual",
                text,
                &active::Probe::from_text(text),
                &Default::default(),
            )?;
            println!("{}", serde_json::to_string_pretty(&f)?);
        }
        ["plan", "--last", provider, model]
        | ["plan", "--last", provider, model, "--allow-network"] => {
            let history = history::load(&repo);
            let r = history
                .receipts
                .first()
                .ok_or_else(|| anyhow::anyhow!("No recorded turn"))?;
            let (prompt, reply) = inference::unresolved(r);
            let plan = inference::investigate(
                &inference::Client {
                    provider,
                    model,
                    network: words.len() == 5,
                },
                &prompt,
                &reply,
            )?;
            if let Some((items, usage)) = &plan {
                active::save_reviews(
                    &repo,
                    &active::identity(r),
                    &inference::reviews(items, usage, &prompt, &reply),
                )?;
            }
            println!("{}", serde_json::to_string_pretty(&plan)?);
        }
        ["history", "--json"] => {
            println!("{}", serde_json::to_string_pretty(&history::load(&repo))?)
        }
        ["init"] | ["init", "--codex" | "--claude" | "--both" | "--manual"] => {
            let mut answer = String::new();
            let choice = match words.get(1) {
                Some(flag) => flag.trim_start_matches("--"),
                None if io::stdin().is_terminal() => {
                    print!(
                        "Install project hooks? Choose codex (.codex/hooks.json), claude (.claude/settings.local.json), both, or manual [manual] "
                    );
                    io::stdout().flush()?;
                    io::stdin().read_line(&mut answer)?;
                    answer.trim()
                }
                None => "manual",
            };
            use projects::Setup;
            let setup = match choice {
                "codex" => Setup::Codex,
                "claude" => Setup::Claude,
                "both" => Setup::Both,
                "" | "manual" => Setup::Manual,
                _ => bail!("Expected codex, claude, both or manual"),
            };
            setup.apply(&repo)?;
            if setup != Setup::Manual {
                println!(
                    "Review project hooks with /hooks. Keep groundtruth on PATH and start a fresh agent session."
                );
            }
            repo.start(None)?;
            projects::Projects::register(&repo.root)?;
            println!("Baseline captured. Run groundtruth to monitor.");
        }
        ["hook", "--codex"] => hooks::receive(&repo, Agent::Codex)?,
        ["hook"] | ["hook", "--claude"] => hooks::receive(&repo, Agent::Claude)?,
        ["run", "--", ..] => return Ok(ExitCode::from(repo.test(&args[2..])? as u8)),
        ["summary"] | ["summary", _] => {
            let s = repo.latest()?;
            let input = match args.get(1) {
                Some(t) => t.clone(),
                None => io::read_to_string(io::stdin())?,
            };
            let claims = claims::extract(&input);
            println!("Recognized {} claims", claims.len());
            repo.record(&s.id, EventKind::Summary(claims))?;
        }
        ["audit", "--last"] | ["audit", "--last", "--json"] => {
            let report = inspect(&repo, false)?;
            if args.len() == 3 {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("{} · {}", report.session, report.status);
                for f in report.findings {
                    println!("{:?}  {} — {}", f.verdict, f.title, f.explanation);
                    for e in f.evidence {
                        println!("  {} {}", e.path.unwrap_or_default(), e.detail)
                    }
                    println!("  {}", f.limitation);
                }
            }
        }
        _ => bail!("{HELP}"),
    }
    Ok(ExitCode::SUCCESS)
}
