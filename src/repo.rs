use crate::model::*;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone)]
pub struct Repo {
    pub root: PathBuf,
    pub data: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .env("GIT_NO_LAZY_FETCH", "1")
        .current_dir(dir)
        .args(args)
        .output()?;
    ensure!(
        out.status.success(),
        "git failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?.trim_end_matches('\n').into())
}

impl Repo {
    pub fn open(dir: &Path) -> Result<Self> {
        let root = git(dir, &["rev-parse", "--show-toplevel"])?.into();
        let data =
            PathBuf::from(git(dir, &["rev-parse", "--absolute-git-dir"])?).join("groundtruth");
        Ok(Self { root, data })
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        let first = self.scan()?;
        ensure!(
            first == self.scan()?,
            "Working tree changed during inspection. Retry when stable."
        );
        Ok(first)
    }

    fn scan(&self) -> Result<Snapshot> {
        let paths = git(
            &self.root,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ],
        )?;
        let mut files = Snapshot::new();
        for name in paths.split_terminator('\0') {
            let path = self.root.join(name);
            let meta = match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                m => m?,
            };
            if meta.is_dir() {
                continue;
            }
            let mut hash = Sha256::new();
            let mut dependencies = None;
            let mut signals = None;
            let mut surface = None;
            if meta.is_symlink() {
                hash.update(b"link");
                hash.update(fs::read_link(path)?.as_os_str().as_encoded_bytes());
            } else {
                ensure!(meta.is_file(), "Unsupported file: {name}");
                hash.update(b"file");
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    hash.update([u8::from(meta.permissions().mode() & 0o111 != 0)]);
                }
                let mut file = fs::File::open(&path).with_context(|| name.to_owned())?;
                if is_manifest(name) {
                    let bytes = fs::read(path)?;
                    hash.update(&bytes);
                    dependencies = parse_manifest(name, &bytes).ok();
                } else if (crate::static_scan::relevant(name) || crate::test_signals::is_test(name))
                    && meta.len() <= 4 * 1024 * 1024
                {
                    let bytes = fs::read(path)?;
                    hash.update(&bytes);
                    surface = crate::static_scan::scan(name, &bytes);
                    if crate::test_signals::is_test(name) {
                        signals = crate::test_signals::scan(&bytes);
                    }
                } else {
                    io::copy(&mut file, &mut hash)?;
                }
            }
            files.insert(
                name.into(),
                FileState {
                    surface,
                    signals,
                    digest: format!("{:x}", hash.finalize()),
                    dependencies,
                },
            );
        }
        Ok(files)
    }
}

pub fn fingerprint(files: &Snapshot) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(files).expect("string keys"))
    )
}

pub fn is_manifest(name: &str) -> bool {
    matches!(name.rsplit('/').next(), Some("Cargo.toml" | "package.json"))
}

pub(crate) fn parse_manifest(name: &str, bytes: &[u8]) -> Result<BTreeMap<String, String>> {
    use serde_json::Value;
    let mut deps = BTreeMap::new();
    let cargo = name.ends_with("Cargo.toml");
    let doc: Value = if cargo {
        serde_json::to_value(toml::from_str::<toml::Value>(std::str::from_utf8(bytes)?)?)?
    } else {
        serde_json::from_slice(bytes)?
    };
    let mut tables = vec![(String::new(), doc.as_object().context("manifest object")?)];
    if cargo {
        if let Some(ws) = doc.get("workspace") {
            tables.push(("workspace.".into(), ws.as_object().context("workspace")?));
        }
        if let Some(targets) = doc.get("target") {
            for (key, val) in targets.as_object().context("targets")? {
                tables.push((format!("target.{key}."), val.as_object().context("target")?));
            }
        }
    }
    let sections = if cargo {
        &["dependencies", "dev-dependencies", "build-dependencies"][..]
    } else {
        &[
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ][..]
    };
    for (prefix, table) in tables {
        for &section in sections {
            if let Some(obj) = table.get(section) {
                for (key, val) in obj.as_object().context("dependency table")? {
                    deps.insert(
                        format!("{prefix}{section}.{key}"),
                        format!("{:x}", Sha256::digest(val.to_string())),
                    );
                }
            }
        }
    }
    Ok(deps)
}
