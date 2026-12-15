//! Reconstruct only the changed paths between two observed commits.
// No checkout, network fetch, external diff driver or transcript execution.
use crate::{
    model::{FileState, Snapshot},
    repo::{Repo, is_manifest, parse_manifest},
    test_signals,
};
use anyhow::{Result, ensure};
use std::process::Command;

pub fn git(repo: &Repo, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .current_dir(&repo.root)
        .args(args)
        .output()?;
    ensure!(out.status.success(), "Unavailable local Git evidence");
    Ok(out.stdout)
}

pub fn resolve(repo: &Repo, sha: &str) -> Result<String> {
    ensure!(
        (7..=64).contains(&sha.len()) && sha.bytes().all(|c| c.is_ascii_hexdigit()),
        "Expected a Git object ID"
    );
    let out = git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{sha}^{{commit}}"),
        ],
    )?;
    let full = String::from_utf8(out)?.trim().to_string();
    ensure!(full.starts_with(sha), "Ambiguous object ID");
    Ok(full)
}

pub fn compare(repo: &Repo, start: &str, end: &str) -> Result<[Snapshot; 2]> {
    git(repo, &["merge-base", "--is-ancestor", start, end])?;
    let raw = git(
        repo,
        &[
            "diff-tree",
            "--no-commit-id",
            "--no-ext-diff",
            "--no-renames",
            "--no-abbrev",
            "--raw",
            "-r",
            "-z",
            start,
            end,
        ],
    )?;
    let text = String::from_utf8(raw)?;
    let mut trees = [Snapshot::new(), Snapshot::new()];
    let mut fields = text.split_terminator('\0');
    while let Some(header) = fields.next() {
        let path = fields
            .next()
            .ok_or_else(|| anyhow::anyhow!("Missing changed path"))?;
        let parts: Vec<_> = header.trim_start_matches(':').split_whitespace().collect();
        ensure!(parts.len() == 5, "Invalid Git diff record");
        for (i, tree) in trees.iter_mut().enumerate() {
            let mode = parts[i];
            if mode == "000000" {
                continue;
            }
            let oid = parts[i + 2];
            let mut state = FileState {
                surface: None,
                digest: format!("{mode} {oid}"),
                dependencies: None,
                signals: None,
            };
            if mode.starts_with("100")
                && (crate::static_scan::relevant(path)
                    || test_signals::is_test(path)
                    || is_manifest(path))
            {
                let size = String::from_utf8(git(repo, &["cat-file", "-s", oid])?)?
                    .trim()
                    .parse::<usize>()?;
                if size <= 4 * 1024 * 1024 {
                    let body = git(repo, &["cat-file", "blob", oid])?;
                    if is_manifest(path) {
                        state.dependencies = parse_manifest(path, &body).ok()
                    } else {
                        state.surface = crate::static_scan::scan(path, &body);
                        if test_signals::is_test(path) {
                            state.signals = test_signals::scan(&body)
                        }
                    }
                }
            }
            tree.insert(path.to_owned(), state);
        }
    }
    Ok(trees)
}
