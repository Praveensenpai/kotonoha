use crossterm::event::KeyCode;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use super::theme::Theme;
use crate::domain::SentenceExample;
use crate::providers::nadeshiko::rank::OnlineFilter;
use crate::ui::kit::{centered_rect, truncate_width};

#[derive(Debug, Clone)]
pub struct OnlineBrowserState {
    pub query: String,
    pub target_word: String,
    pub target_reading: String,
    pub all_results: Vec<SentenceExample>,
    pub visible_indices: Vec<usize>,
    pub cursor: usize,
    pub filter: OnlineFilter,
    pub has_more: bool,
    pub next_cursor: Option<String>,
    pub estimated_total: Option<u64>,
    pub from_stale_cache: bool,
    pub loading: bool,
    pub status_msg: Option<String>,
    pub error_msg: Option<String>,
    pub previewing: bool,
}

impl OnlineBrowserState {
    pub fn new(target_word: String, target_reading: String, query: String) -> Self {
        Self {
            query,
            target_word,
            target_reading,
            all_results: Vec::new(),
            visible_indices: Vec::new(),
            cursor: 0,
            filter: OnlineFilter::Recommended,
            has_more: false,
            next_cursor: None,
            estimated_total: None,
            from_stale_cache: false,
            loading: true,
            status_msg: Some("Searching Nadeshiko...".to_string()),
            error_msg: None,
            previewing: false,
        }
    }

    pub fn refilter(&mut self) {
        self.visible_indices = self
            .all_results
            .iter()
            .enumerate()
            .filter_map(|(idx, ex)| self.filter.matches(ex).then_some(idx))
            .collect();
        self.cursor = self
            .cursor
            .min(self.visible_indices.len().saturating_sub(1));
    }

    pub fn selected_example(&self) -> Option<&SentenceExample> {
        let idx = *self.visible_indices.get(self.cursor)?;
        self.all_results.get(idx)
    }

    pub fn move_up(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn move_down(&mut self) {
        if self.cursor + 1 < self.visible_indices.len() {
            self.cursor += 1;
        }
    }

    pub fn cycle_filter(&mut self) {
        self.filter = self.filter.next();
        self.cursor = 0;
        self.refilter();
    }
}

pub enum OnlineBrowserOutcome {
    Continue,
    PreviewSelected,
    Select(SentenceExample),
    Mine(SentenceExample),
    LoadMore,
    Close,
}

pub fn handle_online_browser_key(
    state: &mut OnlineBrowserState,
    code: KeyCode,
) -> OnlineBrowserOutcome {
    match code {
        KeyCode::Esc => OnlineBrowserOutcome::Close,
        KeyCode::Up | KeyCode::Char('k') => {
            state.move_up();
            OnlineBrowserOutcome::Continue
        }
        KeyCode::Down | KeyCode::Char('j') => {
            state.move_down();
            OnlineBrowserOutcome::Continue
        }
        KeyCode::Char(' ') => OnlineBrowserOutcome::PreviewSelected,
        KeyCode::Enter => match state.selected_example() {
            Some(ex) => OnlineBrowserOutcome::Select(ex.clone()),
            None => OnlineBrowserOutcome::Continue,
        },
        KeyCode::Char('M') => match state.selected_example() {
            Some(ex) => OnlineBrowserOutcome::Mine(ex.clone()),
            None => OnlineBrowserOutcome::Continue,
        },
        KeyCode::Char('f') | KeyCode::Char('F') => {
            state.cycle_filter();
            OnlineBrowserOutcome::Continue
        }
        KeyCode::Char('l') | KeyCode::Char('L') => {
            if state.has_more && !state.loading {
                OnlineBrowserOutcome::LoadMore
            } else {
                OnlineBrowserOutcome::Continue
            }
        }
        _ => OnlineBrowserOutcome::Continue,
    }
}

pub fn render_online_browser(f: &mut Frame<'_>, area: Rect, state: &OnlineBrowserState) {
    let height = area.height.saturating_sub(2).clamp(12, 34);
    let popup = centered_rect(area, 92, 118, height);
    f.render_widget(Clear, popup);

    let stale_tag = if state.from_stale_cache {
        " [cached offline]"
    } else {
        ""
    };
    let count_label = format!(
        "{}/{} results · Filter: {}{}",
        state.visible_indices.len(),
        state.all_results.len(),
        state.filter.label(),
        stale_tag
    );
    let title = format!(
        " Nadeshiko · {} ({}) · {count_label} ",
        state.target_word, state.target_reading
    );
    let outer = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::BORDER_FOCUSED))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = outer.inner(popup);
    f.render_widget(outer, popup);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(5),
            Constraint::Length(7),
            Constraint::Length(1),
        ])
        .split(inner);

    render_result_list(f, rows[0], state);
    render_selected_detail(f, rows[1], state);

    let footer = if state.previewing {
        "Playing preview...   Space Stop/Replay   Enter Select   Shift+M Mine   F Filter   L Load more   Esc Return"
    } else {
        "↑/↓ Move   Space Preview   Enter Select   Shift+M Mine   F Filter   L Load more   Esc Return"
    };
    f.render_widget(
        Paragraph::new(Line::styled(footer, Style::default().fg(Theme::SUBTEXT)))
            .alignment(Alignment::Center),
        rows[2],
    );
}

fn render_result_list(f: &mut Frame<'_>, area: Rect, state: &OnlineBrowserState) {
    let mut lines = Vec::new();
    if state.loading && state.all_results.is_empty() {
        lines.push(Line::styled(
            " Searching Nadeshiko...",
            Style::default().fg(Theme::CYAN),
        ));
    } else if let Some(ref err) = state.error_msg {
        lines.push(Line::styled(
            format!(" ! {err}"),
            Style::default().fg(Theme::RED),
        ));
    } else if state.visible_indices.is_empty() {
        lines.push(Line::styled(
            format!(
                " No results matching filter '{}'. Press F to cycle filters.",
                state.filter.label()
            ),
            Style::default().fg(Theme::SUBTEXT),
        ));
    } else {
        let max_rows = area.height.saturating_sub(1) as usize;
        let offset = state.cursor.saturating_sub(max_rows.saturating_sub(1));
        let sent_width = area.width.saturating_sub(22) as usize;
        lines.push(Line::styled(
            "  Diff   Score  Sentence",
            Style::default()
                .fg(Theme::SUBTEXT)
                .add_modifier(Modifier::BOLD),
        ));
        for (vis_idx, &all_idx) in state
            .visible_indices
            .iter()
            .enumerate()
            .skip(offset)
            .take(max_rows)
        {
            let Some(ex) = state.all_results.get(all_idx) else {
                continue;
            };
            let selected = vis_idx == state.cursor;
            let prefix = if selected { "> " } else { "  " };
            let diff = ex.difficulty_label();
            let diff_color = match ex.unknown_words.len() {
                1 => Theme::GREEN,
                2 => Theme::YELLOW,
                _ => Theme::RED,
            };
            let row_style = if selected {
                Style::default()
                    .fg(Theme::TEXT)
                    .bg(Theme::BG)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Theme::TEXT)
            };
            lines.push(Line::from(vec![
                Span::styled(prefix, Style::default().fg(Theme::PINK)),
                Span::styled(format!("{diff:<6} "), Style::default().fg(diff_color)),
                Span::styled(
                    format!("{:.2}   ", ex.quality_score),
                    Style::default().fg(Theme::CYAN),
                ),
                Span::styled(truncate_width(&ex.sentence, sent_width), row_style),
            ]));
        }
    }
    f.render_widget(Paragraph::new(lines), area);
}

fn render_selected_detail(f: &mut Frame<'_>, area: Rect, state: &OnlineBrowserState) {
    let block = Block::default()
        .title(" Selected Example ")
        .borders(Borders::TOP)
        .border_style(Style::default().fg(Theme::BORDER));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let Some(ex) = state.selected_example() else {
        let msg = state.status_msg.as_deref().unwrap_or("");
        f.render_widget(
            Paragraph::new(Line::styled(msg, Style::default().fg(Theme::SUBTEXT))),
            inner,
        );
        return;
    };

    let trans = ex
        .translation_en
        .as_deref()
        .unwrap_or("(no English translation provided)");
    let mt_tag = if ex.translation_is_mt { " [MT]" } else { "" };
    let source = match (&ex.source_title, &ex.episode_label) {
        (Some(t), Some(e)) => format!("{t} · {e}"),
        (Some(t), None) => t.clone(),
        (None, Some(e)) => e.clone(),
        (None, None) => "Nadeshiko".to_string(),
    };
    let audio_label = if ex.audio_url.is_some() {
        "Available"
    } else {
        "Missing"
    };
    let img_label = if ex.image_url.is_some() {
        "Available"
    } else {
        "Missing"
    };
    let unknowns = if ex.unknown_words.is_empty() {
        "none".to_string()
    } else {
        ex.unknown_words.join(", ")
    };

    let lines = vec![
        Line::from(vec![
            Span::styled("Translation: ", Style::default().fg(Theme::SUBTEXT)),
            Span::styled(format!("{trans}{mt_tag}"), Style::default().fg(Theme::TEXT)),
        ]),
        Line::from(vec![
            Span::styled("Source:      ", Style::default().fg(Theme::SUBTEXT)),
            Span::styled(source, Style::default().fg(Theme::CYAN)),
        ]),
        Line::from(vec![
            Span::styled("Audio: ", Style::default().fg(Theme::SUBTEXT)),
            Span::styled(audio_label, Style::default().fg(Theme::GREEN)),
            Span::styled("   Screenshot: ", Style::default().fg(Theme::SUBTEXT)),
            Span::styled(img_label, Style::default().fg(Theme::GREEN)),
        ]),
        Line::from(vec![
            Span::styled("Unknowns:    ", Style::default().fg(Theme::SUBTEXT)),
            Span::styled(unknowns, Style::default().fg(Theme::YELLOW)),
        ]),
    ];
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}
