//! The user-level project list is independent of each worktree's sessions.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
pub struct Projects {
    pub roots: Vec<PathBuf>,
    #[serde(default)]
    imported: bool,
}

fn directory() -> Result<PathBuf> {
    let state = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .context("Set HOME or XDG_STATE_HOME to store projects")?;
    Ok(state.join("groundtruth"))
}

impl Projects {
    // Re-read under the same lock as the write so two windows can add projects.
    fn edit(dir: &Path, change: impl FnOnce(&mut Self)) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let lock = File::create(dir.join("projects.lock"))?;
        lock.lock()?;
        let path = dir.join("projects.json");
        let mut list: Self = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("Invalid project list at {}", path.display()))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };
        let before = serde_json::to_vec(&list)?;
        change(&mut list);
        if before != serde_json::to_vec(&list)? {
            let tmp = dir.join("projects.tmp");
            let mut options = File::options();
            options.create(true).truncate(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options.open(&tmp)?;
            serde_json::to_writer_pretty(&file, &list)?;
            file.sync_all()?;
            fs::rename(tmp, path)?;
        }
        Ok(list)
    }

    fn insert(&mut self, root: &Path) {
        if !self.roots.iter().any(|p| p == root) {
            self.roots.push(root.into())
        }
    }

    pub fn register(root: &Path) -> Result<Self> {
        Self::edit(&directory()?, |list| list.insert(root))
    }
}

impl Projects {
    pub fn load() -> Result<Self> {
        let dir = directory()?;
        let list = Self::edit(&dir, |_| {})?;
        if list.imported {
            return Ok(list);
        }
        let cwd = env::current_dir()?;
        let current = crate::repo::Repo::open(&cwd).ok();
        let mut found = vec![];
        if let Some(repo) = &current
            && repo.latest().is_ok()
        {
            found.push(repo.root.clone())
        }
        let nearby = current
            .as_ref()
            .and_then(|repo| repo.root.parent())
            .unwrap_or(&cwd);
        let projects = env::var_os("HOME").map(|h| PathBuf::from(h).join("Projects"));
        // Only inspect immediate children with a Groundtruth directory.
        for parent in std::iter::once(nearby).chain(projects.as_deref()) {
            let Ok(entries) = fs::read_dir(parent) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir())
                    && path.join(".git/groundtruth").is_dir()
                    && let Ok(repo) = crate::repo::Repo::open(&path)
                    && repo.latest().is_ok()
                {
                    found.push(repo.root);
                }
            }
        }
        found.sort();
        Self::edit(&dir, |list| {
            if !list.imported {
                for root in found {
                    list.insert(&root)
                }
                list.imported = true;
            }
        })
    }

    pub fn remove(root: &Path) -> Result<Self> {
        Self::edit(&directory()?, |list| list.roots.retain(|p| p != root))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Setup {
    Manual,
    Codex,
    Claude,
    Both,
}

impl Setup {
    pub fn apply(self, repo: &crate::repo::Repo) -> Result<()> {
        use crate::hooks::{self, Agent};
        if matches!(self, Self::Codex | Self::Both) {
            hooks::install(repo, Agent::Codex).context("Installing Codex hooks")?;
        }
        if matches!(self, Self::Claude | Self::Both) {
            hooks::install(repo, Agent::Claude).context("Installing Claude Code hooks")?;
        }
        Ok(())
    }
}

#[test]
fn registry_keeps_concurrent_updates_and_preserves_malformed_data() {
    let dir = tempfile::tempdir().unwrap();
    std::thread::scope(|scope| {
        for i in 0..6 {
            let root = dir.path();
            scope.spawn(move || {
                Projects::edit(root, |p| p.insert(&root.join(i.to_string()))).unwrap()
            });
        }
    });
    let saved = Projects::edit(dir.path(), |_| {}).unwrap();
    assert_eq!(saved.roots.len(), 6);
    let path = dir.path().join("projects.json");
    fs::write(&path, b"{").unwrap();
    assert!(Projects::edit(dir.path(), |p| p.insert(dir.path())).is_err());
    assert_eq!(fs::read(path).unwrap(), b"{");
}
