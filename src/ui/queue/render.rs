use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
    Frame,
};

use crate::ui::helpers::format_timestamp;
use crate::ui::kit::{
    pad_width, render_footer, render_header, render_too_small, truncate_width, HeaderPill,
};
use crate::ui::theme::Theme;

use super::state::{format_offset, QueueBrowserState, QueueFocus, QueueWord, WordStatus};

pub fn render_queue_browser(
    frame: &mut Frame<'_>,
    state: &mut QueueBrowserState,
) -> (usize, usize) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(Theme::BG)), area);
    if render_too_small(frame, area) {
        return (1, 1);
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);

    let meta = &state.meta;
    let pills = vec![
        HeaderPill::new(
            format!("pressed {}", format_timestamp(meta.timestamp_ms)),
            Theme::CYAN,
        ),
        HeaderPill::new(format!("±{}s", state.window_ms / 1000), Theme::LAVENDER),
    ];
    render_header(
        frame,
        chunks[0],
        &format!("Queue {}/{}", meta.entry_idx + 1, meta.total_entries),
        &meta.title,
        &pills,
    );

    let heights = if !state.meta.has_subtitle {
        render_missing_subtitle(frame, chunks[1], state);
        (1, 1)
    } else {
        render_split_body(frame, chunks[1], state)
    };

    let status = state
        .status_note
        .as_deref()
        .or(state.meta.banner.as_deref())
        .unwrap_or("Ready. Select a line and pick any unknown or known word to mine.");
    let status_color = if state.meta.banner.is_some() && state.status_note.is_none() {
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
            ("j/k", "move"),
            ("Tab", "pane"),
            ("Space", "audio"),
            ("-/+", "window"),
            ("t", "all"),
            ("Enter", "mine"),
            ("d", "remove"),
            ("n/p", "queue"),
            ("q", "quit"),
        ],
    );
    heights
}

fn render_split_body(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut QueueBrowserState,
) -> (usize, usize) {
    let horizontal = area.width >= 90;
    let panes = Layout::default()
        .direction(if horizontal {
            Direction::Horizontal
        } else {
            Direction::Vertical
        })
        .constraints(if horizontal {
            [Constraint::Percentage(60), Constraint::Percentage(40)]
        } else {
            [Constraint::Percentage(55), Constraint::Percentage(45)]
        })
        .split(area);

    let line_height = panes[0].height.saturating_sub(2) as usize;
    let word_height = panes[1].height.saturating_sub(2) as usize;
    state.sync_scroll(line_height, word_height);

    render_lines_pane(frame, panes[0], state, line_height);
    render_words_pane(frame, panes[1], state, word_height);
    (line_height, word_height)
}

fn render_lines_pane(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &QueueBrowserState,
    visible_height: usize,
) {
    let focused = state.focus == QueueFocus::Lines;
    let header = format!(
        " Lines near {} ({}) ",
        format_timestamp(state.meta.timestamp_ms),
        state.lines.len()
    );
    let block = Block::default()
        .title(Span::styled(header, Theme::title(focused)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(focused))
        .style(Style::default().bg(Theme::CARD_BG));

    if state.lines.is_empty() {
        let empty = Paragraph::new(
            "\n  No subtitle lines inside this window.\n  Press + to widen the window (±5s).",
        )
        .style(Style::default().fg(Theme::SUBTEXT))
        .block(block);
        frame.render_widget(empty, area);
        return;
    }

    let inner_width = area.width.saturating_sub(2) as usize;
    let text_width = inner_width.saturating_sub(24).max(10);
    let rows: Vec<Line<'_>> = state
        .lines
        .iter()
        .enumerate()
        .skip(state.line_scroll)
        .take(visible_height)
        .map(|(idx, line)| {
            let selected = idx == state.line_idx;
            let row_bg = if selected {
                Theme::SURFACE
            } else {
                Theme::CARD_BG
            };
            let offset = format_offset(line.offset_ms);
            let offset_color = if line.offset_ms == 0 {
                Theme::CYAN
            } else if line.offset_ms < 0 {
                Theme::LAVENDER
            } else {
                Theme::SUBTEXT
            };
            let badge = line_badge(line.unknown_count, line.content_count);
            let badge_color = if line.unknown_count > 0 {
                Theme::YELLOW
            } else {
                Theme::SUBTEXT
            };
            let dialog = truncate_width(&line.text, text_width);
            Line::from(vec![
                Span::styled(
                    if selected { "▎ " } else { "  " },
                    Style::default()
                        .fg(Theme::PINK)
                        .bg(row_bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{:<5} ", format_timestamp(line.start_ms)),
                    Style::default().fg(Theme::SUBTEXT).bg(row_bg),
                ),
                Span::styled(
                    format!("{offset:>6}  "),
                    Style::default().fg(offset_color).bg(row_bg),
                ),
                Span::styled(
                    pad_width(&dialog, text_width),
                    Style::default()
                        .fg(if selected {
                            Theme::TEXT
                        } else {
                            Theme::SUBTEXT
                        })
                        .bg(row_bg)
                        .add_modifier(if selected {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(
                    format!(" {badge:>4}"),
                    Style::default().fg(badge_color).bg(row_bg),
                ),
            ])
        })
        .collect();

    frame.render_widget(Paragraph::new(rows).block(block), area);
}

fn render_words_pane(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &QueueBrowserState,
    visible_height: usize,
) {
    let focused = state.focus == QueueFocus::Words;
    let title = match state.current_line() {
        Some(line) => {
            let actor = line
                .actor
                .as_deref()
                .map(|a| format!(" · {a}"))
                .unwrap_or_default();
            format!(
                " Words · {} ({}){} ",
                format_timestamp(line.start_ms),
                format_offset(line.offset_ms),
                actor
            )
        }
        None => " Words ".to_string(),
    };
    let block = Block::default()
        .title(Span::styled(title, Theme::title(focused)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(focused))
        .style(Style::default().bg(Theme::CARD_BG));

    let words = state.current_words();
    if words.is_empty() {
        let hint = if state.show_all_tokens {
            "\n  No tokens found on this line."
        } else {
            "\n  No content words on this line.\n  Press t to show all tokens (interjections/particles)."
        };
        frame.render_widget(
            Paragraph::new(hint)
                .style(Style::default().fg(Theme::SUBTEXT))
                .block(block),
            area,
        );
        return;
    }

    let inner_width = area.width.saturating_sub(2) as usize;
    let rows: Vec<Line<'_>> = words
        .iter()
        .enumerate()
        .skip(state.word_scroll)
        .take(visible_height)
        .map(|(idx, word)| format_word_row(word, idx == state.word_idx, focused, inner_width))
        .collect();

    frame.render_widget(Paragraph::new(rows).block(block), area);
}

fn format_word_row(word: &QueueWord, selected: bool, focused: bool, width: usize) -> Line<'static> {
    let row_bg = if selected && focused {
        Theme::SURFACE
    } else {
        Theme::CARD_BG
    };
    let status_color = match word.status {
        WordStatus::Unknown => Theme::YELLOW,
        WordStatus::Known => Theme::SUBTEXT,
        WordStatus::Mined => Theme::GREEN,
        WordStatus::Ignored => Theme::RED,
    };
    let lemma_suffix = if word.surface != word.lemma {
        format!(" -> {}", word.lemma)
    } else {
        String::new()
    };
    let reading_suffix = if !word.reading.is_empty() && word.reading != word.lemma {
        format!(" ({})", word.reading)
    } else {
        String::new()
    };
    let budget = width.saturating_sub(8).max(8);
    let label = truncate_width(
        &format!("{}{}{}", word.surface, lemma_suffix, reading_suffix),
        budget,
    );
    Line::from(vec![
        Span::styled(
            if selected { "▎ " } else { "  " },
            Style::default()
                .fg(if focused { Theme::PINK } else { Theme::SUBTEXT })
                .bg(row_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{} ", word.status.tag()),
            Style::default()
                .fg(status_color)
                .bg(row_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            pad_width(&label, budget),
            Style::default()
                .fg(if word.is_content_word {
                    Theme::TEXT
                } else {
                    Theme::SUBTEXT
                })
                .bg(row_bg),
        ),
    ])
}

fn render_missing_subtitle(frame: &mut Frame<'_>, area: Rect, state: &QueueBrowserState) {
    let block = Block::default()
        .title(Span::styled(
            " Subtitle not found ",
            Style::default()
                .fg(Theme::YELLOW)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::YELLOW))
        .style(Style::default().bg(Theme::CARD_BG));
    let text =
        vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("  No paired subtitle found for: {}", state.meta.file_name),
            Style::default().fg(Theme::TEXT),
        )),
        Line::from(Span::styled(
            format!("  Pressed at: {}", format_timestamp(state.meta.timestamp_ms)),
            Style::default().fg(Theme::CYAN),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "  Run subsink to fetch or generate subtitles, place next to the video, then reopen.",
            Style::default().fg(Theme::SUBTEXT),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "  Press d to remove this timestamp, or n / p to keep it and switch.",
            Style::default().fg(Theme::LAVENDER),
        )),
    ];
    frame.render_widget(
        Paragraph::new(text).wrap(Wrap { trim: false }).block(block),
        area,
    );
}

fn line_badge(unknown_count: usize, content_count: usize) -> String {
    if unknown_count > 0 {
        format!("{unknown_count}U")
    } else if content_count > 0 {
        "K".to_string()
    } else {
        "-".to_string()
    }
}
