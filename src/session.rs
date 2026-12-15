use crate::{
    model::*,
    repo::{Repo, fingerprint},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn identifier() -> String {
    format!(
        "{}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id()
    )
}

impl Repo {
    pub(crate) fn lock(&self) -> Result<File> {
        fs::create_dir_all(&self.data)?;
        let lock = File::create(self.data.join("lock"))?;
        lock.lock()?;
        Ok(lock)
    }

    fn save(&self, s: &Session) -> Result<()> {
        let tmp = self.data.join("writing");
        fs::write(&tmp, serde_json::to_vec(s)?)?;
        fs::rename(tmp, self.data.join(format!("{}.json", s.id)))?;
        Ok(())
    }

    pub fn start(&self, agent: Option<String>) -> Result<()> {
        let _lock = self.lock()?;
        let s = Session {
            id: identifier(),
            agent,
            started: now(),
            baseline: self.snapshot()?,
            events: vec![Event {
                at: now(),
                kind: EventKind::Started,
            }],
        };
        self.save(&s)
    }

    pub fn latest(&self) -> Result<Session> {
        let path = fs::read_dir(&self.data)
            .context("Run groundtruth init first")?
            .map(|e| e.map(|e| e.path()))
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .max()
            .context("Run groundtruth init first")?;
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }

    pub fn record(&self, id: &str, kind: EventKind) -> Result<()> {
        let _lock = self.lock()?;
        self.record_locked(id, kind)
    }

    pub(crate) fn record_locked(&self, id: &str, kind: EventKind) -> Result<()> {
        let mut s = self.latest()?;
        ensure!(s.id == id, "Session changed while recording");
        s.events.push(Event { at: now(), kind });
        self.save(&s)
    }

    pub fn test(&self, args: &[String]) -> Result<i32> {
        ensure!(
            args.starts_with(&["cargo".into(), "test".into()]),
            "Supported command is cargo test [arguments]"
        );
        let session = self.latest()?;
        let id = identifier();
        let before = fingerprint(&self.snapshot()?);
        let command = if args.len() == 2 {
            "cargo test"
        } else {
            "cargo test [arguments redacted]"
        };
        self.record(
            &session.id,
            EventKind::TestStarted {
                id: id.clone(),
                command: command.into(),
                before,
            },
        )?;
        let mut child = Command::new("cargo")
            .args(&args[1..])
            .current_dir(&self.root)
            .stdout(Stdio::piped())
            .spawn()?;
        let (mut passed, mut failed, mut skipped) = (0, 0, 0);
        for line in BufReader::new(child.stdout.take().unwrap()).split(b'\n') {
            let bytes = line?;
            io::stdout().write_all(&bytes)?;
            io::stdout().write_all(b"\n")?;
            if let Some((p, f, s)) = counts(&String::from_utf8_lossy(&bytes)) {
                passed += p;
                failed += f;
                skipped += s;
            }
        }
        let code = child.wait()?.code();
        let after = fingerprint(&self.snapshot()?);
        self.record(
            &session.id,
            EventKind::TestFinished {
                id,
                code,
                after,
                passed,
                failed,
                skipped,
            },
        )?;
        Ok(code.unwrap_or(1))
    }
}

fn counts(line: &str) -> Option<(usize, usize, usize)> {
    let rest = line
        .strip_prefix("test result: ok. ")
        .or_else(|| line.strip_prefix("test result: FAILED. "))?;
    let (p, rest) = rest.split_once(" passed; ")?;
    let (f, tail) = rest.split_once(" failed;")?;
    let skipped = tail
        .split(';')
        .filter_map(|part| {
            let (n, kind) = part.trim().split_once(' ')?;
            matches!(kind, "ignored" | "filtered out")
                .then(|| n.parse::<usize>().ok())
                .flatten()
        })
        .sum();
    Some((p.parse().ok()?, f.parse().ok()?, skipped))
}

#[test]
fn distinguish_filters_and_ignored_tests_from_passes() {
    assert_eq!(
        counts(
            "test result: ok. 4 passed; 0 failed; 2 ignored; 0 measured; 3 filtered out; finished in 0.00s"
        ),
        Some((4, 0, 5))
    );
}
