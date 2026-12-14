use crate::model::{Finding, Report, Verdict};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

#[derive(Default)]
pub struct App {
    pub report: Option<Report>,
    pub error: Option<String>,
    pub list: ListState,
    pub expanded: bool,
    pub scroll: u16,
    pub timeline: bool,
    pub filter: Option<Verdict>,
    pub category: Option<&'static str>,
}

impl App {
    pub fn visible(&self, finding: &Finding) -> bool {
        self.filter.is_none_or(|v| v == finding.verdict)
            && self.category.is_none_or(|c| c == finding.category)
    }

    pub fn update(&mut self, result: Result<Report, String>) {
        match result {
            Ok(r) => {
                if self
                    .report
                    .as_ref()
                    .is_none_or(|old| old.session != r.session)
                {
                    *self = Self::default()
                }
                let mut index = self.list.selected().unwrap_or(0);
                if !self.timeline
                    && let Some(old) = &self.report
                    && let Some(previous) =
                        old.findings.iter().filter(|f| self.visible(f)).nth(index)
                {
                    if let Some(position) =
                        r.findings.iter().filter(|f| self.visible(f)).position(|f| {
                            f.category == previous.category && f.title == previous.title
                        })
                    {
                        index = position;
                    } else {
                        self.scroll = 0;
                    }
                }
                self.report = Some(r);
                self.error = None;
                self.select(index);
            }
            Err(e) => {
                self.error = Some(e);
                self.report = None;
            }
        }
    }

    fn select(&mut self, index: usize) {
        let count = self.report.as_ref().map_or(0, |r| {
            if self.timeline {
                r.timeline.len()
            } else {
                r.findings.iter().filter(|f| self.visible(f)).count()
            }
        });
        self.list.select((count > 0).then(|| index.min(count - 1)));
    }

    pub fn key(&mut self, key: KeyEvent) -> bool {
        use KeyCode::*;
        let i = self.list.selected().unwrap_or_default();
        match key.code {
            Char('q') => return true,
            Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return true,
            Tab => {
                self.timeline = !self.timeline;
                self.expanded = false;
                self.select(0)
            }
            Char('c') => {
                self.category = match self.category {
                    None => Some("Tests"),
                    Some("Tests") => Some("Files"),
                    Some("Files") => Some("Dependencies"),
                    Some("Dependencies") => Some("Risks"),
                    _ => None,
                };
                self.timeline = false;
                self.select(0);
            }
            Char('v') => {
                self.filter = match self.filter {
                    None => Some(Verdict::Contradicted),
                    Some(Verdict::Contradicted) => Some(Verdict::Unknown),
                    Some(Verdict::Unknown) => Some(Verdict::Verified),
                    _ => None,
                };
                self.timeline = false;
                self.select(0);
            }
            Enter if !self.timeline => self.expanded = !self.expanded,
            Esc => self.expanded = false,
            Down | Char('j') => self.select(i + 1),
            Up | Char('k') => self.select(i.saturating_sub(1)),
            PageDown => {
                self.scroll = self.scroll.saturating_add(3);
                return false;
            }
            PageUp => {
                self.scroll = self.scroll.saturating_sub(3);
                return false;
            }
            _ => return false,
        }
        self.scroll = 0;
        false
    }
}
