use crate::{claims, model::EventKind, repo::Repo};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, io};

#[derive(Clone, Copy, PartialEq)]
pub enum Agent {
    Codex,
    Claude,
}

impl Agent {
    fn config(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Codex => (".codex", "hooks.json", "groundtruth hook --codex"),
            Self::Claude => (
                ".claude",
                "settings.local.json",
                "groundtruth hook --claude",
            ),
        }
    }
}

pub fn install(repo: &Repo, agent: Agent) -> Result<()> {
    let (folder, filename, command) = agent.config();
    let dir = repo.root.join(folder);
    ensure!(
        !dir.is_symlink(),
        "Refusing to edit a symlinked settings directory"
    );
    fs::create_dir_all(&dir)?;
    let path = dir.join(filename);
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
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "Stop",
        "SessionEnd",
    ] {
        if agent == Agent::Codex && phase == "PostToolUseFailure" {
            continue;
        }
        let list = hooks
            .entry(phase)
            .or_insert(json!([]))
            .as_array_mut()
            .context("Expected hook array")?;
        let entry = json!({"hooks":[{"type":"command","command":command}]});
        if agent == Agent::Claude {
            for existing in list.iter_mut() {
                if existing == &json!({"hooks":[{"type":"command","command":"groundtruth hook"}]}) {
                    *existing = entry.clone();
                }
            }
        }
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

pub fn receive(repo: &Repo, provider: Agent) -> Result<()> {
    let input: Value = serde_json::from_reader(io::stdin().lock())?;
    let phase = input["hook_event_name"]
        .as_str()
        .context("Missing event name")?;
    let id = input["session_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing session id")?;
    let agent = match provider {
        Agent::Codex => format!("codex:{id}"),
        Agent::Claude => format!("claude:{id}"),
    };
    if phase == "SessionStart" {
        if input["source"] == "compact"
            && repo
                .latest()
                .is_ok_and(|s| s.agent.as_ref() == Some(&agent))
        {
            return Ok(());
        }
        return repo.start(Some(agent));
    }
    let s = repo.latest()?;
    ensure!(
        s.agent.as_ref() == Some(&agent),
        "Ignoring hook outside the active session"
    );
    if phase == "UserPromptSubmit" {
        return crate::turn::begin(
            repo,
            &s,
            input["turn_id"].as_str().unwrap_or_default(),
            input["prompt"].as_str().context("Missing prompt")?,
        );
    }
    let event = match phase {
        "Stop" => EventKind::Summary(claims::extract(
            input["last_assistant_message"].as_str().unwrap_or_default(),
        )),
        "SessionEnd" => EventKind::Ended,
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" => EventKind::Tool {
            phase: phase.into(),
            cargo_test: input["tool_name"] == "Bash"
                && input["tool_input"]["command"]
                    .as_str()
                    .is_some_and(|command| {
                        command.split_whitespace().take(2).eq(["cargo", "test"])
                    }),
            name: input["tool_name"]
                .as_str()
                .context("Missing tool name")?
                .into(),
        },
        _ => return Ok(()),
    };
    repo.record(&s.id, event)?;
    if phase == "Stop" {
        crate::turn::finish(repo, &s.id, input["turn_id"].as_str().unwrap_or_default())?;
    }
    Ok(())
}
