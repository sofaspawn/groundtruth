use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

struct Project(TempDir);
impl Project {
    fn new() -> Self {
        let p = Self(tempfile::tempdir().unwrap());
        p.git(&["init", "-q"]);
        p
    }
    fn git(&self, args: &[&str]) {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(self.0.path())
                .status()
                .unwrap()
                .success()
        );
    }
    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.path().join(path), text).unwrap();
    }
    fn invoke(&self, args: &[&str], input: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_groundtruth"))
            .args(args)
            .current_dir(self.0.path())
            .env("CARGO_NET_OFFLINE", "true")
            .env("XDG_STATE_HOME", self.0.path().join(".git/state"))
            .env_remove("CARGO_TARGET_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> Output {
        let o = self.invoke(args, "");
        assert!(o.status.success(), "{o:?}");
        o
    }
    fn audit(&self) -> Value {
        serde_json::from_slice(&self.ok(&["audit", "--last", "--json"]).stdout).unwrap()
    }
    fn hook(&self, data: Value) {
        let o = self.invoke(&["hook"], &data.to_string());
        assert!(o.status.success(), "{o:?}");
    }
}
fn finding<'a>(report: &'a Value, title: &str) -> &'a Value {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["title"] == title)
        .unwrap_or_else(|| panic!("{title} missing: {report}"))
}

#[test]
fn dirty_baseline_and_missing_evidence() {
    let p = Project::new();
    p.write("tracked", "initial");
    p.git(&["add", "tracked"]);
    p.write("tracked", "dirty");
    p.write("untracked", "existing");
    p.ok(&["init"]);
    assert_eq!(p.audit()["findings"].as_array().unwrap().len(), 1);
    p.ok(&[
        "summary",
        "Modified tracked\nModified untracked\nTests passed\nModified absent",
    ]);
    p.write("untracked", "new");
    let report = p.audit();
    for (name, expected) in [
        ("Modified tracked", "Contradicted"),
        ("Modified untracked", "Verified"),
        ("Modified absent", "Unknown"),
        ("Recorded tests passed", "Unknown"),
    ] {
        assert_eq!(finding(&report, name)["verdict"], expected);
    }
    fs::remove_file(p.0.path().join("tracked")).unwrap();
    assert_eq!(finding(&p.audit(), "Deleted tracked")["category"], "Files");
}

#[test]
fn dependency_tables_and_parse_errors() {
    let p = Project::new();
    p.write("Cargo.toml", "[dependencies]\nold='1'");
    p.write("package.json", "{}");
    p.ok(&["init"]);
    p.ok(&["summary", "No dependency changes"]);
    p.write("Cargo.toml", "[dependencies]\nold='2'");
    p.write("package.json", r#"{"devDependencies":{"demo":"1"}}"#);
    let report = p.audit();
    let f = finding(&report, "Dependencies unchanged");
    assert_eq!(f["verdict"], "Contradicted");
    assert_eq!(f["evidence"].as_array().unwrap().len(), 2);
    p.write("Cargo.toml", "[dependencies]\nold='1'");
    p.write("package.json", "{");
    assert_eq!(
        finding(&p.audit(), "Dependencies unchanged")["verdict"],
        "Unknown"
    );
}

#[test]
fn real_cargo_runs_and_freshness() {
    let p = Project::new();
    p.write(".gitignore", "/target\n/Cargo.lock\n");
    p.write(
        "Cargo.toml",
        "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n[lib]\npath='lib.rs'",
    );
    p.write("lib.rs", "#[test] fn works(){}");
    p.ok(&["init"]);
    p.ok(&["summary", "Tests passed"]);
    p.ok(&["run", "--", "cargo", "test", "works"]);
    let later = p.audit();
    assert_eq!(
        finding(&later, "Recorded tests passed")["verdict"],
        "Unknown"
    );
    assert_eq!(finding(&later, "Latest test run")["verdict"], "Verified");
    p.ok(&["summary", "Tests passed\nAll tests passed"]);
    let report = p.audit();
    assert_eq!(
        finding(&report, "Recorded tests passed")["verdict"],
        "Verified"
    );
    assert_eq!(finding(&report, "All tests passed")["verdict"], "Unknown");
    p.write("lib.rs", "#[test] fn fails(){panic!()}");
    assert!(
        finding(&p.audit(), "Recorded tests passed")["explanation"]
            .as_str()
            .unwrap()
            .contains("Stale")
    );
    assert!(
        !p.invoke(&["run", "--", "cargo", "test"], "")
            .status
            .success()
    );
    p.ok(&["summary", "Tests passed"]);
    assert_eq!(
        finding(&p.audit(), "Recorded tests passed")["verdict"],
        "Contradicted"
    );
    p.ok(&["run", "--", "cargo", "test", "no_match"]);
    p.ok(&["summary", "Tests passed"]);
    assert_eq!(
        finding(&p.audit(), "Recorded tests passed")["verdict"],
        "Unknown"
    );
}

#[test]
fn claude_hooks_preserve_settings_and_discard_raw_content() {
    let p = Project::new();
    fs::create_dir(p.0.path().join(".claude")).unwrap();
    p.write(
        ".claude/settings.local.json",
        r#"{"permissions":{},"hooks":{"Stop":[{"hooks":[]}]}}"#,
    );
    p.ok(&["init", "--claude"]);
    p.ok(&["init", "--claude"]);
    let settings: Value =
        serde_json::from_slice(&fs::read(p.0.path().join(".claude/settings.local.json")).unwrap())
            .unwrap();
    assert_eq!(settings["permissions"], json!({}));
    assert_eq!(settings["hooks"]["Stop"].as_array().unwrap().len(), 2);
    p.hook(json!({"hook_event_name":"SessionStart","session_id":"a"}));
    p.hook(json!({"hook_event_name":"PostToolUse","session_id":"a","tool_name":"Bash","tool_response":{"stdout":"secret"}}));
    p.write("new", "x");
    p.hook(json!({"hook_event_name":"Stop","session_id":"a","last_assistant_message":"Modified new\nNot all tests passed\nsecret"}));
    let report = p.audit();
    assert_eq!(report["timeline"].as_array().unwrap().len(), 3);
    assert_eq!(finding(&report, "Added new")["claim"]["Modified"], "new");
    assert!(finding(&report, "Recorded tests passed")["claim"].is_null());
    assert!(!report.to_string().contains("secret"));
    assert!(
        !p.invoke(
            &["hook"],
            r#"{"hook_event_name":"SessionEnd","session_id":"b"}"#
        )
        .status
        .success()
    );
}

#[test]
fn codex_and_claude_have_separate_hooks_and_session_identity() {
    let p = Project::new();
    p.ok(&["init", "--both"]);
    p.ok(&["init", "--codex"]);
    let settings: Value =
        serde_json::from_slice(&fs::read(p.0.path().join(".codex/hooks.json")).unwrap()).unwrap();
    assert_eq!(settings["hooks"]["Stop"].as_array().unwrap().len(), 1);
    assert_eq!(
        settings["hooks"]["Stop"][0]["hooks"][0]["command"],
        "groundtruth hook --codex"
    );
    assert!(settings["hooks"].get("PostToolUseFailure").is_none());
    let hook = |event: Value| {
        let output = p.invoke(&["hook", "--codex"], &event.to_string());
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty());
    };
    hook(json!({"hook_event_name":"SessionStart","source":"startup","session_id":"x"}));
    p.write("changed", "test");
    hook(json!({"hook_event_name":"SessionStart","source":"compact","session_id":"x"}));
    hook(
        json!({"hook_event_name":"PreToolUse","tool_name":"Bash","session_id":"x","tool_input":{"command":"cargo test"}}),
    );
    hook(
        json!({"hook_event_name":"PostToolUse","tool_name":"Bash","session_id":"x","tool_response":"success"}),
    );
    hook(
        json!({"hook_event_name":"Stop","session_id":"x","last_assistant_message":"Modified changed\nTests passed"}),
    );
    let report = p.audit();
    assert_eq!(report["provider"], "Codex");
    assert_eq!(finding(&report, "Added changed")["verdict"], "Verified");
    assert_eq!(
        finding(&report, "Recorded tests passed")["verdict"],
        "Unknown"
    );
    assert!(
        finding(&report, "Recorded tests passed")["explanation"]
            .as_str()
            .unwrap()
            .contains("hook")
    );
    let end = json!({"hook_event_name":"SessionEnd","session_id":"x"});
    assert!(
        !p.invoke(&["hook", "--claude"], &end.to_string())
            .status
            .success()
    );
    hook(end);
    assert_eq!(p.audit()["status"], "Ended");
}

#[test]
fn warns_about_weaker_tests_and_deleted_files_without_asserting_intent() {
    let p = Project::new();
    p.write(
        "test_auth.py",
        "def test_login():\n    assert response == 200",
    );
    p.write("math.test.js", "test('math', () => {})");
    p.ok(&["init"]);
    p.write(
        "test_auth.py",
        "@pytest.mark.skip\ndef test_login():\n    assert response",
    );
    fs::remove_file(p.0.path().join("math.test.js")).unwrap();
    let report = p.audit();
    let risks: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["category"] == "Risks")
        .collect();
    assert_eq!(risks.len(), 2);
    assert!(risks.iter().all(|f| f["verdict"] == "Unknown"));
    assert!(report.to_string().contains("Explicit comparisons"));
    assert!(report.to_string().contains("Skip markers"));
}

#[test]
fn constant_assertion_is_a_risk_even_when_counts_match() {
    let p = Project::new();
    p.write("test_example.py", "def test_ok():\n    assert result");
    p.ok(&["init"]);
    p.write("test_example.py", "def test_ok():\n    assert True");
    let report = p.audit();
    let risk = finding(&report, "Possible test weakening · test_example.py");
    assert_eq!(risk["verdict"], "Unknown");
    assert!(risk["evidence"].to_string().contains("Constant assertions"));
}

#[test]
fn check_file_operations_against_their_direction() {
    let p = Project::new();
    p.write("existing.rs", "original");
    p.write("old.rs", "old");
    p.ok(&["init"]);
    p.write("existing.rs", "changed");
    p.write("new.rs", "new");
    fs::remove_file(p.0.path().join("old.rs")).unwrap();
    p.ok(&[
        "summary",
        "Added existing.rs\nDeleted old.rs\nCreated new.rs",
    ]);
    let report = p.audit();
    assert_eq!(
        finding(&report, "Added existing.rs")["verdict"],
        "Contradicted"
    );
    assert_eq!(
        finding(&report, "Deleted old.rs")["claim"]["Deleted"],
        "old.rs"
    );
    assert_eq!(finding(&report, "Added new.rs")["claim"]["Added"], "new.rs");
}

#[test]
fn cli_init_registers_the_worktree_once() {
    let p = Project::new();
    p.ok(&["init", "--manual"]);
    p.ok(&["init", "--manual"]);
    let path = p.0.path().join(".git/state/groundtruth/projects.json");
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(saved["roots"], json!([p.0.path().canonicalize().unwrap()]));
}
#[test]
fn static_changes_are_review_signals_only() {
    let p = Project::new();
    p.write("api.rs", "pub fn old() {}\npub fn stay() {}");
    p.write("tsconfig.json", r#"{"compilerOptions":{"strict":true}}"#);
    p.ok(&["init", "--manual"]);
    p.write("api.rs", "pub fn stay() {}");
    p.write("tsconfig.json", r#"{"compilerOptions":{"strict":false}}"#);
    let report = p.audit();
    let flags: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["category"] == "Risks")
        .collect();
    assert_eq!(flags.len(), 2);
    assert!(flags.iter().all(|f| f["verdict"] == "Unknown"));
}

#[test]
fn stale_stop_does_not_supply_current_claims() {
    let p = Project::new();
    for (phase, turn) in [
        ("SessionStart", "a"),
        ("UserPromptSubmit", "b"),
        ("Stop", "a"),
    ] {
        p.hook(json!({"session_id":"s","turn_id":turn,"hook_event_name":phase,"prompt":"Add b.rs","last_assistant_message":"Modified wrong.rs"}));
    }
    assert!(!p.audit().to_string().contains("wrong.rs"));
}
#[test]
#[cfg(target_os = "linux")]
fn source_contracts_are_exact_and_skip_links() {
    let p = Project::new();
    p.write("index.js", "// hello\nexport const answer = 42;");
    std::os::unix::fs::symlink("index.js", p.0.path().join("shortcut")).unwrap();
    for (path, needle, want) in [
        ("index.js", "answer", "Verified"),
        ("index.js", "43", "Contradicted"),
        ("shortcut", "answer", "Unknown"),
    ] {
        let output = p.ok(&[
            "verify",
            "--check",
            &format!("File {path} contains \"{needle}\""),
        ]);
        let f: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(f["verdict"], want);
    }
}
