mod completion;
mod jobs;
mod view;
use crate::{
    projects::{Projects, Setup},
    repo::Repo,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use jobs::{Job, Update};
use ratatui::{prelude::Rect, widgets::ListState};
use std::path::PathBuf;

const CHOICES: [Setup; 4] = [Setup::Manual, Setup::Codex, Setup::Claude, Setup::Both];

#[derive(Default, PartialEq)]
enum Page {
    #[default]
    Projects,
    Directory,
    Setup,
    Permission,
    Remove,
}

#[derive(Default)]
pub struct Welcome {
    projects: Projects,
    list: ListState,
    rows: Rect,
    row_height: u16,
    page: Page,
    input: String,
    completion: completion::Completion,
    pending_tab: bool,
    cursor: usize,
    root: PathBuf,
    initialized: bool,
    choice: usize,
    error: Option<String>,
    busy: Option<&'static str>,
}

impl Welcome {
    fn selected(&self) -> Option<&PathBuf> {
        self.projects.roots.get(self.list.selected()?)
    }
    fn select(&mut self, index: usize) {
        let len = self.projects.roots.len();
        self.list.select((len > 0).then(|| index.min(len - 1)));
    }

    fn update(&mut self, result: anyhow::Result<Update>) -> Option<(Repo, bool)> {
        self.busy = None;
        self.error = None;
        match result {
            Err(e) => self.error = Some(format!("{e:#}")),
            Ok(Update::List(projects, current)) => {
                let index = self
                    .selected()
                    .or(current.as_ref())
                    .and_then(|root| projects.roots.iter().position(|p| p == root))
                    .or(self.list.selected())
                    .unwrap_or(0);
                self.projects = projects;
                self.select(index);
                self.page = Page::Projects;
            }
            Ok(Update::Configure(root, existing)) => {
                self.root = root;
                self.initialized = existing;
                self.choice = 0;
                self.page = Page::Setup;
            }
            Ok(Update::Dashboard(repo, projects, installed)) => {
                if let Some(list) = projects {
                    self.projects = list
                }
                if let Some(index) = self.projects.roots.iter().position(|p| p == &repo.root) {
                    self.select(index)
                }
                self.page = Page::Projects;
                return Some((repo, installed));
            }
        }
        None
    }
}

impl Welcome {
    fn insert(&mut self, text: &str) {
        let value: String = text.chars().filter(|c| !c.is_control()).collect();
        self.pending_tab = false;
        if self.cursor != self.input.len() {
            self.completion.selected = None;
        }
        self.input.insert_str(self.cursor, &value);
        self.cursor += value.len();
    }

    fn complete(&mut self) {
        let index = self.completion.selected.unwrap_or(0);
        if let Some(name) = self.completion.matches.get(index) {
            self.input = format!("{}{name}/", completion::split(&self.input).0);
            self.cursor = self.input.len();
            self.completion.selected = None;
        }
    }

    fn key(&mut self, key: KeyEvent) -> Option<Job> {
        use KeyCode::*;
        self.pending_tab = false;
        if self.cursor != self.input.len() {
            self.completion.selected = None;
        }
        self.error = None;
        let index = self.list.selected().unwrap_or_default();
        match self.page {
            Page::Projects => match key.code {
                Down | Char('j') => self.select(index + 1),
                Up | Char('k') => self.select(index.saturating_sub(1)),
                Home | Char('g') => self.select(0),
                End | Char('G') => self.select(usize::MAX),
                Char('r') => return Some(Job::Load),
                Enter => return Some(Job::Open(self.selected()?.clone())),
                Char('a' | '+') => {
                    self.input.clear();
                    self.cursor = 0;
                    self.completion = Default::default();
                    self.page = Page::Directory;
                }
                Char('s') => return Some(Job::Check(self.selected()?.to_str()?.into())),
                Char('d') | Delete if self.selected().is_some() => self.page = Page::Remove,
                _ => {}
            },
            Page::Directory => match key.code {
                Tab if self.cursor == self.input.len() => {
                    if self.completion.loading() {
                        self.pending_tab = true
                    } else {
                        self.complete()
                    }
                }
                Up | Down
                    if self.cursor == self.input.len() && !self.completion.matches.is_empty() =>
                {
                    let len = self.completion.matches.len();
                    self.completion.selected = Some(match (self.completion.selected, key.code) {
                        (None, Down) => 0,
                        (None, _) => len - 1,
                        (Some(i), Down) => (i + 1) % len,
                        (Some(i), _) => (i + len - 1) % len,
                    });
                }
                Enter => {
                    if self.completion.selected.is_some() && self.cursor == self.input.len() {
                        self.complete()
                    }
                    return Some(Job::Check(self.input.clone()));
                }
                Esc => self.page = Page::Projects,
                Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.input.clear();
                    self.cursor = 0;
                }
                Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    self.insert(&c.to_string())
                }
                Home => self.cursor = 0,
                End => self.cursor = self.input.len(),
                Left | Backspace if self.cursor > 0 => {
                    self.cursor = self.input[..self.cursor]
                        .char_indices()
                        .next_back()
                        .unwrap()
                        .0;
                    if key.code == Backspace {
                        self.input.remove(self.cursor);
                    }
                }
                Right if self.cursor < self.input.len() => {
                    self.cursor += self.input[self.cursor..].chars().next().unwrap().len_utf8()
                }
                Delete if self.cursor < self.input.len() => {
                    self.input.remove(self.cursor);
                }
                _ => {}
            },
            Page::Setup => match key.code {
                Esc => self.page = Page::Projects,
                Up | Char('k') => self.choice = self.choice.saturating_sub(1),
                Down | Char('j') => self.choice = (self.choice + 1).min(CHOICES.len() - 1),
                Enter if self.choice == 0 => {
                    return Some(Job::Save(self.root.clone(), Setup::Manual));
                }
                Enter => self.page = Page::Permission,
                _ => {}
            },
            Page::Permission => match key.code {
                Char('y' | 'Y') => return Some(Job::Save(self.root.clone(), CHOICES[self.choice])),
                Esc | Char('n' | 'N') => self.page = Page::Setup,
                _ => {}
            },
            Page::Remove => match key.code {
                Char('y' | 'Y') => return Some(Job::Forget(self.selected()?.clone())),
                Esc | Char('n' | 'N') => self.page = Page::Projects,
                _ => {}
            },
        }
        None
    }
}

impl Welcome {
    fn launch(&mut self, job: Job) -> std::sync::mpsc::Receiver<anyhow::Result<Update>> {
        self.busy = Some(match &job {
            Job::Load => "Loading projects…",
            Job::Open(_) => "Opening dashboard…",
            Job::Check(_) => "Checking repository…",
            Job::Save(..) => "Saving project…",
            Job::Forget(_) => "Updating list…",
        });
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(job.run());
        });
        receiver
    }

    fn click(&mut self, column: u16, row: u16) -> Option<Job> {
        if self.page != Page::Projects
            || self.row_height == 0
            || !self
                .rows
                .contains(ratatui::layout::Position::new(column, row))
        {
            return None;
        }
        let index = self.list.offset() + usize::from((row - self.rows.y) / self.row_height);
        let root = self.projects.roots.get(index)?.clone();
        self.select(index);
        Some(Job::Open(root))
    }
}

impl Welcome {
    pub fn choose(
        &mut self,
        terminal: &mut ratatui::DefaultTerminal,
    ) -> anyhow::Result<Option<(Repo, bool)>> {
        use crossterm::event::{self, Event, KeyEventKind, MouseButton, MouseEventKind};
        use std::sync::mpsc::TryRecvError;
        let mut pending = self.launch(Job::Load);
        loop {
            if self.busy.is_some() {
                let result = match pending.try_recv() {
                    Ok(data) => Some(data),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => {
                        Some(Err(anyhow::anyhow!("Project operation interrupted")))
                    }
                };
                if let Some(data) = result
                    && let Some(project) = self.update(data)
                {
                    return Ok(Some(project));
                }
            }
            if self.page == Page::Directory && self.cursor == self.input.len() {
                self.completion.refresh(&self.input);
                if self.pending_tab && !self.completion.loading() {
                    self.pending_tab = false;
                    if self.cursor != self.input.len() {
                        self.completion.selected = None;
                    }
                    self.complete();
                    continue;
                }
            }
            let mut small = false;
            terminal.draw(|frame| {
                small = super::theme::compact_warning(frame);
                if !small {
                    self.draw(frame)
                }
            })?;
            if (self.busy.is_some()
                || self.page == Page::Directory
                    && self.cursor == self.input.len()
                    && self.completion.loading())
                && !event::poll(std::time::Duration::from_millis(30))?
            {
                continue;
            }
            let job = match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if self.busy.is_some() {
                        continue;
                    }
                    if ((small || self.page != Page::Directory) && k.code == KeyCode::Char('q'))
                        || (k.modifiers.contains(KeyModifiers::CONTROL)
                            && k.code == KeyCode::Char('c'))
                    {
                        return Ok(None);
                    }
                    if small {
                        continue;
                    }
                    self.key(k)
                }
                Event::Paste(s)
                    if !small && self.page == Page::Directory && self.busy.is_none() =>
                {
                    self.insert(&s);
                    None
                }
                Event::Mouse(m)
                    if self.busy.is_none() && m.kind == MouseEventKind::Down(MouseButton::Left) =>
                {
                    self.click(m.column, m.row)
                }
                _ => None,
            };
            if let Some(job) = job {
                pending = self.launch(job)
            }
        }
    }
}

#[cfg(test)]
mod tests;
