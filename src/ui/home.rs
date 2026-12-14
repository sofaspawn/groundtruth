use ratatui::{
    prelude::*,
    widgets::{Paragraph, Wrap},
};

pub fn draw(frame: &mut Frame, project: &str) -> Rect {
    let [banner, body, footer] = Layout::vertical([
        Constraint::Length(5),
        Constraint::Min(1),
        Constraint::Length(2),
    ])
    .margin(1)
    .areas(frame.area());
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec!["  ▛▀▀▀▜   ".cyan(), "GROUNDTRUTH".bold().white()]),
            Line::from(vec!["  ▌ ✓ ▐   ".cyan(), project.cyan().bold()]),
            Line::from(vec![
                "  ▙▄▟▄▟   ".cyan(),
                "Review what your coding agent did, one prompt at a time.".gray(),
            ]),
        ]),
        banner,
    );
    frame.render_widget(Paragraph::new(" l  Live audit     q  Quit").cyan(), footer);
    body
}

pub fn message(frame: &mut Frame, area: Rect, text: &str) {
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }).gray(), area);
}
