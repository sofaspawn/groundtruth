use super::*;
use std::collections::HashMap;

pub(super) fn read(path: &Path, root: &Path) -> std::io::Result<Vec<Receipt>> {
    let mut turns = Vec::<Receipt>::new();
    let mut tools = HashMap::new();
    let mut damaged = false;
    for record in lines(path)? {
        let Some(row) = record else {
            damaged = true;
            continue;
        };
        if row["isSidechain"] == true || row["isMeta"] == true {
            continue;
        }
        let parts = &row["message"]["content"];
        let role = row["type"].as_str().unwrap_or_default();
        if role == "user"
            && !parts
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v["type"] == "tool_result"))
        {
            if !belongs(&row["cwd"], root) {
                return Ok(vec![]);
            }
            let prompt = content(parts);
            if prompt.is_empty() || prompt.starts_with("<local-command") {
                continue;
            }
            turns.push(Receipt {
                provider: "Claude Code",
                session: row["sessionId"].as_str().unwrap_or_default().into(),
                at: row["timestamp"].as_str().unwrap_or_default().into(),
                prompt,
                ..Default::default()
            });
            tools.clear();
            continue;
        }
        let Some(r) = turns.last_mut() else { continue };
        for part in parts.as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("text") if role == "assistant" => {
                    if !r.reply.is_empty() {
                        r.updates.push(std::mem::take(&mut r.reply))
                    }
                    r.reply = content(&part["text"]);
                }
                Some("tool_use") => {
                    if !r.reply.is_empty() {
                        r.updates.push(std::mem::take(&mut r.reply))
                    }
                    if let Some(id) = part["id"].as_str() {
                        tools.insert(id.to_owned(), part.clone());
                    }
                }
                Some("tool_result") => {
                    let Some(tool) = part["tool_use_id"].as_str().and_then(|id| tools.remove(id))
                    else {
                        continue;
                    };
                    let failed = part["is_error"] == true;
                    match tool["name"].as_str() {
                        Some("Bash") => r.command(
                            &content(&tool["input"]["command"]),
                            &content(&part["content"]),
                            failed.then_some(1),
                        ),
                        Some("Write" | "Edit" | "MultiEdit") if !failed => {
                            r.changes.push(content(&tool["input"]["file_path"]))
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
    for receipt in &mut turns {
        receipt.incomplete |= damaged || receipt.reply.is_empty();
    }
    Ok(turns)
}
