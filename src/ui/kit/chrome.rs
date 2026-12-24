use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::ui::theme::Theme;

pub const MIN_WIDTH: u16 = 60;
pub const MIN_HEIGHT: u16 = 14;

#[derive(Debug, Clone)]
pub struct HeaderPill {
    pub label: String,
    pub color: Color,
}

impl HeaderPill {
    pub fn new(label: impl Into<String>, color: Color) -> Self {
        Self {
            label: label.into(),
            color,
        }
    }
}

pub fn render_too_small(frame: &mut Frame<'_>, area: Rect) -> bool {
    if area.width >= MIN_WIDTH && area.height >= MIN_HEIGHT {
        return false;
    }
    let msg = Paragraph::new(format!(
        "Terminal too small ({}x{}). Resize to at least {}x{}.",
        area.width, area.height, MIN_WIDTH, MIN_HEIGHT
    ))
    .style(Style::default().fg(Theme::YELLOW))
    .alignment(Alignment::Center);
    frame.render_widget(msg, area);
    true
}

pub fn render_header(
    frame: &mut Frame<'_>,
    area: Rect,
    brand: &str,
    subtitle: &str,
    pills: &[HeaderPill],
) {
    let mut spans = vec![
        Span::styled(format!(" {brand} "), Theme::pill(Theme::PINK)),
        Span::raw("  "),
        Span::styled(
            subtitle.to_string(),
            Style::default()
                .fg(Theme::TEXT)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    for pill in pills {
        spans.push(Span::raw("   "));
        spans.push(Span::styled(
            format!(" {} ", pill.label),
            Style::default()
                .fg(Theme::BG)
                .bg(pill.color)
                .add_modifier(Modifier::BOLD),
        ));
    }
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(false))
        .style(Style::default().bg(Theme::CARD_BG));
    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

pub fn render_footer(
    frame: &mut Frame<'_>,
    area: Rect,
    status: &str,
    status_color: Color,
    hints: &[(&str, &str)],
) {
    let mut hint_spans = vec![Span::raw(" ")];
    for (idx, (key, desc)) in hints.iter().enumerate() {
        if idx > 0 {
            hint_spans.push(Span::raw("  "));
        }
        hint_spans.push(Span::styled((*key).to_string(), Theme::key_style()));
        hint_spans.push(Span::styled(format!(" {desc}"), Theme::desc_style()));
    }
    let lines = vec![
        Line::from(Span::styled(
            format!(" {status}"),
            Style::default().fg(status_color),
        )),
        Line::from(hint_spans),
    ];
    frame.render_widget(Paragraph::new(lines), area);
}

pub fn centered_rect(area: Rect, width_pct: u16, max_width: u16, height: u16) -> Rect {
    let target_w = ((area.width as u32 * width_pct as u32) / 100) as u16;
    let width = target_w.min(max_width).min(area.width).max(20);
    let h = height.min(area.height).max(7);
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(area.height.saturating_sub(h) / 2),
            Constraint::Length(h),
            Constraint::Min(0),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(area.width.saturating_sub(width) / 2),
            Constraint::Length(width),
            Constraint::Min(0),
        ])
        .split(vert[1])[1]
}

pub fn truncate_width(text: &str, max_width: usize) -> String {
    let flat = text.replace('\n', " ");
    if UnicodeWidthStr::width(flat.as_str()) <= max_width {
        return flat;
    }
    if max_width == 0 {
        return String::new();
    }
    let target = max_width.saturating_sub(1);
    let mut out = String::new();
    let mut width = 0;
    for g in flat.graphemes(true) {
        let gw = UnicodeWidthStr::width(g).clamp(1, 2);
        if width + gw > target {
            break;
        }
        out.push_str(g);
        width += gw;
    }
    out.push('…');
    out
}

pub fn pad_width(text: &str, width: usize) -> String {
    let used = UnicodeWidthStr::width(text);
    if used >= width {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(width - used))
    }
}
