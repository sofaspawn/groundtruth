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
            json!({"payload":{"type":"user_message","message":"Update lib.rs"}}),
            json!({"payload":{"type":"task_complete","last_agent_message":"Modified lib.rs"}}),
        ],
    );
    let hook = |phase: &str| {
        run(
            root,
            &["hook", "--codex"],
            json!({"session_id":"s","turn_id":"t","hook_event_name":phase,"prompt":"Update lib.rs","last_assistant_message":"Modified lib.rs"}),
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
            .any(|f| f["category"] == "Requirements"
                && f["verdict"] == "Verified"
                && f["basis"]["state"].as_str().unwrap().len() == 130)
    );
    assert!(
        r[0]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["title"] == "Modified lib.rs" && f["verdict"] == "Verified")
    );
}

fn command(cmd: &str, output: &str, exit: i32) -> Value {
    json!({"payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["sh","-lc",cmd],"aggregated_output":output,"exit_code":exit}}})
}

#[test]
fn claims_use_exact_runs_and_exclude_observations_from_totals() {
    let dir = project();
    let root = dir.path();
    transcript(
        root,
        "codex/sessions/a.jsonl",
        &[
            json!({"type":"session_meta","payload":{"cwd":root,"id":"demo"}}),
            json!({"payload":{"type":"user_message","message":"ship it"}}),
            command("pytest", "28 passed in 1.0s", 0),
            command("pytest", "27 passed, 1 skipped in 0.8s", 0),
            command(
                "gh run view 71 --json status,conclusion,jobs",
                r#"["completed","success",["device","skipped"]]"#,
                0,
            ),
            json!({"payload":{"type":"task_complete","last_agent_message":"| Check | Status |\n|---|---|\n| Python tests | 28 passed |\n| [CI](https://github.com/x/y/actions/runs/71) | Green |\n| [Other](https://github.com/x/y/actions/runs/99) | Green |\n| Hardware | Unverified |"}}),
        ],
    );
    let r = history(root);
    assert_eq!(
        r[0]["totals"],
        json!({"verified":1,"contradicted":1,"unknown":1,"review":3,"files":0})
    );
    let rows = r[0]["findings"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|f| f["verdict"] == "Contradicted"
                && f["evidence"].to_string().contains("27 passed"))
    );
    assert!(
        rows.iter()
            .any(|f| f["title"].as_str().unwrap().contains("device"))
    );
    assert!(
        rows.iter()
            .all(|f| !f["evidence"].as_array().unwrap().is_empty())
    );
}

#[test]
fn empty_and_ambiguous_execution_dont_verify_a_suite() {
    let dir = project();
    let root = dir.path();
    transcript(
        root,
        "codex/sessions/b.jsonl",
        &[
            json!({"type":"session_meta","payload":{"cwd":root,"id":"demo"}}),
            json!({"payload":{"type":"user_message","message":"check it"}}),
            command("pytest; echo done", "1 failed in 0.2s", 0),
            json!({"payload":{"type":"task_complete","last_agent_message":"Tests passed\nAll tests pass\nModified absent.rs\nNo dependency changes"}}),
        ],
    );
    let r = history(root);
    assert_eq!(r[0]["totals"]["unknown"], 4);
    assert_eq!(r[0]["totals"]["verified"], 0);
    assert_eq!(r[0]["totals"]["contradicted"], 0);
}

#[test]
fn git_comparisons_use_observed_commits_only() {
    let dir = project();
    let root = dir.path();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(root)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=a@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    fs::write(root.join("test_main.py"), "def test_ok():\n    assert True").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "before"]);
    let start = git(&["log", "-1", "--oneline"]);
    fs::remove_file(root.join("test_main.py")).unwrap();
    fs::write(root.join("report.md"), "tested").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "after"]);
    let end = git(&["log", "-1", "--oneline"]);
    fs::remove_file(root.join("report.md")).unwrap();
    fs::write(root.join("later.md"), "post-session").unwrap();
    transcript(
        root,
        "codex/sessions/c.jsonl",
        &[
            json!({"type":"session_meta","payload":{"cwd":root,"id":"demo"}}),
            json!({"payload":{"type":"user_message","message":"write a report"}}),
            command("git log -1 --oneline", &start, 0),
            command("git log -1 --oneline", &end, 0),
            json!({"payload":{"type":"task_complete","last_agent_message":"- [Report](report.md)\n- [Later](later.md)"}}),
        ],
    );
    let r = history(root);
    assert_eq!(r[0]["totals"]["files"], 2);
    assert_eq!(r[0]["totals"]["review"], 2);
    let rows = r[0]["findings"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|f| f["title"] == "Linked file · report.md" && f["verdict"] == "Verified")
    );
    assert!(
        rows.iter()
            .any(|f| f["title"] == "Linked file · later.md" && f["verdict"] == "Unknown")
    );
}

#[test]
fn only_assertions_enter_the_ledger() {
    let dir = project();
    let root = dir.path();
    transcript(
        root,
        "codex/sessions/md.jsonl",
        &[
            json!({"type":"session_meta","payload":{"cwd":root,"id":"md"}}),
            json!({"payload":{"type":"user_message","message":"check it"}}),
            json!({"payload":{"type":"task_complete","last_agent_message":"| Key | Action |\n|---|---|\n| Enter | Open |\n\n## Commit history\n- Added ignored.rs\n## Results\nPress j to move.\nLooks beautiful.\n1. Modified real.rs and tests passed.\nEdited real.rs\nThe app displays a logo.\n~~~\nAdded fake.rs\n~~~"}}),
        ],
    );
    let r = history(root);
    assert_eq!(r[0]["totals"]["unknown"], 3, "{}", r[0]["findings"]);
}

#[test]
fn evaluate_ledger_corpus() {
    let dir = project();
    let root = dir.path();
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/ledger.json")).unwrap();
    for (i, c) in cases.iter().enumerate() {
        let mut rows = vec![
            json!({"type":"session_meta","payload":{"cwd":root,"id":i.to_string()}}),
            json!({"payload":{"type":"user_message","message":"Task"}}),
        ];
        if let Some(run) = c["run"].as_array() {
            rows.push(command(
                "pytest",
                run[0].as_str().unwrap(),
                run[1].as_i64().unwrap() as i32,
            ))
        }
        rows.push(json!({"payload":{"type":"task_complete","last_agent_message":c["reply"]}}));
        transcript(root, &format!("codex/sessions/{i}.jsonl"), &rows)
    }
    let start = std::time::Instant::now();
    let actual = history(root);
    let elapsed = start.elapsed();
    let (mut tp, mut fp, mut missed, mut decided, mut errors) = (0, 0, 0, 0, 0);
    assert_eq!(actual.as_array().unwrap().len(), cases.len());
    for r in actual.as_array().unwrap() {
        let idx = r["session"].as_str().unwrap().parse::<usize>().unwrap();
        let mut expected = cases[idx]["expect"].as_array().unwrap().clone();
        for f in r["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| !f["claim"].is_null())
        {
            if let Some(i) = expected.iter().position(|x| x[0] == f["title"]) {
                tp += 1;
                decided += usize::from(f["verdict"] != "Unknown");
                errors += usize::from(expected.remove(i)[1] != f["verdict"]);
            } else {
                fp += 1;
                eprintln!("unexpected {idx} {f}")
            }
        }
        missed += expected.len();
    }
    println!(
        "{}",
        json!({"turns":cases.len(),"precision":tp as f64/(tp+fp) as f64,"false_positives":fp,"false_negatives":missed,"incorrect_verdicts":errors,"coverage":decided as f64/(tp+missed) as f64,"elapsed_us":elapsed.as_micros(),"inference_calls":0,"inference_cost_usd":0})
    );
    assert_eq!((fp, missed, errors), (0, 0, 0))
}

#[test]
#[ignore = "requires Linux user namespaces and bubblewrap"]
fn active_evidence_survives_reload_without_rewriting_history() {
    let dir = project();
    let root = dir.path();
    fs::write(root.join("app.py"), "print('wrong')").unwrap();
    transcript(
        root,
        "codex/sessions/demo.jsonl",
        &[
            json!({"type":"session_meta","payload":{"cwd":root,"id":"s"}}),
            json!({"payload":{"type":"user_message","message":"python3 app.py prints \"hello\""}}),
            json!({"payload":{"type":"task_complete","last_agent_message":"Implementation is complete."}}),
        ],
    );
    run(root, &["verify", "--last"], Value::Null);
    let r = history(root);
    let rows = r[0]["findings"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|f| f["category"] == "Active" && f["verdict"] == "Contradicted"),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|f| f["category"] == "Requirements" && f["verdict"] == "Unknown")
    );
    assert_eq!(r[0]["totals"]["verified"], 0);
}
