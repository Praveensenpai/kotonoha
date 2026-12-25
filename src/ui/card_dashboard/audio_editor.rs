use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use super::theme::Theme;
use crate::config::AudioEditorSettings;
use crate::domain::AudioBoundaries;
use crate::ui::kit::centered_rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBoundaryFocus {
    Start,
    End,
}

#[derive(Debug, Clone)]
pub struct AudioEditorState {
    pub working: AudioBoundaries,
    pub focus: AudioBoundaryFocus,
    pub step_ms: u64,
    pub large_step_ms: u64,
    pub min_duration_ms: u64,
    pub status_msg: Option<String>,
    pub previewing: bool,
}

impl AudioEditorState {
    pub fn new(current: AudioBoundaries, cfg: &AudioEditorSettings) -> Self {
        Self {
            working: current,
            focus: AudioBoundaryFocus::Start,
            step_ms: cfg.effective_step_ms(),
            large_step_ms: cfg.effective_large_step_ms(),
            min_duration_ms: cfg.effective_min_duration_ms(),
            status_msg: None,
            previewing: false,
        }
    }

    pub fn adjust(&mut self, negative: bool, large: bool) {
        let mag = if large {
            self.large_step_ms
        } else {
            self.step_ms
        } as i64;
        let delta = if negative { -mag } else { mag };
        match self.focus {
            AudioBoundaryFocus::Start => self.working.adjust_start(delta, self.min_duration_ms),
            AudioBoundaryFocus::End => self.working.adjust_end(delta, self.min_duration_ms),
        }
        self.status_msg = None;
    }

    pub fn toggle_focus(&mut self) {
        self.focus = match self.focus {
            AudioBoundaryFocus::Start => AudioBoundaryFocus::End,
            AudioBoundaryFocus::End => AudioBoundaryFocus::Start,
        };
    }

    pub fn reset(&mut self) {
        self.working.reset();
        self.status_msg = Some("Restored default boundaries.".to_string());
    }
}

pub enum AudioEditorOutcome {
    Continue,
    Preview(AudioBoundaries),
    Apply(AudioBoundaries),
    Cancel,
}

pub fn handle_audio_editor_key(
    state: &mut AudioEditorState,
    code: KeyCode,
    modifiers: KeyModifiers,
) -> AudioEditorOutcome {
    let shift = modifiers.contains(KeyModifiers::SHIFT);
    match code {
        KeyCode::Esc => AudioEditorOutcome::Cancel,
        KeyCode::Tab | KeyCode::BackTab => {
            state.toggle_focus();
            AudioEditorOutcome::Continue
        }
        KeyCode::Left => {
            state.adjust(true, shift);
            AudioEditorOutcome::Continue
        }
        KeyCode::Right => {
            state.adjust(false, shift);
            AudioEditorOutcome::Continue
        }
        KeyCode::Char(' ') => AudioEditorOutcome::Preview(state.working.clone()),
        KeyCode::Char('r') | KeyCode::Char('R') => {
            state.reset();
            AudioEditorOutcome::Continue
        }
        KeyCode::Enter => AudioEditorOutcome::Apply(state.working.clone()),
        _ => AudioEditorOutcome::Continue,
    }
}

pub fn format_ms_precise(ms: u64) -> String {
    let total_secs = ms / 1000;
    let millis = ms % 1000;
    let mins = (total_secs / 60) % 60;
    let hours = total_secs / 3600;
    let secs = total_secs % 60;
    format!("{hours:02}:{mins:02}:{secs:02}.{millis:03}")
}

fn format_offset_ms(offset: i64) -> String {
    if offset >= 0 {
        format!("+{offset} ms")
    } else {
        format!("{offset} ms")
    }
}

fn build_timeline_bar(bounds: &AudioBoundaries, width: usize) -> String {
    let bar_w = width.saturating_sub(6).clamp(12, 56);
    let view_start = bounds
        .default_start_ms
        .min(bounds.start_ms)
        .saturating_sub(if bounds.is_sentence_only { 0 } else { 1000 });
    let view_end = bounds
        .media_duration_ms
        .unwrap_or_else(|| {
            bounds
                .default_end_ms
                .max(bounds.end_ms)
                .saturating_add(1000)
        })
        .max(view_start + 1);
    let span = (view_end - view_start) as f64;
    let s_pos = (((bounds.start_ms.saturating_sub(view_start)) as f64 / span) * bar_w as f64)
        .round() as usize;
    let e_pos = (((bounds.end_ms.saturating_sub(view_start)) as f64 / span) * bar_w as f64).round()
        as usize;
    let s_pos = s_pos.min(bar_w.saturating_sub(1));
    let e_pos = e_pos.clamp(s_pos + 1, bar_w);

    let mut out = String::with_capacity(bar_w + 4);
    for i in 0..bar_w {
        if i == s_pos || i == e_pos.saturating_sub(1) {
            out.push('|');
        } else if i > s_pos && i < e_pos {
            out.push('=');
        } else {
            out.push('-');
        }
    }
    out
}

pub fn render_audio_editor(
    f: &mut Frame<'_>,
    area: Rect,
    target_word: &str,
    sentence: &str,
    state: &AudioEditorState,
) {
    let height = area.height.saturating_sub(2).clamp(12, 18);
    let popup = centered_rect(area, 80, 82, height);
    f.render_widget(Clear, popup);

    let block = Block::default()
        .title(format!(" Audio editor · {target_word} "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::BORDER_FOCUSED))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(inner);

    f.render_widget(
        Paragraph::new(Line::styled(
            sentence,
            Style::default()
                .fg(Theme::TEXT)
                .add_modifier(Modifier::BOLD),
        ))
        .wrap(Wrap { trim: false }),
        rows[0],
    );

    let start_style = if state.focus == AudioBoundaryFocus::Start {
        Style::default()
            .fg(Theme::PINK)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Theme::TEXT)
    };
    let end_style = if state.focus == AudioBoundaryFocus::End {
        Style::default()
            .fg(Theme::PINK)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Theme::TEXT)
    };
    let start_mark = if state.focus == AudioBoundaryFocus::Start {
        ">"
    } else {
        " "
    };
    let end_mark = if state.focus == AudioBoundaryFocus::End {
        ">"
    } else {
        " "
    };

    let metrics = vec![
        Line::from(vec![
            Span::styled(format!("{start_mark} Start      "), start_style),
            Span::styled(format_ms_precise(state.working.start_ms), start_style),
            Span::styled(
                format!("   ({})", format_offset_ms(state.working.start_offset_ms())),
                Style::default().fg(Theme::SUBTEXT),
            ),
        ]),
        Line::from(vec![
            Span::styled(format!("{end_mark} End        "), end_style),
            Span::styled(format_ms_precise(state.working.end_ms), end_style),
            Span::styled(
                format!("   ({})", format_offset_ms(state.working.end_offset_ms())),
                Style::default().fg(Theme::SUBTEXT),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Duration   ", Style::default().fg(Theme::CYAN)),
            Span::styled(
                format!("{:.3} seconds", state.working.duration_ms() as f64 / 1000.0),
                Style::default()
                    .fg(Theme::CYAN)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
    ];
    f.render_widget(Paragraph::new(metrics), rows[1]);

    let bar = build_timeline_bar(&state.working, inner.width as usize);
    f.render_widget(
        Paragraph::new(Line::styled(bar, Style::default().fg(Theme::GREEN)))
            .alignment(Alignment::Center),
        rows[2],
    );

    let source_note = if state.working.is_sentence_only {
        "Sentence-only audio clip (trimmed within downloaded clip bounds)."
    } else {
        "Source video/bundle audio (original files are never modified)."
    };
    let status_text = if state.previewing {
        "Playing adjusted preview..."
    } else if let Some(ref msg) = state.status_msg {
        msg.as_str()
    } else {
        source_note
    };
    f.render_widget(
        Paragraph::new(Line::styled(
            status_text,
            Style::default().fg(Theme::SUBTEXT),
        )),
        rows[3],
    );

    f.render_widget(
        Paragraph::new(Line::styled(
            "←/→ ±100ms  Shift+←/→ ±500ms  Tab Boundary  Space Preview  R Reset  Enter Apply  Esc Cancel",
            Style::default().fg(Theme::SUBTEXT),
        ))
        .alignment(Alignment::Center),
        rows[5],
    );
}
