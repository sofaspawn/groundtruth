mod claims;
mod claude;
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

const HELP: &str = "groundtruth                 Open live dashboard
groundtruth init [--claude] Start a new baseline. --claude authorizes local hook installation
groundtruth run -- cargo test [args...]
groundtruth summary 'Tests passed'   Read one statement per line or pipe stdin
groundtruth audit --last [--json]";

fn inspect(repo: &Repo) -> Result<Report> {
    let session = repo.latest()?;
    let snapshot = repo.snapshot()?;
    let latest = repo.latest()?;
    if session.id != latest.id || session.events.len() != latest.events.len() {
        bail!("Session updated during inspection. Retrying on next refresh.");
    }
    Ok(rules::audit(session, &snapshot))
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
        ["init"] | ["init", "--claude"] => {
            let mut install = args.len() == 2;
            if !install && io::stdin().is_terminal() {
                print!("Install Claude Code hooks in .claude/settings.local.json? [y/N] ");
                io::stdout().flush()?;
                let mut answer = String::new();
                io::stdin().read_line(&mut answer)?;
                install = matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes");
            }
            if install {
                claude::install(&repo)?;
                println!("Hooks installed. Ensure groundtruth is on Claude Code's PATH.");
            }
            repo.start(None)?;
            println!("Baseline captured. Run groundtruth to monitor.");
        }
        ["hook"] => claude::receive(&repo)?,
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
            let report = inspect(&repo)?;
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
