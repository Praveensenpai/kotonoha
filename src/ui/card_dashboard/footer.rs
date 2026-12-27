use ratatui::{
    layout::Alignment,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use super::render::ExampleViewMeta;
use super::theme::Theme;

const COMPACT_TOOLBAR: &[(&str, &str, ratatui::style::Color)] = &[
    ("M ", "Mine  ", Theme::GREEN),
    ("N ", "Skip  ", Theme::YELLOW),
    ("Tab ", "Ex  ", Theme::CYAN),
    ("S ", "Online  ", Theme::LAVENDER),
    ("E ", "Edit  ", Theme::PINK),
    ("Z ", "Undo  ", Theme::YELLOW),
    ("? ", "Help  ", Theme::CYAN),
    ("Q ", "Quit", Theme::SUBTEXT),
];

const FULL_TOOLBAR: &[(&str, &str, ratatui::style::Color)] = &[
    ("[Shift+M] ", "Mine ", Theme::GREEN),
    ("[N] ", "Skip ", Theme::YELLOW),
    ("[Tab] ", "Ex ", Theme::CYAN),
    ("[S] ", "Online ", Theme::LAVENDER),
    ("[E] ", "Edit ", Theme::PINK),
    ("[A] ", "Audio ", Theme::PINK),
    ("[G] ", "Grammar ", Theme::LAVENDER),
    ("[Z] ", "Undo ", Theme::YELLOW),
    ("[?] ", "Help ", Theme::CYAN),
    ("[Q] ", "Quit", Theme::SUBTEXT),
];

pub fn render_footer_toolbar(
    f: &mut Frame<'_>,
    area: ratatui::layout::Rect,
    meta: &ExampleViewMeta,
) {
    let status_line = if let Some(ref notice) = meta.status_notice {
        Line::styled(format!(" {notice}"), Style::default().fg(Theme::YELLOW))
    } else if meta.at_session_end {
        Line::styled(
            " Session complete. Press Z to undo the last action, or Enter/Q to finish & sync.",
            Style::default().fg(Theme::GREEN),
        )
    } else {
        Line::from("")
    };
    let items = if area.width < 108 {
        COMPACT_TOOLBAR
    } else {
        FULL_TOOLBAR
    };
    let mut spans = Vec::with_capacity(items.len() * 2);
    for &(key, label, color) in items {
        spans.push(Span::styled(
            key,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(label, Style::default().fg(Theme::TEXT)));
    }
    let lines = vec![status_line, Line::from(spans)];
    let p = Paragraph::new(lines).alignment(Alignment::Center).block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(Theme::BORDER)),
    );
    f.render_widget(p, area);
}
