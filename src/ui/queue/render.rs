use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
    Frame,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::ui::card_dashboard::theme::Theme;
use crate::ui::helpers::format_timestamp;

use super::state::{format_offset, QueueBrowserState, QueueFocus, QueueWord, WordStatus};

const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 14;
const ROW_HIGHLIGHT_BG: Color = Color::Rgb(49, 50, 68);

pub fn render_queue_browser(
    frame: &mut Frame<'_>,
    state: &mut QueueBrowserState,
) -> (usize, usize) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        render_too_small(frame, area);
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

    render_header(frame, chunks[0], state);
    let heights = if !state.meta.has_subtitle {
        render_missing_subtitle(frame, chunks[1], state);
        (1, 1)
    } else {
        render_split_body(frame, chunks[1], state)
    };
    render_footer(frame, chunks[2], state);
    heights
}

fn render_too_small(frame: &mut Frame<'_>, area: Rect) {
    let msg = Paragraph::new(format!(
        "Terminal too small ({}x{}). Resize to at least {}x{}.",
        area.width, area.height, MIN_WIDTH, MIN_HEIGHT
    ))
    .style(Style::default().fg(Theme::YELLOW))
    .alignment(Alignment::Center);
    frame.render_widget(msg, area);
}

fn render_header(frame: &mut Frame<'_>, area: Rect, state: &QueueBrowserState) {
    let meta = &state.meta;
    let title_line = Line::from(vec![
        Span::styled(
            format!(" Queue {}/{} ", meta.entry_idx + 1, meta.total_entries),
            Style::default()
                .fg(Theme::BG)
                .bg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  ", Style::default()),
        Span::styled(
            meta.title.clone(),
            Style::default()
                .fg(Theme::TEXT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  ·  pressed ", Style::default().fg(Theme::SUBTEXT)),
        Span::styled(
            format_timestamp(meta.timestamp_ms),
            Style::default()
                .fg(Theme::CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  ·  window ", Style::default().fg(Theme::SUBTEXT)),
        Span::styled(
            format!("±{}s", state.window_ms / 1000),
            Style::default()
                .fg(Theme::LAVENDER)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::BORDER));
    frame.render_widget(Paragraph::new(title_line).block(block), area);
}

fn render_split_body(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &mut QueueBrowserState,
) -> (usize, usize) {
    let direction = if area.width >= 90 {
        Direction::Horizontal
    } else {
        Direction::Vertical
    };
    let constraints = if direction == Direction::Horizontal {
        [Constraint::Percentage(60), Constraint::Percentage(40)]
    } else {
        [Constraint::Percentage(55), Constraint::Percentage(45)]
    };
    let panes = Layout::default()
        .direction(direction)
        .constraints(constraints)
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
    let border_color = if focused {
        Theme::BORDER_FOCUSED
    } else {
        Theme::BORDER
    };
    let header = format!(
        " Lines near {} ({}) ",
        format_timestamp(state.meta.timestamp_ms),
        state.lines.len()
    );
    let block = Block::default()
        .title(Span::styled(
            header,
            Style::default()
                .fg(if focused { Theme::PINK } else { Theme::SUBTEXT })
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color));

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
            let prefix = if selected { "> " } else { "  " };
            let row_bg = if selected {
                ROW_HIGHLIGHT_BG
            } else {
                Color::Reset
            };
            let dialog = truncate_display_width(&line.text, text_width);
            Line::from(vec![
                Span::styled(
                    prefix,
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
                    pad_display_width(&dialog, text_width),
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
    let border_color = if focused {
        Theme::BORDER_FOCUSED
    } else {
        Theme::BORDER
    };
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
        .title(Span::styled(
            title,
            Style::default()
                .fg(if focused { Theme::PINK } else { Theme::SUBTEXT })
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color));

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
        ROW_HIGHLIGHT_BG
    } else {
        Color::Reset
    };
    let status_color = match word.status {
        WordStatus::Unknown => Theme::YELLOW,
        WordStatus::Known => Theme::SUBTEXT,
        WordStatus::Mined => Theme::GREEN,
        WordStatus::Ignored => Theme::RED,
    };
    let prefix = if selected { "> " } else { "  " };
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
    let text_budget = width.saturating_sub(8).max(8);
    let label = truncate_display_width(
        &format!("{}{}{}", word.surface, lemma_suffix, reading_suffix),
        text_budget,
    );
    let text_color = if word.is_content_word {
        Theme::TEXT
    } else {
        Theme::SUBTEXT
    };
    Line::from(vec![
        Span::styled(
            prefix,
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
            pad_display_width(&label, text_budget),
            Style::default().fg(text_color).bg(row_bg),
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
        .border_style(Style::default().fg(Theme::YELLOW));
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

fn render_footer(frame: &mut Frame<'_>, area: Rect, state: &QueueBrowserState) {
    let banner = state
        .status_note
        .as_deref()
        .or(state.meta.banner.as_deref())
        .unwrap_or("Ready. Select a line and pick any unknown or known word to mine.");
    let banner_color = if state.meta.banner.is_some() && state.status_note.is_none() {
        Theme::GREEN
    } else {
        Theme::CYAN
    };
    let lines = vec![
        Line::from(Span::styled(
            format!(" {banner}"),
            Style::default().fg(banner_color),
        )),
        Line::from(vec![
            hint_key(" j/k"),
            hint_desc(" move  "),
            hint_key("Tab"),
            hint_desc(" pane  "),
            hint_key("Space"),
            hint_desc(" audio  "),
            hint_key("-/+"),
            hint_desc(" window ±5s  "),
            hint_key("t"),
            hint_desc(" all tokens  "),
            hint_key("Enter"),
            hint_desc(" mine  "),
            hint_key("d"),
            hint_desc(" remove  "),
            hint_key("n/p"),
            hint_desc(" queue  "),
            hint_key("q"),
            hint_desc(" quit"),
        ]),
    ];
    frame.render_widget(Paragraph::new(lines), area);
}

fn hint_key(label: &str) -> Span<'static> {
    Span::styled(
        label.to_string(),
        Style::default()
            .fg(Theme::PINK)
            .add_modifier(Modifier::BOLD),
    )
}

fn hint_desc(label: &str) -> Span<'static> {
    Span::styled(label.to_string(), Style::default().fg(Theme::SUBTEXT))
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

pub fn truncate_display_width(text: &str, max_width: usize) -> String {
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

fn pad_display_width(text: &str, width: usize) -> String {
    let used = UnicodeWidthStr::width(text);
    if used >= width {
        return text.to_string();
    }
    format!("{text}{}", " ".repeat(width - used))
}
