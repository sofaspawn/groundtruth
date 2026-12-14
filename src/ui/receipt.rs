use super::ledger::{Ledger, TABS};
use super::theme::*;
use crate::{
    history::Receipt,
    model::{Finding, Verdict},
};
use ratatui::{
    prelude::*,
    widgets::{Block, List, ListItem, Paragraph, Wrap},
};

pub fn draw(frame: &mut Frame, r: &Receipt, state: &mut Ledger) {
    let short = frame.area().height < 21;
    let [header, stats, tabs, body, keys] = Layout::vertical([
        Constraint::Length(if short { 1 } else { 3 }),
        Constraint::Length(if short { 1 } else { 3 }),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .margin(1)
    .areas(frame.area());
    let scope = r.range.as_deref().unwrap_or(if r.incomplete {
        "Partial record"
    } else if r.captured {
        "Prompt snapshots"
    } else {
        "Commands only · no baseline"
    });
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                brand(),
                format!(
                    "   {}   /   {}   /   {scope}",
                    r.provider,
                    r.at.get(..16).unwrap_or(&r.at).replace('T', " ")
                )
                .gray(),
            ]),
            Line::from(preview(&r.prompt, header.width.into()))
                .bold()
                .white(),
        ]),
        header,
    );
    let n = &r.totals;
    let files = if r.range.is_some() || r.captured {
        format!("{} files changed", n.files)
    } else {
        "file delta unknown".into()
    };
    let last = r
        .runs
        .last()
        .and_then(|run| {
            run.passed
                .map(|n| format!("  ·  Last  {n} passed  {} failed", run.failed))
        })
        .unwrap_or_default();
    if stats.width < 64 {
        frame.render_widget(
            Line::from(vec![
                format!("✓ {}  ", n.verified).green(),
                format!("× {}  ", n.contradicted).red(),
                format!("? {}  ", n.unknown).yellow(),
                format!("! {} review", n.review).light_magenta(),
            ]),
            stats,
        );
    } else {
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(vec![
                    format!(" ✓ {} verified    ", n.verified).green().bold(),
                    format!("× {} contradicted    ", n.contradicted)
                        .red()
                        .bold(),
                    format!("? {} unknown    ", n.unknown).yellow().bold(),
                    format!("! {} review    ", n.review).light_magenta().bold(),
                ]),
                Line::from(vec![
                    format!(
                        " {files}  ·  {} commands  ·  {} nonzero",
                        r.commands, r.failures
                    )
                    .gray(),
                    last.cyan(),
                ]),
            ]),
            stats,
        );
    }
    state.tabs = Layout::horizontal([Constraint::Ratio(1, 4); 4]).areas(tabs);
    for (i, name) in TABS.iter().enumerate() {
        let count = r.findings.iter().filter(|f| Ledger::matches(i, f)).count();
        let tab = if tabs.width < 64 {
            Line::from(format!("{} {name}", i + 1))
        } else {
            Line::from(format!(" {}  {name}  {count} ", i + 1))
        }
        .centered();
        frame.render_widget(
            if state.tab == i {
                tab.fg(INK).bg(MINT).bold()
            } else {
                tab.cyan()
            },
            state.tabs[i],
        );
    }
    let layout = if body.width >= 102 {
        Layout::horizontal([Constraint::Percentage(51), Constraint::Percentage(49)])
    } else {
        Layout::vertical([Constraint::Percentage(48), Constraint::Percentage(52)])
    };
    let [left, right] = layout.areas(body);
    state.page = right.height.saturating_sub(3).max(1);
    let mut rows: Vec<_> = r
        .findings
        .iter()
        .filter(|f| Ledger::matches(state.tab, f))
        .collect();
    if state.tab == 0 {
        rows.sort_by_key(|f| match f.verdict {
            Verdict::Contradicted => 0,
            Verdict::Unknown => 1,
            Verdict::Verified => 2,
        })
    }
    state.count = rows.len();
    if state.list.selected().is_none_or(|i| i >= state.count) {
        state.select(0)
    }
    let block = Block::bordered()
        .title(format!(" {} ", TABS[state.tab]))
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::new().fg(EDGE));
    state.rows = block.inner(left);
    let items = rows.iter().map(|f| {
        let (label, color) = badge(f);
        ListItem::new(Line::from(vec![
            format!("{label:<15}").fg(color).bold(),
            preview(&f.title, state.rows.width.saturating_sub(18).into()).white(),
        ]))
    });
    frame.render_stateful_widget(
        List::new(items)
            .block(block)
            .highlight_symbol(" › ")
            .highlight_style(Style::new().bg(Color::Rgb(31, 55, 71)).bold()),
        left,
        &mut state.list,
    );
    if let Some(f) = state.list.selected().and_then(|i| rows.get(i)) {
        detail(frame, right, f, &mut state.scroll);
    } else {
        let msg = [
            "No supported claims in this reply.",
            "No review flags in available evidence.",
            "No recorded test results.",
            "No recorded file differences.",
        ][state.tab];
        frame.render_widget(
            Paragraph::new(msg).wrap(Wrap { trim: true }).gray(),
            state.rows,
        );
        frame.render_widget(
            Paragraph::new("Missing evidence cannot establish success.")
                .wrap(Wrap { trim: true })
                .yellow(),
            right,
        );
    }
    frame.render_widget(
        if keys.width < 68 {
            super::theme::keys(&[
                ("Esc", "Back"),
                ("1–4", "View"),
                ("↑↓", "Move"),
                ("q", "Quit"),
            ])
        } else {
            super::theme::keys(&[
                ("Esc", "Back"),
                ("1–4/Tab", "View"),
                ("j/k", "Move"),
                ("PgUp/Dn", "Evidence"),
                ("q", "Quit"),
            ])
        },
        keys,
    );
}

pub(super) fn badge(f: &Finding) -> (&'static str, Color) {
    if f.claim.is_none() {
        return match f.category.as_str() {
            "Runs" => ("• Output", Color::Cyan),
            "Files" => ("• Change", Color::Cyan),
            "Gaps" => ("– Gap", Color::Yellow),
            "Tests" if !f.review() => ("• Tests", Color::Cyan),
            _ => ("! Review", Color::LightMagenta),
        };
    }
    match f.verdict {
        Verdict::Verified => ("✓ Verified", Color::Green),
        Verdict::Contradicted => ("× Contradicted", Color::Red),
        Verdict::Unknown => ("? Unknown", Color::Yellow),
    }
}

fn detail(frame: &mut Frame, area: Rect, f: &Finding, scroll: &mut u16) {
    let (label, color) = badge(f);
    let mut lines = vec![
        Line::from(f.title.as_str()).bold().white(),
        Line::default(),
        Line::from(f.explanation.as_str()).fg(color),
        Line::default(),
        Line::from("EVIDENCE").cyan().bold(),
    ];
    if area.height < 10 {
        lines.remove(3);
        lines.remove(1);
    }
    for e in &f.evidence {
        if let Some(path) = &e.path {
            lines.push(Line::from(format!("• {path}")).cyan())
        }
        lines.extend(
            e.detail
                .lines()
                .map(|s| Line::from(format!("  {s}")).gray()),
        );
        lines.push(Line::default());
    }
    lines.push(Line::from("LIMITS").yellow().bold());
    lines.push(Line::from(f.limitation.as_str()).gray());
    let text = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::bordered()
            .title(format!(" {label} ").fg(color))
            .border_type(ratatui::widgets::BorderType::Rounded)
            .border_style(Style::new().fg(EDGE)),
    );
    let max = text
        .line_count(area.width)
        .saturating_sub(area.height.into())
        .min(u16::MAX as usize) as u16;
    *scroll = (*scroll).min(max);
    frame.render_widget(text.scroll((*scroll, 0)), area);
}
pub fn preview(text: &str, limit: usize) -> String {
    let text = if text.starts_with("[File: ") {
        text.split_once("] ").map_or(text, |(_, s)| s)
    } else {
        text
    };
    let text = text.lines().next().unwrap_or("Attachment");
    if text.chars().count() > limit {
        format!(
            "{}…",
            text.chars()
                .take(limit.saturating_sub(1))
                .collect::<String>()
        )
    } else {
        text.to_owned()
    }
}
