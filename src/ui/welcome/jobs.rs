use crate::{
    projects::{Projects, Setup},
    repo::Repo,
};
use anyhow::{Context, Result, ensure};
use std::{env, path::PathBuf};

pub enum Job {
    Load,
    Check(String),
    Open(PathBuf),
    Save(PathBuf, Setup),
    Forget(PathBuf),
}

pub enum Update {
    List(Projects, Option<PathBuf>),
    Configure(PathBuf, bool),
    Dashboard(Repo, Option<Projects>, bool),
}

pub(super) fn directory(input: String) -> Result<PathBuf> {
    let path = match input.as_str() {
        "" => env::current_dir()?,
        "~" => env::var_os("HOME").context("HOME is unset")?.into(),
        s if s.starts_with("~/") => {
            PathBuf::from(env::var_os("HOME").context("HOME is unset")?).join(&s[2..])
        }
        _ => input.into(),
    };
    ensure!(
        path.is_dir(),
        "Directory not found. Check the path and try again."
    );
    Ok(path)
}

impl Job {
    pub fn run(self) -> Result<Update> {
        match self {
            Self::Load => {
                let projects = Projects::load()?;
                let current = Repo::open(&env::current_dir()?).ok().map(|r| r.root);
                Ok(Update::List(projects, current))
            }
            Self::Forget(path) => Ok(Update::List(Projects::remove(&path)?, None)),
            Self::Check(input) => {
                let repo = Repo::open(&directory(input)?)
                    .context("Choose a directory inside a Git worktree")?;
                Ok(Update::Configure(repo.root.clone(), repo.latest().is_ok()))
            }
            Self::Open(path) => {
                let repo = Repo::open(&path).context(
                    "Project unavailable. Check its location or remove it from this list.",
                )?;
                ensure!(
                    repo.root == path,
                    "The Git root changed. Add this location again."
                );
                if repo.latest().is_err() {
                    return Ok(Update::Configure(path, false));
                }
                Ok(Update::Dashboard(repo, None, false))
            }
            Self::Save(path, setup) => {
                let repo = Repo::open(&path)?;
                ensure!(
                    repo.root == path,
                    "Project moved during setup. Check its path again."
                );
                setup.apply(&repo)?;
                if repo.latest().is_err() {
                    repo.start(None)?
                }
                let projects = Projects::register(&path)?;
                Ok(Update::Dashboard(
                    repo,
                    Some(projects),
                    setup != Setup::Manual,
                ))
            }
        }
    }
}
