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
