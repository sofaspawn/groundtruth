//! Read-only adapters. Never execute commands or store raw transcripts.
mod claude;
mod codex;
mod evidence;
mod ledger;

use crate::repo::Repo;
use serde::Serialize;
use serde_json::Value;
use std::{
    env, fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

#[derive(Default, Debug, Serialize)]
pub struct Receipt {
    pub provider: &'static str,
    pub at: String,
    pub prompt: String,
    pub updates: Vec<String>,
    pub reply: String,
    pub commands: usize,
    pub failures: usize,
    pub tests: Vec<String>,
    pub runs: Vec<evidence::Run>,
    pub workflows: Vec<evidence::Workflow>,
    pub revisions: Vec<(usize, String)>,
    pub range: Option<String>,
    pub captured: bool,
    pub passed: Vec<String>,
    pub not_run: Vec<String>,
    pub failed: Vec<String>,
    pub changes: Vec<String>,
    pub findings: Vec<crate::model::Finding>,
    pub totals: crate::model::Totals,
    pub incomplete: bool,
    pub session: String,
    pub turn: String,
}

#[derive(Default, Serialize)]
pub struct History {
    pub receipts: Vec<Receipt>,
    pub unreadable: usize,
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect::<String>()
        .trim()
        .to_owned()
}

fn content(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return clean(text);
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .map(clean)
        .collect::<Vec<_>>()
        .join("\n")
}

fn lines(path: &Path) -> std::io::Result<impl Iterator<Item = Option<Value>>> {
    Ok(BufReader::new(fs::File::open(path)?)
        .lines()
        .map_while(Result::ok)
        .map(|s| serde_json::from_str(&s).ok()))
}

fn visit(
    dir: &Path,
    depth: usize,
    history: &mut History,
    read: &impl Fn(&Path) -> std::io::Result<Vec<Receipt>>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                history.unreadable += 1
            }
            return;
        }
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth > 0 {
            visit(&path, depth - 1, history, read)
        } else if kind.is_file() && path.extension().is_some_and(|s| s == "jsonl") {
            match read(&path) {
                Ok(items) => history.receipts.extend(items),
                Err(_) => history.unreadable += 1,
            }
        }
    }
}

fn home(var: &str, default: &str) -> Option<PathBuf> {
    env::var_os(var)
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|s| PathBuf::from(s).join(default)))
}

pub fn load(repo: &Repo) -> History {
    let mut history = History::default();
    if let Some(home) = home("CODEX_HOME", ".codex") {
        for dir in ["sessions", "archived_sessions"] {
            visit(&home.join(dir), 3, &mut history, &|path| {
                codex::read(path, &repo.root)
            });
        }
    }
    if let Some(home) = home("CLAUDE_CONFIG_DIR", ".claude") {
        visit(&home.join("projects"), 1, &mut history, &|path| {
            claude::read(path, &repo.root)
        });
    }
    attach_findings(repo, &mut history);
    for r in &mut history.receipts {
        compare_revisions(repo, r);
        ledger::evaluate(repo, r);
        ledger::omissions(r);
        ledger::run_rows(r);
        crate::intent::append(&mut r.findings, &crate::intent::extract(&r.prompt), None);
        crate::intent::report_gaps(&mut r.findings, &r.reply);
        let source = format!("{} · {} · {} · {}", r.provider, r.session, r.turn, r.at);
        for f in &mut r.findings {
            if f.basis.method.is_empty() {
                f.passive("Unbound transcript", &source);
            }
            f.basis.source = source.clone();
        }
        crate::active::load(repo, r);
        r.totals = crate::model::Totals::count(&r.findings)
    }
    history.receipts.sort_by(|a, b| b.at.cmp(&a.at));
    history
}

fn belongs(cwd: &Value, root: &Path) -> bool {
    cwd.as_str()
        .is_some_and(|path| Path::new(path).starts_with(root))
}

// Claude does not supply a turn ID. A repeated prompt in the same session
// is ambiguous, so neither copy receives the snapshot.
fn attach_findings(repo: &Repo, history: &mut History) {
    let mut keys = std::collections::HashMap::new();
    for (index, r) in history.receipts.iter().enumerate() {
        if r.session.is_empty() {
            continue;
        }
        let prefix = if r.provider == "Codex" {
            "codex"
        } else {
            "claude"
        };
        let key = crate::turn::key(&format!("{prefix}:{}", r.session), &r.turn, &r.prompt);
        keys.entry(key)
            .and_modify(|slot| *slot = None)
            .or_insert(Some(index));
    }
    for (key, index) in keys {
        let Some(index) = index else { continue };
        let path = repo.data.join("receipts").join(key);
        if let Ok(bytes) = fs::read(path) {
            match serde_json::from_slice(&bytes) {
                Ok(findings) => {
                    history.receipts[index].captured = true;
                    history.receipts[index].findings = findings;
                }
                Err(_) => history.unreadable += 1,
            }
        }
    }
}

fn compare_revisions(repo: &Repo, r: &mut Receipt) {
    use crate::{
        model::{Event, EventKind, Session},
        revisions,
    };
    let (Some((_, first)), Some((_, last))) = (r.revisions.first(), r.revisions.last()) else {
        return;
    };
    if first == last || !r.findings.is_empty() {
        return;
    }
    let (Ok(a), Ok(b)) = (
        revisions::resolve(repo, first),
        revisions::resolve(repo, last),
    ) else {
        return;
    };
    let Ok([baseline, end]) = revisions::compare(repo, &a, &b) else {
        return;
    };
    let req = crate::intent::extract(&r.prompt);
    let mut requirements = vec![];
    crate::intent::append(&mut requirements, &req, Some((&baseline, &end)));
    let session = Session {
        id: r.session.clone(),
        agent: None,
        started: 0,
        baseline,
        events: vec![Event {
            at: 0,
            kind: EventKind::Summary(crate::claims::extract(&r.reply)),
        }],
    };
    let mut findings = crate::rules::audit(session, &end).findings;
    findings.extend(requirements);
    findings.retain(|f| f.category != "Tests");
    for f in &mut findings {
        if f.basis.method.is_empty() {
            f.passive("", &r.session);
        }
        f.basis.state = format!("{a}..{b}");
        f.evidence.push(crate::model::Evidence {
            path: None,
            detail: format!("git diff --no-ext-diff {first} {last}"),
        });
        f.limitation="Observed commits only. No attribution or uncommitted edits. Test patterns and manifest checks have limited coverage.".into();
    }
    r.range = Some(format!("{first}..{last}"));
    r.findings = findings;
}
