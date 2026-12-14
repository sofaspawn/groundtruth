use super::Receipt;

// Only summarize recognizable command positions. Never replay transcript text.
fn runner(cmd: &str) -> Option<&'static str> {
    cmd.split([';', '\n', '&', '|']).find_map(|part| {
        let mut words = part.split_whitespace();
        let bin = words.next()?.rsplit('/').next()?;
        let args = words.take(3).collect::<Vec<_>>();
        match (bin, args.as_slice()) {
            ("cargo", ["test", ..]) => Some("cargo test"),
            ("pytest", _)
            | ("python" | "python3", ["-m", "pytest", ..])
            | ("uv", ["run", "pytest", ..]) => Some("pytest"),
            ("make", ["test" | "check" | "test-c" | "test-linux", ..]) => Some("make"),
            ("npm" | "yarn" | "pnpm" | "bun" | "go", ["test", ..]) | ("node", ["--test", ..]) => {
                Some("test")
            }
            _ => None,
        }
    })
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
        let Some(name) = runner(cmd) else { return };
        let status = match exit {
            Some(n) if cmd.contains([';', '|', '&', '\n']) => format!("shell exit {n}"),
            Some(n) => format!("exit {n}"),
            None => "exit unknown".into(),
        };
        let mut results = output
            .lines()
            .filter(|l| summary(l))
            .map(|l| l.trim().chars().take(160).collect::<String>())
            .collect::<Vec<_>>();
        if results.is_empty() {
            results.push("no recognized test counts".into())
        }
        self.tests
            .push(format!("{name}  ·  {status}  ·  {}", results.join(" / ")));
    }
}
