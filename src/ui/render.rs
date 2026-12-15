use super::state::App;
use super::theme::*;
use crate::model::EventKind;
use ratatui::{
    prelude::*,
    widgets::{Block, List, ListItem, Paragraph, Wrap},
};

fn label(event: &EventKind) -> String {
    match event {
        EventKind::Started => "Baseline captured".into(),
        EventKind::Tool {
            phase,
            name,
            cargo_test,
        } => {
            let command = if *cargo_test {
                " · cargo test (hook only)"
            } else {
                ""
            };
            format!("{phase}  {name}{command}")
        }
        EventKind::Prompt { requirements, .. } => {
            format!("Prompt · {} explicit requirements", requirements.len())
        }
        EventKind::Summary(c) => format!("Summary  ·  {} recognized claims", c.len()),
        EventKind::Ended => "Session ended".into(),
        EventKind::TestStarted { command, .. } => format!("Started  {command}"),
        EventKind::TestFinished {
            code,
            passed,
            failed,
            ..
        } => format!("Result  {passed} passed  {failed} failed  exit {code:?}"),
    }
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let [header, body, divider, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(u16::from(frame.area().height >= 18)),
        Constraint::Length(1),
    ])
    .vertical_margin(u16::from(frame.area().height >= 21))
    .areas(column(frame.area(), 96));
    let status = app.report.as_ref().map_or("Inspecting".into(), |r| {
        format!(
            "{}   ·   {}   ·   {} events   ·   {}",
            r.provider,
            r.status,
            r.timeline.len(),
            r.session
        )
    });
    frame.render_widget(
        Line::from(vec![brand(), format!("   {status}").fg(MUTED)]),
        header,
    );
    rule(frame, divider);
    frame.render_widget(
        if footer.width < 74 {
            keys(&[
                ("Esc", "Back"),
                ("↵", "Details"),
                ("Tab", "View"),
                ("q", "Quit"),
            ])
        } else {
            keys(&[
                ("Esc", "Back"),
                ("j/k", "Move"),
                ("↵", "Details"),
                ("Tab", "View"),
                ("v", "Verdict"),
                ("c", "Category"),
                ("q", "Quit"),
            ])
        },
        footer,
    );
    let Some(report) = &app.report else {
        frame.render_widget(
            Paragraph::new(app.error.as_deref().unwrap_or(" Reading working tree…"))
                .wrap(Wrap { trim: false })
                .yellow(),
            body,
        );
        return;
    };
    let totals = crate::model::Totals::count(&report.findings);
    frame.render_widget(
        Line::from(vec![
            format!("  {} files   ", totals.files).fg(MUTED),
            format!("{} verified   ", totals.verified).green(),
            format!("{} contradicted   ", totals.contradicted).red(),
            format!("{} unknown   ", totals.unknown).yellow(),
            format!("{} review", totals.review).light_magenta(),
        ]),
        Rect::new(header.x, header.y + 1, header.width, 1),
    );
    let (area, detail) = if app.expanded && !app.timeline {
        let [a, b] =
            Layout::vertical([Constraint::Percentage(42), Constraint::Percentage(58)]).areas(body);
        (a, Some(b))
    } else {
        (body, None)
    };
    let findings: Vec<_> = report.findings.iter().filter(|f| app.visible(f)).collect();
    let (title, items): (String, Vec<ListItem>) = if app.timeline {
        (
            " Timeline · newest first ".into(),
            report
                .timeline
                .iter()
                .rev()
                .map(|e| ListItem::new(format!(" {}   {}", e.at, label(&e.kind))))
                .collect(),
        )
    } else {
        let filter = app.filter.map_or("All".into(), |v| format!("{v:?}"));
        (
            format!(
                " {} · {filter} · {} ",
                app.category.unwrap_or("Findings"),
                findings.len()
            ),
            findings
                .iter()
                .map(|f| {
                    let (label, color) = super::receipt::badge(f);
                    ListItem::new(Line::from(vec![
                        format!("{label:<16}").fg(color).bold(),
                        format!("{:<15}", f.category).fg(MUTED),
                        f.title.clone().into(),
                        if f.category == "Tests" {
                            format!("  ·  {}", f.explanation).fg(color)
                        } else {
                            Span::raw("")
                        },
                    ]))
                })
                .collect(),
        )
    };
    let items = if items.is_empty() {
        vec![ListItem::new(" No matching findings").dark_gray()]
    } else {
        items
    };
    let list = List::new(items)
        .block(
            Block::new()
                .borders(ratatui::widgets::Borders::TOP)
                .padding(ratatui::widgets::Padding::new(
                    0,
                    0,
                    u16::from(area.height >= 9),
                    0,
                ))
                .title(title.fg(TEXT).bold())
                .border_style(Style::new().fg(EDGE)),
        )
        .highlight_symbol(" › ")
        .highlight_style(Style::new().bg(FOCUS).bold());
    frame.render_stateful_widget(list, area, &mut app.list);
    if let Some(area) = detail
        && let Some(f) = app.list.selected().and_then(|i| findings.get(i))
    {
        let mut lines = vec![Line::from(f.explanation.as_str()).bold(), Line::default()];
        for e in &f.evidence {
            if let Some(path) = &e.path {
                lines.push(Line::from(path.as_str()).fg(MUTED))
            }
            lines.extend(e.detail.lines().map(Line::from));
        }
        lines.push(Line::default());
        lines.push(Line::from(f.limitation.as_str()).fg(MUTED));
        let width = usize::from(area.width.saturating_sub(2).max(1));
        let rows: usize = lines
            .iter()
            .map(|line| line.width().div_ceil(width).max(1))
            .sum();
        app.scroll = app.scroll.min(rows.saturating_sub(1) as u16);
        let text = Paragraph::new(lines)
            .block(
                Block::new()
                    .borders(ratatui::widgets::Borders::TOP)
                    .title(" Evidence & limits ")
                    .fg(TEXT),
            )
            .wrap(Wrap { trim: false })
            .scroll((app.scroll, 0));
        frame.render_widget(text, area);
    }
}
