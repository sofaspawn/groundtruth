use super::{Page, Welcome};
use crate::ui::theme::*;
use ratatui::{
    prelude::*,
    widgets::{Block, List, ListItem, Paragraph, Wrap},
};

const LOGO: [(&str, &str); 5] = [
    (
        "▄▀▀▀▀ █▀▀▀▄ ▄▀▀▀▄ █   █ █▄  █ █▀▀▀▄ ",
        "▀▀█▀▀ █▀▀▀▄ █   █ ▀▀█▀▀ █   █",
    ),
    (
        "█     █   █ █   █ █   █ █▀▄ █ █   █ ",
        "  █   █   █ █   █   █   █   █",
    ),
    (
        "█ ▀▀█ █▀▀█▀ █   █ █   █ █ ▀▄█ █   █ ",
        "  █   █▀▀█▀ █   █   █   █▀▀▀█",
    ),
    (
        "█   █ █  ▀▄ █   █ █   █ █  ▀█ █   █ ",
        "  █   █  ▀▄ █   █   █   █   █",
    ),
    (
        "▀▄▄▄▀ █   █ ▀▄▄▄▀ ▀▄▄▄▀ █   █ █▄▄▄▀ ",
        "  █   █   █ ▀▄▄▄▀   █   █   █",
    ),
];

fn masthead(frame: &mut Frame, area: Rect) {
    let mut lines = if area.height >= 7 {
        LOGO.iter()
            .map(|&(a, b)| Line::from(vec![a.fg(TEXT), b.fg(ACCENT)]).centered())
            .collect::<Vec<_>>()
    } else {
        vec![Line::from(vec![brand()]).centered()]
    };
    if area.height >= 7 {
        lines.push(Line::default())
    }
    lines.push(
        Line::from("Independent verification and execution forensics for coding agents.")
            .fg(MUTED)
            .centered(),
    );
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), area);
}

impl Welcome {
    fn project_list(&mut self, frame: &mut Frame, area: Rect) {
        self.rows = area;
        if self.projects.roots.is_empty() {
            let text = vec![
                Line::from("Your first project").white().bold(),
                Line::from("Press a to add a Git repository.").fg(ACCENT),
            ];
            frame.render_widget(Paragraph::new(text).centered(), area);
            return;
        }
        self.row_height = if area.height >= 9 { 3 } else { 2 };
        let items = self.projects.roots.iter().map(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut lines = vec![
                Line::from(name).fg(TEXT).bold(),
                Line::from(path_label(path, area.width.saturating_sub(5))).fg(MUTED),
            ];
            if self.row_height == 3 {
                lines.push(Line::default())
            }
            ListItem::new(lines)
        });
        let list = List::new(items)
            .highlight_symbol("  ›  ")
            .highlight_style(Style::new().fg(ACCENT));
        frame.render_stateful_widget(list, area, &mut self.list);
    }
}

impl Welcome {
    fn directory(&self, frame: &mut Frame, area: Rect) {
        let [label, field, hint] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Min(0),
        ])
        .areas(area);
        frame.render_widget(Line::from("Git working directory").bold(), label);
        let border = Block::bordered()
            .border_type(ratatui::widgets::BorderType::Rounded)
            .border_style(Style::new().fg(ACCENT));
        let inner = border.inner(field);
        let width = Line::from(&self.input[..self.cursor]).width();
        let offset = width.saturating_sub(usize::from(inner.width.saturating_sub(1)));
        let path = if self.input.is_empty() {
            "Current directory".fg(MUTED)
        } else {
            self.input.as_str().white()
        };
        frame.render_widget(
            Paragraph::new(Line::from(path))
                .block(border)
                .scroll((0, offset as u16)),
            field,
        );
        if !inner.is_empty() && self.busy.is_none() {
            frame.set_cursor_position((inner.x + (width - offset) as u16, inner.y));
        }
        let matches = &self.completion.matches;
        let message = if self.cursor != self.input.len() {
            "Move to the end for suggestions"
        } else if self.completion.loading() {
            "Finding directories…"
        } else if matches.is_empty() {
            "No matching directories"
        } else {
            let index = self.completion.selected.unwrap_or(0);
            let start = (index + 1).saturating_sub(hint.height as usize);
            let rows = matches
                .iter()
                .enumerate()
                .skip(start)
                .take(hint.height.into())
                .map(|(i, name)| {
                    let line = Line::from(format!("  {name}/"));
                    if Some(i) == self.completion.selected {
                        line.fg(ACCENT).bg(FOCUS).bold()
                    } else if i == index {
                        line.fg(ACCENT)
                    } else {
                        line.fg(MUTED)
                    }
                });
            frame.render_widget(List::new(rows), hint);
            return;
        };
        frame.render_widget(Line::from(message).fg(MUTED), hint);
    }
}

impl Welcome {
    fn setup(&self, frame: &mut Frame, area: Rect) {
        let [root, options] = Layout::vertical([
            Constraint::Length(if area.height >= 7 { 2 } else { 1 }),
            Constraint::Min(1),
        ])
        .areas(area);
        frame.render_widget(
            Line::from(path_label(&self.root, root.width)).fg(MUTED),
            root,
        );
        let default = if self.initialized {
            "Keep existing settings"
        } else {
            "Manual · no hooks"
        };
        let mut state = ratatui::widgets::ListState::default().with_selected(Some(self.choice));
        let list = List::new([default, "Codex", "Claude Code", "Codex + Claude Code"])
            .highlight_symbol("  ›  ")
            .highlight_style(Style::new().fg(ACCENT).bg(FOCUS).bold());
        frame.render_stateful_widget(list, options, &mut state);
    }

    fn confirm(&self, frame: &mut Frame, area: Rect) {
        let text = if self.page == Page::Remove {
            format!(
                "Remove {} from the saved list?\n\nFiles, sessions and hooks will stay in place.",
                path_label(self.selected().unwrap(), area.width.saturating_sub(2))
            )
        } else {
            let files = match super::CHOICES[self.choice] {
                super::Setup::Codex => ".codex/hooks.json",
                super::Setup::Claude => ".claude/settings.local.json",
                _ => ".codex/hooks.json and .claude/settings.local.json",
            };
            let purpose = if area.height >= 8 {
                "\n\nRecord agent events and repository snapshots locally."
            } else {
                ""
            };
            format!(
                "Install local monitoring hooks?\n{}\n\nUpdate {files}{purpose}",
                path_label(&self.root, area.width)
            )
        };
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), area);
    }
}

impl Welcome {
    fn hints(&self, small: bool) -> Line<'static> {
        match self.page {
            Page::Projects if small => keys(&[
                ("↵", "Open"),
                ("a", "Add"),
                ("s", "Setup"),
                ("d", "Remove"),
                ("q", "Quit"),
            ]),
            Page::Projects => keys(&[
                ("j/k", "Move"),
                ("Enter", "Open"),
                ("a", "Add"),
                ("s", "Setup"),
                ("d", "Remove"),
                ("q", "Quit"),
            ]),
            Page::Directory if small => keys(&[
                ("↑↓", "Pick"),
                ("Tab", "Fill"),
                ("↵", "Next"),
                ("Esc", "Back"),
            ]),
            Page::Directory => keys(&[
                ("↑↓", "Pick"),
                ("Tab", "Complete"),
                ("Enter", "Next"),
                ("Ctrl+U", "Clear"),
                ("Esc", "Back"),
            ]),
            Page::Setup => keys(&[("j/k", "Move"), ("Enter", "Select"), ("Esc", "Back")]),
            Page::Permission => keys(&[("y", "Install"), ("n", "Cancel")]),
            Page::Remove => keys(&[("y", "Remove"), ("n", "Cancel")]),
        }
    }

    fn title(&self) -> String {
        match self.page {
            Page::Projects => format!(" PROJECTS  ·  {} ", self.projects.roots.len()),
            Page::Directory => " ADD PROJECT ".into(),
            Page::Setup if self.initialized => " AGENT SETUP ".into(),
            Page::Setup => " INITIALIZE PROJECT  /  AGENT SETUP ".into(),
            Page::Permission => " PERMISSION ".into(),
            Page::Remove => " REMOVE PROJECT ".into(),
        }
    }
}

impl Welcome {
    pub(super) fn draw(&mut self, frame: &mut Frame) {
        let screen = frame.area();
        let w = screen.width.saturating_sub(4).min(78);
        let h = screen.height.saturating_sub(2).min(30);
        let area = Rect::new((screen.width - w) / 2, (screen.height - h) / 2, w, h);
        let banner = if self.page != Page::Projects && h < 18 {
            1
        } else if w >= 67 && h >= 20 {
            8
        } else if w < 67 {
            3
        } else {
            2
        };
        let [top, body, notice, footer] = Layout::vertical([
            Constraint::Length(banner),
            Constraint::Min(1),
            Constraint::Length(if self.error.is_some() { 2 } else { 1 }),
            Constraint::Length(1),
        ])
        .areas(area);
        masthead(frame, top);
        let block = Block::new()
            .borders(ratatui::widgets::Borders::TOP)
            .padding(ratatui::widgets::Padding::new(
                0,
                0,
                u16::from(body.height >= 7),
                0,
            ))
            .border_style(Style::new().fg(EDGE))
            .title(self.title().fg(ACCENT).bold());
        let inner = block.inner(body).inner(Margin {
            horizontal: 1,
            vertical: 0,
        });
        frame.render_widget(block, body);
        match self.page {
            Page::Projects => self.project_list(frame, inner),
            Page::Directory => self.directory(frame, inner),
            Page::Setup => self.setup(frame, inner),
            Page::Permission | Page::Remove => self.confirm(frame, inner),
        }
        if self.busy.is_none() && self.error.is_none() {
            rule(frame, notice)
        }
        if let Some(msg) = self.busy {
            frame.render_widget(Line::from(msg).fg(ACCENT).centered(), notice);
        } else if let Some(msg) = &self.error {
            frame.render_widget(
                Paragraph::new(msg.as_str()).red().wrap(Wrap { trim: true }),
                notice,
            );
        }
        frame.render_widget(self.hints(w < 65), footer);
    }
}
