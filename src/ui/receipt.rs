use crate::history::Receipt;
use ratatui::{
    prelude::*,
    widgets::{Block, Paragraph, Wrap},
};

pub fn draw(frame: &mut Frame, r: &Receipt, scroll: &mut u16) {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .margin(1)
    .areas(frame.area());
    frame.render_widget(
        Line::from(vec![
            " ✓  RECEIPT ".on_cyan().black().bold(),
            format!("   {}   ·   {}", r.provider, r.at).cyan(),
        ]),
        header,
    );
    let mut lines = vec![
        Line::from("REQUEST").cyan().bold(),
        Line::from(preview(&r.prompt, 120)),
        Line::default(),
        Line::from("REPORTED DELIVERY").cyan().bold(),
        Line::from(if r.reply.is_empty() {
            "No final reply recorded".into()
        } else {
            preview(&r.reply, 120)
        }),
        Line::default(),
        Line::from("EXECUTION EVIDENCE").cyan().bold(),
        Line::from(format!(
            "{} shell commands   ·   {} nonzero exits",
            r.commands, r.failures
        )),
    ];
    if r.tests.is_empty() && r.findings.is_empty() {
        lines.push(Line::from("No recognized test results. Execution unknown.").yellow())
    }
    for test in &r.tests {
        lines.push(Line::from(test.as_str()))
    }
    if r.not_run.is_empty() {
        lines.push(
            Line::from("Not run  ·  No named skips recorded. Full coverage unknown.").yellow(),
        );
    }
    for (label, names, color) in [
        ("Failed", &r.failed, Color::Red),
        ("Not run", &r.not_run, Color::Yellow),
        ("Passed", &r.passed, Color::Green),
    ] {
        if !names.is_empty() {
            lines.push(Line::from(format!("{label}  ·  {}", names.join(", "))).fg(color));
        }
    }
    for path in &r.changes {
        lines.push(Line::from(format!("File tool  ·  {path}")))
    }
    if r.findings.is_empty() {
        lines.push(
            Line::from("Transcript only. File differences and test freshness are unknown.")
                .yellow(),
        );
    } else {
        lines.push(Line::default());
        lines.push(Line::from("GROUNDTRUTH  /  at completion").cyan().bold());
        for f in &r.findings {
            let color = match f.verdict {
                crate::model::Verdict::Verified => Color::Green,
                crate::model::Verdict::Unknown => Color::Yellow,
                crate::model::Verdict::Contradicted => Color::Red,
            };
            lines.push(Line::from(format!("{:?}  ·  {}", f.verdict, f.title)).fg(color));
            lines.push(Line::from(f.explanation.as_str()));
        }
    }
    if r.incomplete {
        lines.push(Line::from("Partial record or missing final reply.").yellow())
    }
    let mut section = |title: &'static str, text: &str| {
        lines.push(Line::default());
        lines.push(Line::from(title).cyan().bold());
        lines.extend(text.lines().map(|s| Line::from(s.to_owned())));
    };
    if let Some(plan) = r.updates.first() {
        section("AGENT INTENT  /  first update", plan)
    }
    if !r.reply.is_empty() {
        section("FULL AGENT REPLY", &r.reply)
    }
    section("FULL PROMPT", &r.prompt);
    if r.updates.len() > 1 {
        section("PROGRESS UPDATES", &r.updates[1..].join("\n\n"))
    }
    for f in &r.findings {
        lines.push(Line::default());
        lines.push(
            Line::from(format!("EVIDENCE  /  {}", f.title))
                .cyan()
                .bold(),
        );
        for e in &f.evidence {
            if let Some(path) = &e.path {
                lines.push(Line::from(path.as_str()).bold())
            }
            lines.extend(e.detail.lines().map(Line::from));
        }
        lines.push(Line::from(f.limitation.as_str()).yellow());
    }
    let text = Paragraph::new(lines)
        .wrap(Wrap { trim: true })
        .block(Block::bordered().border_style(Style::new().dark_gray()));
    let max = text
        .line_count(body.width)
        .saturating_sub(body.height.into())
        .min(u16::MAX as usize) as u16;
    *scroll = (*scroll).min(max);
    frame.render_widget(text.scroll((*scroll, 0)), body);
    frame.render_widget(
        Line::from(format!(
            " Esc  Prompts     ↑↓  Scroll     PgUp/Dn  Page     q  Quit     {}% ",
            u32::from(*scroll) * 100 / u32::from(max.max(1))
        ))
        .cyan(),
        footer,
    );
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
