//! Stage only regular Python source, never the worktree or Git metadata.
use super::*;
use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};
use std::{
    fs::{self, File},
    io::Read,
    os::unix::fs::MetadataExt,
    path::Path,
};

fn stage(root: &Path, snapshot: &Snapshot, dest: &Path, script: Option<&str>) -> Result<()> {
    let dir = File::open(root)?;
    let mut total = 0;
    let mut count = 0;
    for (name, state) in snapshot {
        if !name.ends_with(".py")
            || script.is_some_and(|s| s != name)
            || name.split('/').any(|p| p.starts_with('.'))
        {
            continue;
        }
        count += 1;
        ensure!(count <= 256, "Too many source files");
        let file = File::from(openat2(
            &dir,
            name.as_str(),
            OFlags::RDONLY | OFlags::NONBLOCK,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
        )?);
        let meta = file.metadata()?;
        ensure!(meta.is_file() && meta.nlink() == 1, "Unsupported file");
        let mut bytes = vec![];
        file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
        total += bytes.len();
        ensure!(
            bytes.len() <= 1024 * 1024 && total <= 8 * 1024 * 1024,
            "Source exceeds staging budget"
        );
        let mut hash = Sha256::new();
        hash.update(b"file");
        hash.update([u8::from(meta.mode() & 0o111 != 0)]);
        hash.update(&bytes);
        ensure!(
            format!("{:x}", hash.finalize()) == state.digest,
            "Source changed during staging"
        );
        let target = dest.join(name);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::write(target, bytes)?;
    }
    ensure!(count > 0, "No eligible Python source");
    Ok(())
}

pub(super) fn check(
    root: &Path,
    snapshot: &Snapshot,
    case: Option<(&str, &str)>,
    pattern: &str,
    cancel: &AtomicBool,
) -> Result<(Verdict, String)> {
    let dir = tempfile::tempdir()?;
    stage(root, snapshot, dir.path(), case.map(|(path, _)| path))?;
    let args = if let Some((path, _)) = case {
        vec![path]
    } else {
        vec!["-m", "unittest", "discover", "-s", ".", "-p", pattern]
    };
    let run = sandbox::run(dir.path(), &args, cancel, Duration::from_secs(6))?;
    ensure!(
        run.status == Some(0),
        "No successful process exit ({:?})",
        run.status
    );
    if let Some((_, expected)) = case {
        let output = String::from_utf8(run.stdout)?;
        let observed = output.strip_suffix('\n').unwrap_or(&output);
        let verdict = if expected == observed {
            Verdict::Verified
        } else {
            Verdict::Contradicted
        };
        return Ok((
            verdict,
            format!(
                "Exit 0 · expected {expected:?} · observed {:?} · stdout SHA-256 {:x}",
                observed.chars().take(160).collect::<String>(),
                Sha256::digest(output.as_bytes())
            ),
        ));
    }
    let summary = String::from_utf8(run.stderr)?;
    let count = summary
        .lines()
        .rev()
        .find_map(|l| {
            l.strip_prefix("Ran ")?
                .split_whitespace()
                .next()?
                .parse::<usize>()
                .ok()
        })
        .unwrap_or(0);
    ensure!(
        count > 0 && summary.trim_end().ends_with("\nOK"),
        "No unambiguous passing unittest summary"
    );
    Ok((
        Verdict::Verified,
        format!("Exit 0 · unittest reported {count} tests · OK"),
    ))
}

#[test]
#[ignore = "requires Linux user namespaces and bubblewrap"]
fn check_observed_output() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .output()
        .unwrap();
    fs::write(root.join("app.py"), "print('hello')").unwrap();
    fs::write(root.join("test_app.py"),"import unittest\nclass Example(unittest.TestCase):\n def test_case(self): self.assertTrue(True)").unwrap();
    let snap = crate::repo::Repo::open(root).unwrap().snapshot().unwrap();
    let run = |case| {
        check(root, &snap, case, "test*.py", &AtomicBool::new(false))
            .unwrap()
            .0
    };
    assert_eq!(run(Some(("app.py", "hello"))), Verdict::Verified);
    assert_eq!(run(Some(("app.py", "wrong"))), Verdict::Contradicted);
    assert_eq!(run(None), Verdict::Verified);
    fs::write(root.join("app.py"), "print('wrong')").unwrap();
    assert!(
        check(
            root,
            &snap,
            Some(("app.py", "wrong")),
            "",
            &AtomicBool::new(false)
        )
        .is_err()
    );
}
