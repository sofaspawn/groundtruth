use super::Receipt;

// Only summarize recognizable command positions. Never replay transcript text.
fn runner(cmd: &str) -> String {
    cmd.split([';', '\n', '&', '|'])
        .filter_map(|part| {
            let mut words = part.split_whitespace();
            let bin = words.next()?.rsplit('/').next()?;
            let args = words.take(3).collect::<Vec<_>>();
            match (bin, args.as_slice()) {
                ("cargo", ["test", ..]) => Some("cargo test"),
                ("groundtruth", ["run", "--", "cargo"]) if part.contains("cargo test") => {
                    Some("cargo test")
                }
                ("pytest", _)
                | ("python" | "python3", ["-m", "pytest", ..])
                | ("uv", ["run", "pytest", ..]) => Some("pytest"),
                ("make", args)
                    if args
                        .iter()
                        .any(|a| matches!(*a, "test" | "check" | "test-c" | "test-linux")) =>
                {
                    Some("make test")
                }
                ("npm" | "yarn" | "pnpm" | "bun" | "go", ["test", ..])
                | ("node", ["--test", ..]) => Some("test"),
                _ => None,
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

fn summary(line: &str) -> bool {
    let text = line.trim_matches(['=', ' ']);
    if text.starts_with("test result: ok.") || text.starts_with("test result: FAILED.") {
        return true;
    }
    let mut words = text.split_whitespace();
    words.next().is_some_and(|n| n.parse::<usize>().is_ok())
        && matches!(
            words.next().map(|w| w.trim_end_matches(',')),
            Some("passed" | "failed" | "skipped" | "deselected" | "error" | "errors" | "ignored")
        )
}

impl Receipt {
    pub fn command(&mut self, cmd: &str, output: &str, exit: Option<i64>) {
        self.commands += 1;
        if exit == Some(0)
            && let Some(sha) = logged_head(cmd, output)
        {
            self.revisions.push((self.commands, sha))
        }
        if exit == Some(0)
            && let Some(check) = workflow(cmd, output, self.commands)
        {
            self.workflows.push(check)
        }
        self.failures += usize::from(exit.is_some_and(|v| v != 0));
        let name = runner(cmd);
        if name.is_empty() {
            return;
        }
        let status = match exit {
            Some(n) if cmd.contains([';', '|', '&', '\n']) => format!("shell exit {n}"),
            Some(n) => format!("exit {n}"),
            None => "exit unknown".into(),
        };
        let mut run = Run {
            command: self.commands,
            runner: name.clone(),
            exit,
            compound: cmd.contains([';', '|', '&', '\n']),
            ..Default::default()
        };
        for line in output.lines() {
            run.observe(line)
        }

        let mut results = output
            .lines()
            .filter(|l| summary(l) || (name.contains("make test") && l.ends_with(" tests passed")))
            .map(|l| l.trim().chars().take(160).collect::<String>())
            .collect::<Vec<_>>();
        for line in output.lines().map(str::trim) {
            let status = if let Some((test, status)) = line
                .strip_prefix("test ")
                .and_then(|s| s.split_once(" ... "))
            {
                Some((test, status.split(',').next().unwrap_or("")))
            } else if line.contains("::") {
                line.split_once(' ')
            } else {
                None
            };
            if let Some((test, status)) = status {
                let item = test.chars().take(140).collect::<String>();
                match status.split_whitespace().next() {
                    Some("ignored" | "SKIPPED" | "DESELECTED") => {
                        run.names.push(format!("Skipped · {item}"));
                        self.not_run.push(item)
                    }
                    Some("ok" | "PASSED") => {
                        run.names.push(format!("Passed · {item}"));
                        self.passed.push(item)
                    }
                    Some("FAILED") => {
                        run.names.push(format!("Failed · {item}"));
                        self.failed.push(item)
                    }
                    _ => {}
                }
            }
        }
        self.runs.push(run);
        if results.is_empty() {
            results.push("no recognized test counts".into())
        }
        self.tests
            .push(format!("{name}  ·  {status}  ·  {}", results.join(" / ")));
    }
}

#[test]
fn distinguish_skips_from_missing_coverage() {
    let mut receipt = Receipt::default();
    receipt.command(
        "cargo test",
        "test a ... ok\ntest b ... ignored, needs device\ntest c ... FAILED",
        Some(101),
    );
    receipt.command("pytest -v", "suite.py::test_x SKIPPED [100%]", Some(0));
    assert_eq!(receipt.passed, ["a"]);
    assert_eq!(receipt.failed, ["c"]);
    assert_eq!(receipt.not_run, ["b", "suite.py::test_x"]);
}

#[derive(Debug, Default, serde::Serialize)]
pub struct Run {
    pub command: usize,
    pub runner: String,
    pub exit: Option<i64>,
    pub compound: bool,
    pub passed: Option<usize>,
    pub failed: usize,
    pub skipped: usize,
    pub summaries: usize,
    pub names: Vec<String>,
}

impl Run {
    fn observe(&mut self, line: &str) {
        let line = line.trim_matches(['=', ' ']);
        let cargo = line.starts_with("test result:");
        if !(cargo && self.runner.contains("cargo test")
            || !cargo && self.runner.contains("pytest"))
        {
            return;
        }
        if !summary(line) {
            return;
        }
        let counts = if cargo {
            line.split_once(". ").map_or("", |(_, s)| s)
        } else {
            line
        };
        let mut words = counts.split_whitespace();
        let mut parsed = false;
        while let Some(n) = words.next().and_then(|w| w.parse::<usize>().ok()) {
            match words.next().unwrap_or("").trim_end_matches([',', ';']) {
                "passed" => self.passed = Some(self.passed.unwrap_or(0).saturating_add(n)),
                "failed" | "error" | "errors" => self.failed = self.failed.saturating_add(n),
                "skipped" | "ignored" | "deselected" | "filtered" => {
                    self.skipped = self.skipped.saturating_add(n)
                }
                _ => break,
            }
            parsed = true;
        }
        if parsed {
            self.summaries += 1
        }
    }
}

#[test]
fn keep_retries_separate() {
    let mut r = Receipt::default();
    r.command("pytest", "1 failed, 3 passed, 2 skipped in 0.4s", Some(1));
    r.command("pytest", "5 passed in 0.4s", Some(0));
    assert_eq!(r.runs[0].failed, 1);
    assert_eq!(r.runs[0].skipped, 2);
    assert_eq!(r.runs[1].passed, Some(5));
}

#[derive(Debug, serde::Serialize)]
pub struct Workflow {
    pub id: String,
    pub command: usize,
    pub conclusion: String,
    pub skipped: Vec<String>,
}

fn workflow(cmd: &str, output: &str, command: usize) -> Option<Workflow> {
    let mut words = cmd.trim().strip_prefix("gh run view ")?.split_whitespace();
    let id = words.next()?;
    if !id.bytes().all(|b| b.is_ascii_digit())
        || !cmd.contains("--json")
        || cmd.matches("gh run view ").count() != 1
    {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(output.lines().next()?).ok()?;
    let (conclusion, skipped) = if let Some(items) = value.as_array() {
        let offset = usize::from(items.first()?.as_str()? == "completed");
        let skipped = items[offset + 1..]
            .iter()
            .filter(|job| job[1] == "skipped")
            .filter_map(|j| j[0].as_str().map(super::clean))
            .collect();
        (items.get(offset)?.as_str()?, skipped)
    } else {
        let skipped = value["jobs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|job| job["conclusion"] == "skipped")
            .filter_map(|j| j["name"].as_str().map(super::clean))
            .collect();
        (value["conclusion"].as_str()?, skipped)
    };
    matches!(conclusion, "success" | "failure" | "cancelled").then(|| Workflow {
        id: id.into(),
        command,
        conclusion: conclusion.into(),
        skipped,
    })
}

#[test]
fn workflow_success_can_include_a_skipped_job() {
    let f = workflow(
        "gh run view 42 --json status,conclusion,jobs",
        r#"["completed","success",["linux","success"],["device","skipped"]]"#,
        3,
    )
    .unwrap();
    assert_eq!(f.skipped, ["device"]);
    assert_eq!(f.id, "42");
}

// Only accept the first result of an unqualified oneline log. Never pass
// arbitrary transcript strings to Git, including revision expressions.
fn logged_head(cmd: &str, output: &str) -> Option<String> {
    let mut parts = cmd.split([';', '\n']).map(str::trim);
    let log = parts.find(|s| s.starts_with("git log "))?;
    let args = log.split_whitespace().skip(2);
    if !log.contains("--oneline")
        || !args.into_iter().all(|s| {
            matches!(s, "--decorate" | "--oneline")
                || s.strip_prefix('-')
                    .is_some_and(|n| n.parse::<usize>().is_ok())
        })
    {
        return None;
    }
    let line = if cmd.trim_start().starts_with(log) {
        output.lines().next()?
    } else {
        let mut lines = output.lines();
        lines.find(|l| l.starts_with("## "))?;
        lines.next()?
    };
    let (sha, _) = line.split_once(' ')?;
    ((7..=64).contains(&sha.len()) && sha.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| sha.to_owned())
}
