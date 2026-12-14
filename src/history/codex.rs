use super::*;
use std::collections::HashMap;

pub(super) fn read(path: &Path, root: &Path) -> std::io::Result<Vec<Receipt>> {
    let mut records = lines(path)?;
    let Some(Some(first)) = records.next() else {
        return Ok(vec![]);
    };
    let meta = &first["payload"];
    if first["type"] != "session_meta"
        || !belongs(&meta["cwd"], root)
        || meta["source"].get("subagent").is_some()
    {
        return Ok(vec![]);
    }
    let session = meta["id"].as_str().unwrap_or_default();
    let mut turns = Vec::<Receipt>::new();
    let mut calls = HashMap::<String, String>::new();
    let mut turn = String::new();
    let mut active = false;
    let mut damaged = false;
    for record in records {
        let Some(row) = record else {
            damaged = true;
            continue;
        };
        let p = &row["payload"];
        let item = &p["item"];
        let event = p["type"].as_str().unwrap_or_default();
        let kind = item["type"].as_str().unwrap_or_default();
        if event == "task_started" {
            turn = p["turn_id"].as_str().unwrap_or_default().to_owned();
            active = false;
            calls.clear();
            continue;
        }
        let prompt = match (event, kind) {
            ("item_completed", "UserMessage") => content(&item["content"]),
            ("user_message", _) => content(&p["message"]),
            _ => String::new(),
        };
        if !prompt.is_empty() {
            if active && turns.last().is_some_and(|r| r.prompt == prompt) {
                continue;
            }
            turns.push(Receipt {
                provider: "Codex",
                session: session.into(),
                turn: turn.clone(),
                prompt,
                at: row["timestamp"].as_str().unwrap_or_default().into(),
                ..Default::default()
            });
            calls.clear();
            active = true;
            continue;
        }
        if !active {
            continue;
        }
        let r = turns.last_mut().unwrap();
        match (event, kind) {
            ("task_complete", _) => {
                if let Some(text) = p["last_agent_message"].as_str() {
                    r.reply = clean(text)
                }
                active = false;
            }
            ("turn_aborted", _) => {
                r.incomplete = true;
                active = false
            }
            ("item_completed", "AgentMessage") => {
                let text = content(&item["content"]);
                if item["phase"] == "final_answer" {
                    r.reply = text
                } else if !text.is_empty() {
                    r.updates.push(text)
                }
            }
            ("agent_message", _) if row["type"] == "event_msg" => {
                let text = content(&p["message"]);
                if p["phase"] == "final_answer" {
                    r.reply = text
                } else {
                    r.updates.push(text)
                }
            }
            ("item_completed", "CommandExecution") => {
                let command = &item["command"];
                let cmd = command
                    .as_array()
                    .map(|parts| {
                        if parts.len() == 3 && matches!(parts[1].as_str(), Some("-c" | "-lc")) {
                            content(&parts[2])
                        } else {
                            parts
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(" ")
                        }
                    })
                    .unwrap_or_else(|| content(command));
                r.command(
                    &cmd,
                    &content(&item["aggregated_output"]),
                    item["exit_code"].as_i64(),
                );
            }
            ("item_completed", "FileChange") if item["status"] == "completed" => {
                for change in item["changes"].as_array().into_iter().flatten() {
                    if let Some(path) = change["path"].as_str() {
                        r.changes.push(clean(path))
                    }
                }
            }
            ("function_call", _)
                if matches!(p["name"].as_str(), Some("exec_command" | "shell_command")) =>
            {
                if let (Some(id), Some(args)) = (p["call_id"].as_str(), p["arguments"].as_str())
                    && let Ok(args) = serde_json::from_str::<Value>(args)
                    && let Some(cmd) = args["cmd"].as_str().or_else(|| args["command"].as_str())
                {
                    calls.insert(id.into(), cmd.into());
                }
            }
            ("function_call_output", _) => {
                if let Some(cmd) = p["call_id"].as_str().and_then(|id| calls.remove(id)) {
                    let output = content(&p["output"]);
                    let exit = output.lines().find_map(|line| {
                        line.strip_prefix("Process exited with code ")?.parse().ok()
                    });
                    r.command(&cmd, &output, exit);
                }
            }
            _ => {}
        }
    }
    for receipt in &mut turns {
        receipt.incomplete |= damaged || receipt.reply.is_empty();
    }
    Ok(turns)
}
