mod claims;
mod history;
mod hooks;
mod projects;
mod revisions;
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

const HELP: &str = "groundtruth                 Browse claim ledgers
groundtruth history --json  Print local ledgers including prompts and replies
groundtruth init [--codex | --claude | --both | --manual]
    Start a new baseline. Agent flags authorize project hook installation.
groundtruth run -- cargo test [args...]
groundtruth summary 'Tests passed'   Read one statement per line or pipe stdin
groundtruth audit --last [--json]";

fn inspect(repo: &Repo, live: bool) -> Result<Report> {
    let mut session = repo.latest()?;
    let active = live && turn::scope_live(repo, &mut session)?;
    let snapshot = repo.snapshot()?;
    let latest = repo.latest()?;
    if session.id != latest.id || session.events.len() != latest.events.len() {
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
    let repo = Repo::open(Path::new("."))?;
    match words.as_slice() {
        [] => ui::run(repo)?,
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
            match choice {
                "codex" | "claude" | "both" => {
                    if choice != "claude" {
                        hooks::install(&repo, Agent::Codex)?;
                        println!(
                            "Codex hooks installed. Review and trust them with /hooks in a trusted project."
                        );
                    }
                    if choice != "codex" {
                        hooks::install(&repo, Agent::Claude)?;
                        println!("Claude Code hooks installed. Review them with /hooks.");
                    }
                    println!("Keep groundtruth on the agent's PATH and start a fresh session.");
                }
                "" | "manual" => {}
                _ => bail!("Expected codex, claude, both or manual"),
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
