use ratatui::prelude::*;

pub const MINT: Color = Color::Rgb(93, 228, 199);
pub const INK: Color = Color::Rgb(16, 29, 37);
pub const MUTED: Color = Color::Rgb(149, 166, 185);
pub const EDGE: Color = Color::Rgb(66, 85, 105);
pub const FOCUS: Color = Color::Rgb(28, 52, 67);

pub fn keys(items: &[(&'static str, &'static str)]) -> Line<'static> {
    Line::from(
        items
            .iter()
            .flat_map(|&(key, label)| [key.fg(MINT).bold(), format!(" {label}   ").fg(MUTED)])
            .collect::<Vec<_>>(),
    )
    .centered()
}

pub fn brand() -> Span<'static> {
    "  GROUNDTRUTH  ".fg(INK).bg(MINT).bold()
}

/// Keep the distinguishing end of a long path visible in a narrow pane.
pub fn path_label(path: &std::path::Path, width: u16) -> String {
    let value = path.to_string_lossy();
    if Line::from(value.as_ref()).width() <= usize::from(width) {
        return value.into_owned();
    }
    let mut size = 1;
    let mut start = value.len();
    for (index, c) in value.char_indices().rev() {
        size += Line::from(c.to_string()).width();
        if size > usize::from(width) {
            break;
        }
        start = index;
    }
    format!("…{}", &value[start..])
}

#[test]
fn path_keeps_unicode_directory_names() {
    assert_eq!(path_label(std::path::Path::new("/alpha/项目"), 6), "…/项目");
}

pub fn compact_warning(frame: &mut Frame) -> bool {
    let area = frame.area();
    if area.width >= 44 && area.height >= 15 {
        return false;
    }
    frame.render_widget(
        ratatui::widgets::Paragraph::new("Groundtruth\nResize to 44 × 15 or larger\nq Quit")
            .centered()
            .fg(MINT)
            .wrap(ratatui::widgets::Wrap { trim: true }),
        area,
    );
    true
}
