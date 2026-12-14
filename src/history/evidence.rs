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
                    Some("ignored" | "SKIPPED" | "DESELECTED") => self.not_run.push(item),
                    Some("ok" | "PASSED") => self.passed.push(item),
                    Some("FAILED") => self.failed.push(item),
                    _ => {}
                }
            }
        }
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
