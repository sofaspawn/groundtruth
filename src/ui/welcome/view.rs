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
            .map(|&(a, b)| Line::from(vec![a.fg(MINT), b.white()]).centered())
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
                Line::from("Press a to add a Git repository.").fg(MINT),
            ];
            frame.render_widget(Paragraph::new(text).centered(), area);
            return;
        }
        self.row_height = if area.height >= 9 { 3 } else { 2 };
        let items = self.projects.roots.iter().map(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut lines = vec![
                Line::from(name).white().bold(),
                Line::from(path.display().to_string()).fg(MUTED),
            ];
            if self.row_height == 3 {
                lines.push(Line::default())
            }
            ListItem::new(lines)
        });
        let list = List::new(items)
            .highlight_symbol("  ›  ")
            .highlight_style(Style::new().bg(FOCUS).fg(MINT));
        frame.render_stateful_widget(list, area, &mut self.list);
    }
}
