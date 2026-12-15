//! Prompt boundaries are separate from the session-wide baseline.
use crate::{
    model::{Session, Snapshot},
    repo::Repo,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;

#[derive(Serialize, Deserialize)]
struct Pending {
    session: String,
    turn: String,
    key: String,
    offset: usize,
    baseline: Snapshot,
}

pub fn key(agent: &str, turn: &str, prompt: &str) -> String {
    let identity = if turn.is_empty() { prompt.trim() } else { turn };
    format!("{:x}", Sha256::digest(format!("{agent}\0{identity}")))
}

pub fn begin(repo: &Repo, s: &Session, turn: &str, prompt: &str) -> Result<()> {
    let _lock = repo.lock()?;
    let latest = repo.latest()?;
    ensure!(
        latest.id == s.id && latest.events.len() == s.events.len(),
        "Session changed"
    );
    let path = repo.data.join("pending");
    if path.exists() {
        fs::remove_file(&path)?
    }
    let pending = Pending {
        session: s.id.clone(),
        turn: turn.into(),
        key: key(s.agent.as_deref().unwrap_or_default(), turn, prompt),
        offset: s.events.len(),
        baseline: repo.snapshot()?,
    };
    repo.record_locked(
        &s.id,
        crate::model::EventKind::Prompt {
            turn: turn.into(),
            requirements: crate::intent::extract(prompt),
        },
    )?;
    fs::write(path, serde_json::to_vec(&pending)?)?;
    Ok(())
}

pub fn hook(repo: &Repo, id: &str, turn: &str, event: crate::model::EventKind) -> Result<()> {
    use crate::model::EventKind;
    let _lock = repo.lock()?;
    let path = repo.data.join("pending");
    let stop = matches!(event, EventKind::Summary(_));
    if !path.exists() {
        return repo.record_locked(id, event);
    }
    let p: Pending = serde_json::from_slice(&fs::read(&path)?)?;
    if p.session != id {
        return repo.record_locked(id, event);
    }
    if (stop || !turn.is_empty()) && p.turn != turn {
        return Ok(());
    }
    repo.record_locked(id, event)?;
    if !stop {
        return Ok(());
    }
    let mut session = repo.latest()?;
    ensure!(
        session.id == id && session.events.len() > p.offset,
        "Session changed during receipt capture"
    );
    session.baseline = p.baseline;
    session.events.drain(..p.offset);
    let report = crate::rules::audit(session, &repo.snapshot()?);
    let dir = repo.data.join("receipts");
    fs::create_dir_all(&dir)?;
    let tmp = dir.join("writing");
    fs::write(&tmp, serde_json::to_vec(&report.findings)?)?;
    ensure!(
        p.key.len() == 64 && p.key.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid receipt key"
    );
    fs::rename(tmp, dir.join(p.key))?;
    fs::remove_file(path)?;
    Ok(())
}

/// During a prompt, exclude claims and stale test results from earlier prompts.
pub fn scope_live(repo: &Repo, session: &mut Session) -> Result<bool> {
    let _lock = repo.lock()?;
    let path = repo.data.join("pending");
    if !path.exists() {
        return Ok(false);
    }
    let p: Pending = serde_json::from_slice(&fs::read(path)?)?;
    if p.session != session.id {
        return Ok(false);
    }
    ensure!(
        p.offset <= session.events.len(),
        "Prompt updated during inspection"
    );
    session.baseline = p.baseline;
    session.events.drain(..p.offset);
    Ok(true)
}
