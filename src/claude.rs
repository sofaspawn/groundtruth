use crate::{claims, model::EventKind, repo::Repo};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, io};

const COMMAND: &str = "groundtruth hook";
pub fn install(repo: &Repo) -> Result<()> {
    let dir = repo.root.join(".claude");
    ensure!(
        !dir.is_symlink(),
        "Refusing to edit a symlinked .claude directory"
    );
    fs::create_dir_all(&dir)?;
    let path = dir.join("settings.local.json");
    ensure!(!path.is_symlink(), "Refusing to edit symlinked settings");
    let original = match fs::read(&path) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let mut doc: Value = match &original {
        Some(b) => serde_json::from_slice(b)?,
        None => json!({}),
    };
    let hooks = doc
        .as_object_mut()
        .context("Expected settings object")?
        .entry("hooks")
        .or_insert(json!({}))
        .as_object_mut()
        .context("Expected hooks object")?;
    for phase in [
        "SessionStart",
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "Stop",
        "SessionEnd",
    ] {
        let list = hooks
            .entry(phase)
            .or_insert(json!([]))
            .as_array_mut()
            .context("Expected hook array")?;
        let entry = json!({"hooks":[{"type":"command","command":COMMAND}]});
        if !list.contains(&entry) {
            list.push(entry)
        }
    }
    let tmp = dir.join(format!(".groundtruth-{}.tmp", std::process::id()));
    let file = fs::File::create_new(&tmp)?;
    let result = (|| -> Result<()> {
        if path.exists() {
            file.set_permissions(path.metadata()?.permissions())?
        }
        serde_json::to_writer_pretty(file, &doc)?;
        ensure!(
            fs::read(&path).ok() == original,
            "Settings changed during installation"
        );
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn receive(repo: &Repo) -> Result<()> {
    let input: Value = serde_json::from_reader(io::stdin().lock())?;
    let phase = input["hook_event_name"]
        .as_str()
        .context("Missing event name")?;
    let agent = input["session_id"].as_str().context("Missing session id")?;
    if phase == "SessionStart" {
        return repo.start(Some(agent.into()));
    }
    let s = repo.latest()?;
    ensure!(
        s.agent.as_deref() == Some(agent),
        "Ignoring hook outside the active session"
    );
    let event = match phase {
        "Stop" => EventKind::Summary(claims::extract(
            input["last_assistant_message"].as_str().unwrap_or_default(),
        )),
        "SessionEnd" => EventKind::Ended,
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" => EventKind::Tool {
            phase: phase.into(),
            name: input["tool_name"]
                .as_str()
                .context("Missing tool name")?
                .into(),
        },
        _ => return Ok(()),
    };
    repo.record(&s.id, event)
}
