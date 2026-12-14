use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::TempDir;

fn run(root: &Path, args: &[&str], input: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_groundtruth"))
        .current_dir(root)
        .env("CODEX_HOME", root.join(".git/codex"))
        .env("CLAUDE_CONFIG_DIR", root.join(".git/claude"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    if args[0] == "history" {
        serde_json::from_slice(&out.stdout).unwrap()
    } else {
        Value::Null
    }
}
fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    dir
}
fn transcript(root: &Path, file: &str, rows: &[Value]) {
    let path = root.join(".git").join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
}
fn history(root: &Path) -> Value {
    run(root, &["history", "--json"], Value::Null)["receipts"].take()
}

#[test]
fn offline_codex_turns_are_isolated_and_scoped_to_project() {
    let dir = project();
    let root = dir.path();
    let mut rows = vec![
        json!({"type":"session_meta","payload":{"cwd":root,"id":"s"}}),
        json!({"payload":{"type":"task_started","turn_id":"one"}}),
        json!({"timestamp":"2026-02-01","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"text":"Fix tests"}]}}}),
        json!({"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["sh","-c","pytest"],"aggregated_output":"3 passed, 1 skipped in 0.2s","exit_code":0}}}),
        json!({"payload":{"type":"task_complete","last_agent_message":"Fixed"}}),
        json!({"timestamp":"2026-02-02","payload":{"type":"user_message","message":"Explain"}}),
    ];
    transcript(root, "codex/sessions/2026/02/01/a.jsonl", &rows);
    rows[0]["payload"]["source"] = json!({"subagent":{}});
    transcript(root, "codex/sessions/child.jsonl", &rows);
    rows[0] = json!({"type":"session_meta","payload":{"cwd":root.with_extension("other")}});
    transcript(root, "codex/archived_sessions/other.jsonl", &rows);
    let r = history(root);
    assert_eq!(r.as_array().unwrap().len(), 2);
    assert_eq!(r[0]["prompt"], "Explain");
    assert_eq!(r[0]["commands"], 0);
    assert_eq!(r[0]["incomplete"], true);
    assert_eq!(r[1]["reply"], "Fixed");
    assert!(r[1]["tests"][0].as_str().unwrap().contains("1 skipped"));
    assert!(!root.join(".git/groundtruth").exists());
}

#[test]
fn claude_tool_results_are_evidence_and_never_prompts() {
    let dir = project();
    let root = dir.path();
    transcript(
        root,
        "claude/projects/example/s.jsonl",
        &[
            json!({"type":"user","cwd":root,"message":{"content":"Test it"}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"I will test"},{"type":"tool_use","id":"1","name":"Bash","input":{"command":"cargo test"}}]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"1","content":"test result: ok. 1 passed; 0 failed; 2 ignored"}]}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"Done"}]}}),
        ],
    );
    let r = history(root);
    assert_eq!(r.as_array().unwrap().len(), 1);
    assert_eq!(r[0]["reply"], "Done");
    assert_eq!(r[0]["updates"][0], "I will test");
    assert!(r[0]["tests"][0].as_str().unwrap().contains("2 ignored"));
}

#[test]
fn frozen_receipt_survives_later_edits() {
    let dir = project();
    let root = dir.path();
    transcript(
        root,
        "codex/sessions/demo.jsonl",
        &[
            json!({"type":"session_meta","payload":{"cwd":root,"id":"s"}}),
            json!({"payload":{"type":"task_started","turn_id":"t"}}),
            json!({"payload":{"type":"user_message","message":"Fix code"}}),
            json!({"payload":{"type":"task_complete","last_agent_message":"Modified lib.rs"}}),
        ],
    );
    let hook = |phase: &str| {
        run(
            root,
            &["hook", "--codex"],
            json!({"session_id":"s","turn_id":"t","hook_event_name":phase,"prompt":"Fix code","last_assistant_message":"Modified lib.rs"}),
        )
    };
    hook("SessionStart");
    fs::write(root.join("lib.rs"), "before").unwrap();
    hook("UserPromptSubmit");
    fs::write(root.join("lib.rs"), "after").unwrap();
    hook("Stop");
    fs::write(root.join("lib.rs"), "before").unwrap();
    let r = history(root);
    assert!(
        r[0]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["title"] == "Modified lib.rs" && f["verdict"] == "Verified")
    );
}
