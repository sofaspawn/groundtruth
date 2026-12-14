use std::{
    fs,
    sync::mpsc::{self, Receiver, TryRecvError},
};

// Preserve how the user spelled the parent, including ~/ and ../.
pub(super) fn split(input: &str) -> (&str, &str) {
    if input == "~" {
        return ("~/", "");
    }
    input.split_at(input.rfind('/').map_or(0, |i| i + 1))
}

fn directories(parent: &str) -> Vec<String> {
    let Ok(path) = super::jobs::directory(parent.into()) else {
        return vec![];
    };
    let Ok(entries) = fs::read_dir(path) else {
        return vec![];
    };
    let mut names: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            if !(kind.is_dir() || kind.is_symlink() && entry.path().is_dir()) {
                return None;
            }
            let name = entry.file_name().into_string().ok()?;
            (!name.chars().any(char::is_control)).then_some(name)
        })
        .collect();
    names.sort_unstable();
    names
}

#[derive(Default)]
pub(super) struct Completion {
    parent: Option<String>,
    reading: Option<Receiver<Vec<String>>>,
    names: Vec<String>,
    prefix: Option<String>,
    pub matches: Vec<String>,
    pub selected: Option<usize>,
}

impl Completion {
    pub fn loading(&self) -> bool {
        self.reading.is_some()
    }

    pub fn refresh(&mut self, input: &str) {
        let (parent, prefix) = split(input);
        if let Some(rx) = &self.reading {
            match rx.try_recv() {
                Ok(names) => self.names = names,
                Err(TryRecvError::Disconnected) => self.names.clear(),
                Err(TryRecvError::Empty) => {
                    if self.parent.as_deref() != Some(parent) {
                        self.matches.clear();
                        self.selected = None
                    }
                    return;
                }
            }
            self.reading = None;
        }
        if self.parent.as_deref() != Some(parent) {
            self.matches.clear();
            self.selected = None;
            self.prefix = None;
            let (tx, rx) = mpsc::channel();
            self.parent = Some(parent.into());
            self.reading = Some(rx);
            let base = parent.to_owned();
            std::thread::spawn(move || {
                let _ = tx.send(directories(&base));
            });
        } else if self.prefix.as_deref() != Some(prefix) {
            self.prefix = Some(prefix.into());
            self.selected = None;
            let folded = prefix.to_lowercase();
            self.matches = self
                .names
                .iter()
                .filter(|s| {
                    (!s.starts_with('.') || prefix.starts_with('.'))
                        && (s.starts_with(prefix) || s.to_lowercase().starts_with(&folded))
                })
                .cloned()
                .collect();
            self.matches
                .sort_by_key(|s| (!s.starts_with(prefix), s.to_lowercase() != folded));
        }
    }
}
