use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::theme::Theme;
use crate::domain::{DraftEditableFields, TranslationField};
use crate::ui::kit::centered_rect;

#[derive(Debug, Clone)]
pub struct CardEditorState {
    pub active_idx: usize,
    pub values: [String; 5],
    pub baseline: [String; 5],
    /// Cursor position expressed as a grapheme cluster index in the active field.
    pub cursor_grapheme: usize,
}

impl CardEditorState {
    pub fn new(current: DraftEditableFields, baseline: DraftEditableFields) -> Self {
        let values = [
            current.definition,
            current.english_natural,
            current.english_literal,
            current.kannada_natural,
            current.kannada_literal,
        ];
        let base = [
            baseline.definition,
            baseline.english_natural,
            baseline.english_literal,
            baseline.kannada_natural,
            baseline.kannada_literal,
        ];
        let cursor_grapheme = values[0].graphemes(true).count();
        Self {
            active_idx: 0,
            values,
            baseline: base,
            cursor_grapheme,
        }
    }

    #[cfg(test)]
    pub fn active_field(&self) -> TranslationField {
        TranslationField::ALL[self.active_idx]
    }

    pub fn is_modified(&self, idx: usize) -> bool {
        self.values[idx] != self.baseline[idx]
    }

    pub fn to_editable_fields(&self) -> DraftEditableFields {
        DraftEditableFields {
            definition: self.values[0].clone(),
            english_natural: self.values[1].clone(),
            english_literal: self.values[2].clone(),
            kannada_natural: self.values[3].clone(),
            kannada_literal: self.values[4].clone(),
        }
    }

    fn grapheme_byte_offset(text: &str, grapheme_idx: usize) -> usize {
        text.grapheme_indices(true)
            .nth(grapheme_idx)
            .map(|(i, _)| i)
            .unwrap_or(text.len())
    }

    fn active_len(&self) -> usize {
        self.values[self.active_idx].graphemes(true).count()
    }

    pub fn next_field(&mut self) {
        self.active_idx = (self.active_idx + 1) % self.values.len();
        self.cursor_grapheme = self.active_len();
    }

    pub fn prev_field(&mut self) {
        let len = self.values.len();
        self.active_idx = (self.active_idx + len - 1) % len;
        self.cursor_grapheme = self.active_len();
    }

    pub fn insert_str(&mut self, inserted: &str) {
        let normalized = inserted.replace("\r\n", "\n").replace('\r', "\n");
        let text = &mut self.values[self.active_idx];
        let byte_pos = Self::grapheme_byte_offset(text, self.cursor_grapheme);
        text.insert_str(byte_pos, &normalized);
        self.cursor_grapheme += normalized.graphemes(true).count();
    }

    pub fn insert_char(&mut self, ch: char) {
        let mut buf = [0u8; 4];
        self.insert_str(ch.encode_utf8(&mut buf));
    }

    pub fn backspace(&mut self) {
        if self.cursor_grapheme == 0 {
            return;
        }
        let text = &mut self.values[self.active_idx];
        let start = Self::grapheme_byte_offset(text, self.cursor_grapheme - 1);
        let end = Self::grapheme_byte_offset(text, self.cursor_grapheme);
        text.replace_range(start..end, "");
        self.cursor_grapheme -= 1;
    }

    pub fn delete_forward(&mut self) {
        let len = self.active_len();
        if self.cursor_grapheme >= len {
            return;
        }
        let text = &mut self.values[self.active_idx];
        let start = Self::grapheme_byte_offset(text, self.cursor_grapheme);
        let end = Self::grapheme_byte_offset(text, self.cursor_grapheme + 1);
        text.replace_range(start..end, "");
    }

    pub fn move_left(&mut self) {
        self.cursor_grapheme = self.cursor_grapheme.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        self.cursor_grapheme = (self.cursor_grapheme + 1).min(self.active_len());
    }

    pub fn move_home(&mut self) {
        self.cursor_grapheme = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor_grapheme = self.active_len();
    }

    pub fn reset_active_field(&mut self) {
        self.values[self.active_idx] = self.baseline[self.active_idx].clone();
        self.cursor_grapheme = self.active_len();
    }
}

pub enum EditorOutcome {
    Continue,
    Apply(DraftEditableFields),
    Cancel,
}

pub fn handle_editor_key(
    state: &mut CardEditorState,
    code: KeyCode,
    modifiers: KeyModifiers,
) -> EditorOutcome {
    if modifiers.contains(KeyModifiers::CONTROL) {
        return match code {
            KeyCode::Char('s') | KeyCode::Char('S') => {
                EditorOutcome::Apply(state.to_editable_fields())
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                state.reset_active_field();
                EditorOutcome::Continue
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                state.move_home();
                EditorOutcome::Continue
            }
            KeyCode::Char('e') | KeyCode::Char('E') => {
                state.move_end();
                EditorOutcome::Continue
            }
            _ => EditorOutcome::Continue,
        };
    }

    match code {
        KeyCode::Esc => EditorOutcome::Cancel,
        KeyCode::Tab => {
            state.next_field();
            EditorOutcome::Continue
        }
        KeyCode::BackTab => {
            state.prev_field();
            EditorOutcome::Continue
        }
        KeyCode::Left => {
            state.move_left();
            EditorOutcome::Continue
        }
        KeyCode::Right => {
            state.move_right();
            EditorOutcome::Continue
        }
        KeyCode::Home => {
            state.move_home();
            EditorOutcome::Continue
        }
        KeyCode::End => {
            state.move_end();
            EditorOutcome::Continue
        }
        KeyCode::Backspace => {
            state.backspace();
            EditorOutcome::Continue
        }
        KeyCode::Delete => {
            state.delete_forward();
            EditorOutcome::Continue
        }
        KeyCode::Enter => {
            state.insert_char('\n');
            EditorOutcome::Continue
        }
        KeyCode::Char(c) => {
            state.insert_char(c);
            EditorOutcome::Continue
        }
        _ => EditorOutcome::Continue,
    }
}

fn split_at_cursor(text: &str, cursor_grapheme: usize) -> (String, String) {
    let mut before = String::new();
    let mut after = String::new();
    for (idx, g) in text.graphemes(true).enumerate() {
        if idx < cursor_grapheme {
            before.push_str(g);
        } else {
            after.push_str(g);
        }
    }
    (before, after)
}

pub fn render_card_editor(
    f: &mut Frame<'_>,
    area: Rect,
    target_word: &str,
    sentence: &str,
    state: &CardEditorState,
) {
    let height = area.height.saturating_sub(2).clamp(12, 32);
    let popup = centered_rect(area, 88, 96, height);
    f.render_widget(Clear, popup);

    let outer = Block::default()
        .title(format!(" Edit card · {target_word} "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::BORDER_FOCUSED))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = outer.inner(popup);
    f.render_widget(outer, popup);

    let mut constraints = vec![Constraint::Length(3)];
    for idx in 0..state.values.len() {
        let h = if idx == 0 { 4 } else { 3 };
        constraints.push(Constraint::Length(h));
    }
    constraints.push(Constraint::Min(0));
    constraints.push(Constraint::Length(2));

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);

    let sent_block = Paragraph::new(vec![
        Line::styled(
            "Japanese sentence (read-only)",
            Style::default().fg(Theme::SUBTEXT),
        ),
        Line::styled(
            sentence,
            Style::default()
                .fg(Theme::TEXT)
                .add_modifier(Modifier::BOLD),
        ),
    ])
    .wrap(Wrap { trim: false });
    f.render_widget(sent_block, rows[0]);

    for (idx, field) in TranslationField::ALL.iter().enumerate() {
        let is_active = idx == state.active_idx;
        let mod_mark = if state.is_modified(idx) {
            " [edited]"
        } else {
            ""
        };
        let title = format!(" {}{mod_mark} ", field.label());
        let border_color = if is_active {
            Theme::PINK
        } else {
            Theme::BORDER
        };
        let display_line = if is_active {
            let (before, after) = split_at_cursor(&state.values[idx], state.cursor_grapheme);
            Line::from(vec![
                Span::styled(before, Style::default().fg(Theme::TEXT)),
                Span::styled(
                    "|",
                    Style::default()
                        .fg(Theme::CYAN)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(after, Style::default().fg(Theme::TEXT)),
            ])
        } else if state.values[idx].trim().is_empty() {
            Line::styled("(empty)", Style::default().fg(Theme::MUTED))
        } else {
            Line::styled(
                state.values[idx].replace('\n', " / "),
                Style::default().fg(Theme::TEXT),
            )
        };
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border_color))
            .style(Style::default().bg(Theme::BG));
        f.render_widget(
            Paragraph::new(display_line)
                .block(block)
                .wrap(Wrap { trim: false }),
            rows[idx + 1],
        );
    }

    let footer_idx = rows.len() - 1;
    let width = inner.width as usize;
    let hint = if width < 68 {
        "Tab Field  Ctrl+S Apply  Ctrl+R Reset  Esc Cancel"
    } else {
        "Tab/Shift+Tab Field   Ctrl+S Apply   Ctrl+R Reset field   Esc Cancel   Paste supported"
    };
    let footer_width = UnicodeWidthStr::width(hint).min(width);
    let _ = footer_width;
    f.render_widget(
        Paragraph::new(Line::styled(hint, Style::default().fg(Theme::SUBTEXT)))
            .alignment(ratatui::layout::Alignment::Center),
        rows[footer_idx],
    );
}
