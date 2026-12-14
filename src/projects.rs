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
