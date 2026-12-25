use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use super::theme::Theme;
use crate::ui::kit::centered_rect;

const MAIN_SHORTCUTS: &[(&str, &str)] = &[
    ("Shift+M", "Mine current card"),
    ("N / Space", "Skip sentence"),
    ("K / U", "Mark known / Unmark known"),
    ("I", "Ignore word"),
    ("Z", "Undo previous action"),
    ("Tab / Shift+Tab", "Next / Previous local example"),
    ("R", "Replay current audio"),
    ("S", "Search Nadeshiko online examples"),
    ("E", "Edit definition & translations"),
    ("A", "Trim audio boundaries"),
    ("G", "On-demand grammar breakdown"),
    ("C / F", "Dictionary entry / Edit reading"),
    ("B", "Report current example"),
    ("?", "Toggle this help overlay"),
    ("Q / Esc", "Quit session"),
];

pub fn render_help_modal(f: &mut Frame<'_>, area: Rect, context_title: &str) {
    let height = (MAIN_SHORTCUTS.len() as u16 + 5).min(area.height.saturating_sub(2));
    let popup = centered_rect(area, 72, 68, height);
    f.render_widget(Clear, popup);

    let mut lines: Vec<Line<'static>> = MAIN_SHORTCUTS
        .iter()
        .map(|&(key, desc)| {
            Line::from(vec![
                Span::styled(
                    format!("  {key:<18}"),
                    Style::default()
                        .fg(Theme::PINK)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(desc, Style::default().fg(Theme::TEXT)),
            ])
        })
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "  Press Esc or ? to close help.",
        Style::default().fg(Theme::SUBTEXT),
    ));

    let block = Block::default()
        .title(format!(" Keyboard Help · {context_title} "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::BORDER_FOCUSED))
        .style(Style::default().bg(Theme::CARD_BG));
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        popup,
    );
}
