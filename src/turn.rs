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
    ensure!(repo.latest()?.id == s.id, "Session changed");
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
    fs::write(path, serde_json::to_vec(&pending)?)?;
    Ok(())
}
