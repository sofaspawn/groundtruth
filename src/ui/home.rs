use super::theme::*;
use ratatui::{
    prelude::*,
    widgets::{Paragraph, Wrap},
};

pub fn draw(frame: &mut Frame, project: &str, installed: bool, monitor: &str) -> Rect {
    let [banner, body, divider, footer] = Layout::vertical([
        Constraint::Length(6),
        Constraint::Min(1),
        Constraint::Length(u16::from(frame.area().height >= 18)),
        Constraint::Length(1),
    ])
    .margin(1)
    .areas(column(frame.area(), 96));
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![brand(), "  /  ".fg(MUTED), project.fg(TEXT).bold()]),
            Line::default(),
            Line::from(monitor).fg(MUTED),
            if installed {
                Line::from("  Hooks saved · Review /hooks and start a new agent session.").yellow()
            } else {
                Line::default()
            },
            Line::from(vec![
                "  ✓ Verified   ".green(),
                "× Contradicted   ".red(),
                "? Unknown   ".yellow(),
                "! Review".light_magenta(),
            ]),
        ]),
        banner,
    );
    rule(frame, divider);
    frame.render_widget(
        if footer.width < 68 {
            keys(&[
                ("Esc", "Projects"),
                ("↵", "Open"),
                ("l", "Live"),
                ("q", "Quit"),
            ])
        } else {
            keys(&[
                ("Esc", "Projects"),
                ("j/k", "Move"),
                ("Enter", "Ledger"),
                ("r", "Refresh"),
                ("l", "Live"),
                ("q", "Quit"),
            ])
        },
        footer,
    );
    body
}

pub fn message(frame: &mut Frame, area: Rect, text: &str) {
    frame.render_widget(
        Paragraph::new(text).wrap(Wrap { trim: false }).fg(MUTED),
        area,
    );
}

use crate::history::History;
use ratatui::widgets::{Block, List, ListItem, ListState};

#[derive(Default)]
pub struct Browser {
    pub history: Option<History>,
    pub installed: bool,
    pub monitor: String,
    pub selection: ListState,
    pub rows: Rect,
    pub ledger: Option<super::ledger::Ledger>,
}

impl Browser {
    pub fn move_by(&mut self, delta: isize) {
        let count = self.history.as_ref().map_or(0, |h| h.receipts.len());
        let index = self
            .selection
            .selected()
            .unwrap_or_default()
            .saturating_add_signed(delta);
        self.selection
            .select((count > 0).then(|| index.min(count - 1)));
    }

    pub fn draw(&mut self, frame: &mut Frame, project: &str) {
        if let Some(scroll) = &mut self.ledger
            && let Some(r) = self
                .history
                .as_ref()
                .and_then(|h| h.receipts.get(self.selection.selected()?))
        {
            return super::receipt::draw(frame, r, scroll);
        }
        let area = draw(frame, project, self.installed, &self.monitor);
        let Some(history) = &self.history else {
            return message(frame, area, "Reading local Codex and Claude Code history…");
        };
        if history.receipts.is_empty() {
            return message(
                frame,
                area,
                "No local prompts found for this repository.\n\nStart Codex or Claude Code here, then refresh. Press l to see live file changes and test results.",
            );
        }
        let count = history.receipts.len();
        let noun = if count == 1 { "prompt" } else { "prompts" };
        let title = format!(" Claim ledgers   ·   {count} {noun}   ·   newest first ");
        let block = Block::new()
            .borders(ratatui::widgets::Borders::TOP)
            .padding(ratatui::widgets::Padding::new(
                0,
                0,
                u16::from(area.height >= 9),
                0,
            ))
            .title(title.fg(TEXT).bold())
            .border_style(Style::new().fg(EDGE));
        self.rows = block.inner(area);
        let items = history.receipts.iter().map(|r| {
            let when = r.at.chars().take(16).collect::<String>().replace('T', " ");
            let zone = if r.at.ends_with('Z') { " UTC" } else { "" };
            let n = &r.totals;
            let mut metrics = vec![r.provider.fg(ACCENT), format!("  {when}{zone}  ").fg(MUTED)];
            if n.verified + n.contradicted + n.unknown == 0 {
                metrics.push("No recognized claims".fg(MUTED))
            } else {
                metrics.extend([
                    format!("✓ {} ", n.verified).green(),
                    format!("× {} ", n.contradicted).red(),
                    format!("? {} ", n.unknown).yellow(),
                ]);
            }
            if n.review > 0 {
                metrics.push(format!("  ! {} review", n.review).light_magenta())
            }
            if r.incomplete {
                metrics.push("  Partial".yellow())
            }
            ListItem::new(vec![
                Line::from(super::receipt::preview(
                    &r.prompt,
                    area.width.saturating_sub(7).into(),
                ))
                .bold()
                .fg(TEXT),
                Line::from(metrics),
                Line::default(),
            ])
        });
        frame.render_stateful_widget(
            List::new(items)
                .block(block)
                .highlight_symbol(" › ")
                .highlight_style(Style::new().bold()),
            area,
            &mut self.selection,
        );
    }
}

impl Browser {
    pub fn mouse(&mut self, event: crossterm::event::MouseEvent) {
        use crossterm::event::{MouseButton, MouseEventKind::*};
        match event.kind {
            ScrollDown | ScrollUp => {
                let step = if event.kind == ScrollDown { 1 } else { -1 };
                if let Some(view) = &mut self.ledger {
                    if view.rows.contains(Position::new(event.column, event.row)) {
                        view.move_by(step as isize)
                    } else {
                        view.scroll = view.scroll.saturating_add_signed(step * 3)
                    }
                } else {
                    self.move_by(step as isize)
                }
            }
            Down(MouseButton::Left) if self.ledger.is_some() => {
                let view = self.ledger.as_mut().unwrap();
                let point = Position::new(event.column, event.row);
                if let Some(tab) = view.tabs.iter().position(|area| area.contains(point)) {
                    view.switch(tab);
                } else if view.rows.contains(point) {
                    let index = view.list.offset() + usize::from(event.row - view.rows.y);
                    if index < view.count {
                        view.select(index)
                    }
                }
            }
            Down(MouseButton::Left)
                if self.ledger.is_none()
                    && self.rows.contains(Position::new(event.column, event.row)) =>
            {
                let index = self.selection.offset() + usize::from(event.row - self.rows.y) / 3;
                if self
                    .history
                    .as_ref()
                    .is_some_and(|h| index < h.receipts.len())
                {
                    self.selection.select(Some(index));
                    self.ledger = Some(Default::default());
                }
            }
            Down(MouseButton::Right) => self.ledger = None,
            _ => {}
        }
    }
}

#[test]
fn click_opens_the_second_prompt_and_returns_to_it() {
    use crate::history::Receipt;
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    use ratatui::{Terminal, backend::TestBackend};
    let mut browser = Browser {
        history: Some(History {
            receipts: ["first", "second"]
                .map(|prompt| Receipt {
                    prompt: prompt.into(),
                    reply: format!("Delivered {prompt}"),
                    ..Default::default()
                })
                .into(),
            unreadable: 0,
        }),
        ..Default::default()
    };
    browser.move_by(0);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| browser.draw(frame, "example"))
        .unwrap();
    let mut event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: browser.rows.x,
        row: browser.rows.y + 3,
        modifiers: KeyModifiers::NONE,
    };
    browser.mouse(event);
    terminal
        .draw(|frame| browser.draw(frame, "example"))
        .unwrap();
    let content: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(content.contains("second"));
    assert!(!content.contains("Delivered second"));
    let tests = browser.ledger.as_ref().unwrap().tabs[2];
    event.column = tests.x;
    event.row = tests.y;
    browser.mouse(event);
    assert_eq!(browser.ledger.as_ref().unwrap().tab, 2);
    event.kind = MouseEventKind::Down(MouseButton::Right);
    browser.mouse(event);
    assert!(browser.ledger.is_none());
    assert_eq!(browser.selection.selected(), Some(1));
}
