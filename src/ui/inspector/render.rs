use ratatui::{
    layout::{Constraint, Direction, Layout, Position, Rect},
    style::{Color, Modifier, Style as TuiStyle},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame,
};
use std::time::Instant;

use super::InspectorState;
use crate::ui::format_timestamp;
use crate::ui::helpers::visual_width;

pub(super) fn draw_inspector_frame(
    frame: &mut Frame<'_>,
    rows: &[(&crate::srt::SubtitleSentence, Line<'static>)],
    visible: &[usize],
    state: &InspectorState,
    has_video: bool,
) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(3),
            Constraint::Length(3),
        ])
        .split(frame.area());
    render_inspector_header(
        frame,
        layout[0],
        rows.len(),
        visible.len(),
        &state.filter,
        has_video,
    );
    render_inspector_list(frame, layout[1], rows, visible, state);
    render_inspector_footer(frame, layout[2], rows, state, has_video);
}

fn bold_fg(color: Color) -> TuiStyle {
    TuiStyle::default().fg(color).add_modifier(Modifier::BOLD)
}

fn render_inspector_header(
    frame: &mut Frame<'_>,
    area: Rect,
    total: usize,
    matches: usize,
    filter: &str,
    has_video: bool,
) {
    let media = if has_video {
        "audio ready"
    } else {
        "audio unavailable — matching video not found"
    };
    let search = if filter.is_empty() {
        "type to filter…"
    } else {
        filter
    };
    let search_color = if filter.is_empty() {
        Color::DarkGray
    } else {
        Color::White
    };
    let suffix = if matches == 1 { "" } else { "es" };
    let lines = vec![
        Line::from(vec![
            Span::styled(" KOTONOHA ", bold_fg(Color::Black).bg(Color::Cyan)),
            Span::styled(
                format!("  Subtitle Inspector   {total} lines"),
                bold_fg(Color::White),
            ),
            Span::styled(
                format!("   • {media}"),
                TuiStyle::default().fg(Color::DarkGray),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Search  ", bold_fg(Color::Cyan)),
            Span::styled(format!("{search}▌"), TuiStyle::default().fg(search_color)),
            Span::styled(
                format!("   {matches} match{suffix}"),
                TuiStyle::default().fg(Color::DarkGray),
            ),
        ]),
    ];
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(TuiStyle::default().fg(Color::DarkGray));
    frame.render_widget(Paragraph::new(lines).block(block), area);
    frame.set_cursor_position(Position::new(
        area.x + 10 + visual_width(search) as u16,
        area.y + 2,
    ));
}

fn format_list_item(row: &Line<'static>, is_selected: bool, is_playing: bool) -> ListItem<'static> {
    let mut line = row.clone();
    if is_selected {
        let marker = if is_playing { "▶ " } else { "› " };
        line.spans[0] = Span::styled(marker, bold_fg(Color::Black));
    } else if is_playing {
        line.spans[0] = Span::styled("♫ ", bold_fg(Color::Magenta));
    }
    let style = if is_selected {
        TuiStyle::default().bg(Color::Cyan).fg(Color::Black)
    } else if is_playing {
        TuiStyle::default().bg(Color::DarkGray)
    } else {
        TuiStyle::default()
    };
    ListItem::new(line).style(style)
}

fn render_inspector_list(
    frame: &mut Frame<'_>,
    area: Rect,
    rows: &[(&crate::srt::SubtitleSentence, Line<'static>)],
    visible: &[usize],
    state: &InspectorState,
) {
    let height = area.height.saturating_sub(2) as usize;
    let offset = state.selected.saturating_sub(height.saturating_sub(1));
    let current = if visible.is_empty() {
        0
    } else {
        state.selected + 1
    };
    let items: Vec<ListItem> = visible
        .iter()
        .enumerate()
        .skip(offset)
        .take(height)
        .map(|(pos, idx)| {
            format_list_item(
                &rows[*idx].1,
                pos == state.selected,
                state.playing_row == Some(*idx),
            )
        })
        .collect();
    let title = format!(
        " Subtitles  {}/{} matches  •  {}/{} ",
        visible.len(),
        rows.len(),
        current,
        visible.len()
    );
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(TuiStyle::default().fg(Color::DarkGray))
            .title(Span::styled(title, bold_fg(Color::Cyan))),
    );
    frame.render_widget(list, area);
}

fn render_inspector_footer(
    frame: &mut Frame<'_>,
    area: Rect,
    rows: &[(&crate::srt::SubtitleSentence, Line<'static>)],
    state: &InspectorState,
    has_video: bool,
) {
    const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let is_loading = state.loading_until.is_some_and(|u| Instant::now() < u);
    let footer = if is_loading {
        let idx = state.playing_row.expect("loading state has a selected row");
        format!(
            "{} Loading audio  [{}]  {}",
            SPINNER[state.spinner_index % SPINNER.len()],
            format_timestamp(rows[idx].0.start_ms),
            rows[idx].0.text
        )
    } else if let Some(idx) = state.playing_row {
        format!(
            "♫  Playing  [{}]  {}",
            format_timestamp(rows[idx].0.start_ms),
            rows[idx].0.text
        )
    } else if state.audio_error {
        "Audio player could not be started. Install mpv or ffplay.".to_string()
    } else if has_video {
        "Select a line, then press Space, Tab, or Ctrl+P to play it.".to_string()
    } else {
        "Subtitle browsing is available; audio needs a matching video file.".to_string()
    };
    let help = "↑↓ navigate   Space/Tab/Ctrl+P play audio   type to search   Backspace clear   Enter/Esc exit";
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(TuiStyle::default().fg(Color::DarkGray));
    let lines = vec![
        Line::styled(footer, TuiStyle::default().fg(Color::White)),
        Line::styled(help, TuiStyle::default().fg(Color::DarkGray)),
    ];
    frame.render_widget(Paragraph::new(lines).block(block), area);
}
