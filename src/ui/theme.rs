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
