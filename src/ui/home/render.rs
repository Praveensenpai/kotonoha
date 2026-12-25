use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
    Frame,
};

use super::{HomeAction, HomeStats};
use crate::ui::kit::{pad_width, render_footer, render_header, render_too_small, HeaderPill};
use crate::ui::theme::Theme;

pub fn render_home(frame: &mut Frame<'_>, stats: &HomeStats, selected: usize) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(Theme::BG)), area);
    if render_too_small(frame, area) {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(area);

    home_header(frame, chunks[0], stats);
    let direction = if chunks[1].width >= 88 {
        Direction::Horizontal
    } else {
        Direction::Vertical
    };
    let body = Layout::default()
        .direction(direction)
        .constraints(if direction == Direction::Horizontal {
            [Constraint::Percentage(46), Constraint::Percentage(54)]
        } else {
            [Constraint::Percentage(60), Constraint::Percentage(40)]
        })
        .split(chunks[1]);

    render_menu(frame, body[0], stats, selected);
    render_overview(frame, body[1], stats, selected);

    let status = stats
        .status_message
        .as_deref()
        .unwrap_or("Ready. Select an action or press 1-9 to jump straight in.");
    let status_color = if stats.status_message.is_some() {
        Theme::GREEN
    } else {
        Theme::CYAN
    };
    render_footer(
        frame,
        chunks[2],
        status,
        status_color,
        &[
            ("↑↓/jk", "navigate"),
            ("1-9", "launch"),
            ("D", "Doctor"),
            ("Enter", "open"),
            ("q", "quit"),
        ],
    );
}

fn render_menu(frame: &mut Frame<'_>, area: Rect, stats: &HomeStats, selected: usize) {
    let block = Block::default()
        .title(Span::styled(" Menu ", Theme::title(true)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(true))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = block.inner(area);
    let inner_w = inner.width as usize;

    let rows: Vec<Line<'_>> = HomeAction::ALL
        .iter()
        .enumerate()
        .skip((selected + 1).saturating_sub(inner.height as usize))
        .map(|(i, _)| menu_item(i, stats, i == selected, inner_w))
        .collect();

    frame.render_widget(Paragraph::new(rows).block(block), area);
}

fn render_overview(frame: &mut Frame<'_>, area: Rect, stats: &HomeStats, selected: usize) {
    let act = HomeAction::ALL[selected];
    let block = Block::default()
        .title(Span::styled(" Overview ", Theme::title(false)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(false))
        .style(Style::default().bg(Theme::CARD_BG));

    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("  {}", act.label()),
            Style::default()
                .fg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            format!("  {}", act.description()),
            Style::default().fg(Theme::TEXT),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "  Workspace",
            Style::default()
                .fg(Theme::LAVENDER)
                .add_modifier(Modifier::BOLD),
        )),
    ];
    lines.extend(workspace_rows(stats));

    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        area,
    );
}

fn home_header(frame: &mut Frame<'_>, area: Rect, stats: &HomeStats) {
    let ai_short = if stats.ai_label.is_empty() {
        "AI: Off".to_string()
    } else {
        let first = stats.ai_label.split_whitespace().next().unwrap_or("AI");
        format!("AI: {first}")
    };
    let pills = vec![
        HeaderPill::new(
            if stats.anki_connected {
                "Anki: Online"
            } else {
                "Anki: Offline"
            },
            if stats.anki_connected {
                Theme::GREEN
            } else {
                Theme::YELLOW
            },
        ),
        HeaderPill::new(
            ai_short,
            if stats.ai_label.is_empty() {
                Theme::OVERLAY
            } else {
                Theme::CYAN
            },
        ),
        HeaderPill::new(
            format!("Queue: {}", stats.queue_count),
            if stats.queue_count > 0 {
                Theme::LAVENDER
            } else {
                Theme::OVERLAY
            },
        ),
        HeaderPill::new(
            format!("Unsync: {}", stats.unsynced_count),
            if stats.unsynced_count > 0 {
                Theme::YELLOW
            } else {
                Theme::OVERLAY
            },
        ),
    ];
    render_header(
        frame,
        area,
        "言の葉",
        &format!("kotonoha v{}", stats.version),
        &pills,
    );
}

fn workspace_rows(stats: &HomeStats) -> Vec<Line<'static>> {
    let ai_line = if stats.ai_label.is_empty() {
        "Disabled (configure in Settings)".to_string()
    } else {
        stats.ai_label.clone()
    };

    let stat_row = |label: &str, value: String, color| {
        Line::from(vec![
            Span::styled(
                format!("  {label:<16}"),
                Style::default().fg(Theme::SUBTEXT),
            ),
            Span::styled(
                value,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
        ])
    };

    vec![
        stat_row("Known words", stats.known_count.to_string(), Theme::GREEN),
        stat_row("Mined cards", stats.mined_count.to_string(), Theme::CYAN),
        stat_row(
            "Ignored names",
            stats.ignored_count.to_string(),
            Theme::SUBTEXT,
        ),
        stat_row(
            "Saved bundles",
            stats.bundle_count.to_string(),
            Theme::LAVENDER,
        ),
        stat_row(
            "Flagged reports",
            stats.reports_count.to_string(),
            if stats.reports_count > 0 {
                Theme::YELLOW
            } else {
                Theme::SUBTEXT
            },
        ),
        stat_row("AI primary", ai_line, Theme::TEXT),
    ]
}

fn menu_item(i: usize, stats: &HomeStats, active: bool, inner_w: usize) -> Line<'static> {
    let act = HomeAction::ALL[i];
    let bg = if active {
        Theme::SURFACE
    } else {
        Theme::CARD_BG
    };
    let badge = act.badge(stats);
    let badge_len = badge.as_ref().map(|(s, _)| s.len() + 2).unwrap_or(0);
    let key_tag = if i < 9 {
        format!(" {} ", i + 1)
    } else if act == HomeAction::Doctor {
        " D ".to_string()
    } else {
        "   ".to_string()
    };
    let label_w = inner_w.saturating_sub(5 + badge_len).max(10);
    let mut spans = vec![
        Span::styled(
            if active { "▎" } else { " " },
            Style::default().fg(Theme::PINK).bg(bg),
        ),
        Span::styled(key_tag, Style::default().fg(Theme::MUTED).bg(bg)),
        Span::styled(
            pad_width(act.label(), label_w),
            Style::default()
                .fg(if active { Theme::TEXT } else { Theme::SUBTEXT })
                .bg(bg)
                .add_modifier(if active {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ),
    ];
    if let Some((text, highlight)) = badge {
        spans.push(Span::styled(
            format!(" {text} "),
            Style::default()
                .fg(if highlight {
                    Theme::YELLOW
                } else {
                    Theme::LAVENDER
                })
                .bg(bg),
        ));
    }
    Line::from(spans)
}
