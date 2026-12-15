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
    let roomy = frame.area().height >= 25;
    let [header, stats, tabs, body, divider, footer] = Layout::vertical([
        Constraint::Length(if short { 1 } else { 3 }),
        Constraint::Length(if short { 1 } else { 3 }),
        Constraint::Length(if roomy { 3 } else { 1 }),
        Constraint::Min(1),
        Constraint::Length(u16::from(roomy)),
        Constraint::Length(2),
    ])
    .margin(1)
    .areas(column(frame.area(), 110));
    if roomy {
        rule(frame, divider)
    }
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
                    "   /   {}   /   {}   /   {scope}",
                    r.provider,
                    r.at.get(..16).unwrap_or(&r.at).replace('T', " ")
                )
                .fg(MUTED),
            ]),
            Line::from(preview(&r.prompt, header.width.into()))
                .bold()
                .fg(TEXT),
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
                    .fg(MUTED),
                    last.fg(MUTED),
                ]),
            ]),
            stats,
        );
    }
    let nav = if roomy {
        let block = Block::bordered().border_style(Style::new().fg(EDGE));
        let nav = block.inner(tabs);
        frame.render_widget(block, tabs);
        nav
    } else {
        tabs
    };
    state.tabs = Layout::horizontal([Constraint::Ratio(1, 6); 6]).areas(nav);
    for (i, name) in TABS.iter().enumerate() {
        let mut cell = state.tabs[i];
        if roomy && i != 0 {
            frame.render_widget(
                Paragraph::new("┬\n│\n┴").fg(EDGE),
                Rect::new(cell.x, tabs.y, 1, 3),
            );
            cell.x += 1;
            cell.width = cell.width.saturating_sub(1);
        }
        let count = r.findings.iter().filter(|f| Ledger::matches(i, f)).count();
        let tab = if nav.width < 68 {
            Line::from(format!(
                "{} {}",
                i + 1,
                ["Clm", "Risk", "Run", "File", "Req", "Act"][i]
            ))
        } else if nav.width < 98 {
            Line::from(format!("{} {name}", i + 1))
        } else {
            Line::from(format!(" {}  {name}  {count} ", i + 1))
        }
        .centered();
        frame.render_widget(
            if state.method == 0 && state.tab == i {
                tab.fg(ACCENT).bold()
            } else {
                tab.fg(MUTED)
            },
            cell,
        );
    }
    let body = if roomy {
        Rect::new(body.x, body.y + 1, body.width, body.height - 1)
    } else {
        body
    };
    let wide = body.width >= 100;
    let layout = if wide {
        Layout::horizontal([Constraint::Percentage(44), Constraint::Percentage(56)]).spacing(3)
    } else {
        Layout::vertical([Constraint::Percentage(48), Constraint::Percentage(52)])
    };
    let [left, right] = layout.areas(body);
    state.page = right.height.saturating_sub(3).max(1);
    let rows = state.rows(r);
    state.count = rows.len();
    if state.list.selected().is_none_or(|i| i >= state.count) {
        state.select(0)
    }
    let block = Block::new()
        .padding(ratatui::widgets::Padding::new(
            0,
            0,
            u16::from(roomy && left.height > 5),
            0,
        ))
        .title(format!(
            " {} · {} · {} ",
            [TABS[state.tab], "All passive", "All active", "Assisted"][state.method],
            ["All verdicts", "Contradicted", "Unknown", "Verified"][state.verdict],
            state.count
        ))
        .title_style(Style::new().fg(MUTED));
    state.rows = block.inner(left);
    let items = rows.iter().map(|f| {
        let (label, color) = badge(f);
        ListItem::new(Line::from(vec![
            format!("{label:<15}").fg(color).bold(),
            preview(&f.title, state.rows.width.saturating_sub(18).into()).fg(TEXT),
        ]))
    });
    frame.render_stateful_widget(
        List::new(items)
            .block(block)
            .highlight_symbol(" › ")
            .highlight_style(Style::new().bg(FOCUS).bold()),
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
            "No explicit requirements recognized.",
            "No active observations yet.",
        ][state.tab];
        frame.render_widget(
            Paragraph::new(if state.method + state.verdict > 0 {
                "No filter matches."
            } else {
                msg
            })
            .wrap(Wrap { trim: true })
            .fg(MUTED),
            state.rows,
        );
        frame.render_widget(
            Paragraph::new("Missing evidence cannot establish success.")
                .wrap(Wrap { trim: true })
                .yellow(),
            right,
        );
    }
    let nav_keys = if footer.width < 65 {
        keys(&[
            ("Esc", "Back"),
            ("1–6", "Tab"),
            ("j/k", "Move"),
            ("v/m", "Filter"),
        ])
    } else {
        keys(&[
            ("Esc", "Back"),
            ("1–6", "View"),
            ("j/k", "Move"),
            ("Pg", "Read"),
            ("v", "Verdict"),
            ("m", "Method"),
        ])
    };
    let checks = if state.status.is_empty() {
        keys(&[
            ("a", "Check"),
            ("A", "Session"),
            ("D", "Demo"),
            ("i", "Plan"),
            ("x", "Stop"),
        ])
    } else {
        Line::from(state.status.as_str()).fg(ACCENT).centered()
    };
    frame.render_widget(Paragraph::new(vec![nav_keys, checks]), footer);
    let actions = state.checks.confirmation();
    if !actions.is_empty() || state.planner.confirming() {
        let mut lines = vec![
            Line::from("Current state · isolated Python or snapshot lookup").yellow(),
            Line::from("No network · saves local evidence").fg(MUTED),
        ];
        if state.planner.confirming() {
            lines = vec![
                Line::from("Send unresolved prompt and reply excerpts to local Ollama?").yellow(),
                Line::from("May include private data. Use a trusted local-only server.").fg(MUTED),
                Line::from("One request · 8 KiB input · 1,200 output tokens · saves proposals")
                    .cyan(),
            ];
        }
        lines.extend(
            actions
                .into_iter()
                .map(|s| Line::from(format!("• {s}")).white()),
        );
        lines.push(Line::from("y Run    Esc Cancel").fg(ACCENT));
        let area = frame.area().inner(Margin {
            horizontal: 2,
            vertical: 1,
        });
        frame.render_widget(ratatui::widgets::Clear, area);
        let confirm = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(" Confirm checks "));
        state.approval_visible = confirm.line_count(area.width) <= usize::from(area.height);
        if state.approval_visible {
            frame.render_widget(confirm, area)
        } else {
            frame.render_widget(
                Paragraph::new("Enlarge the terminal to inspect all actions. Esc cancels.")
                    .yellow()
                    .wrap(Wrap { trim: false }),
                area,
            )
        }
    }
}

pub(super) fn badge(f: &Finding) -> (&'static str, Color) {
    if f.basis.method == "Assisted" {
        return ("? Proposed", Color::Cyan);
    }
    if f.claim.is_none() && !matches!(f.category.as_str(), "Requirements" | "Active") {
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
        Line::from(f.title.as_str()).bold().fg(TEXT),
        Line::default(),
        Line::from(f.explanation.as_str()).fg(TEXT),
        Line::default(),
        Line::from(format!("{} · {}", f.basis.method, f.basis.kind)).fg(MUTED),
        Line::from("Evidence").fg(ACCENT).bold(),
    ];
    if area.height < 10 {
        lines.remove(3);
        lines.remove(1);
    }
    for e in &f.evidence {
        if let Some(path) = &e.path {
            lines.push(Line::from(format!("› {path}")).fg(TEXT))
        }
        lines.extend(
            e.detail
                .lines()
                .map(|s| Line::from(format!("  {s}")).gray()),
        );
        lines.push(Line::default());
    }
    lines.push(Line::from("Limits").fg(ACCENT).bold());
    lines.push(Line::from(f.limitation.as_str()).fg(MUTED));
    lines.push(Line::default());
    lines.push(Line::from(format!("Source · {}", f.basis.source)).fg(MUTED));
    lines.push(Line::from(format!("State · {}", f.basis.state)).fg(MUTED));
    let text = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::new()
            .title(label.fg(color).bold())
            .padding(ratatui::widgets::Padding::new(
                0,
                0,
                u16::from(area.height > 8),
                0,
            )),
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
