use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashSet;

use crate::nlp::{JapaneseTokenizer, TokenInfo};
use crate::srt::SubtitleSentence;

pub const DEFAULT_WINDOW_MS: u64 = 10_000;
pub const WINDOW_STEP_MS: u64 = 5_000;
pub const MIN_WINDOW_MS: u64 = 5_000;
pub const MAX_WINDOW_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueFocus {
    Lines,
    Words,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordStatus {
    Unknown,
    Known,
    Mined,
    Ignored,
}

impl WordStatus {
    pub fn sort_rank(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::Known => 1,
            Self::Mined => 2,
            Self::Ignored => 3,
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Unknown => "[U]",
            Self::Known => "[K]",
            Self::Mined => "[M]",
            Self::Ignored => "[I]",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueWord {
    pub surface: String,
    pub lemma: String,
    pub reading: String,
    pub is_content_word: bool,
    pub status: WordStatus,
}

#[derive(Debug, Clone)]
pub struct WindowLine {
    pub sub_index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub offset_ms: i64,
    pub text: String,
    pub actor: Option<String>,
    pub unknown_count: usize,
    pub content_count: usize,
    pub words: Vec<QueueWord>,
    pub all_tokens: Vec<QueueWord>,
}

impl WindowLine {
    pub fn visible_words(&self, show_all_tokens: bool) -> &[QueueWord] {
        if show_all_tokens {
            &self.all_tokens
        } else {
            &self.words
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueAction {
    Continue,
    Mine { sub_index: usize, word: String },
    PlayAudio { start_ms: u64, end_ms: u64 },
    RemoveCurrent,
    NextEntry,
    PrevEntry,
    Quit,
}

#[derive(Debug, Clone)]
pub struct QueueViewMeta {
    pub entry_idx: usize,
    pub total_entries: usize,
    pub title: String,
    pub file_name: String,
    pub timestamp_ms: u64,
    pub has_subtitle: bool,
    pub banner: Option<String>,
}

#[derive(Debug, Clone)]
pub struct QueueCursor {
    pub window_ms: u64,
    pub selected_sub_index: Option<usize>,
    pub selected_word: Option<String>,
    pub focus: QueueFocus,
    pub show_all_tokens: bool,
}

impl Default for QueueCursor {
    fn default() -> Self {
        Self {
            window_ms: DEFAULT_WINDOW_MS,
            selected_sub_index: None,
            selected_word: None,
            focus: QueueFocus::Lines,
            show_all_tokens: false,
        }
    }
}

pub struct WordFilterContext<'a> {
    pub known: &'a HashSet<String>,
    pub ignored: &'a HashSet<String>,
    pub mined: &'a HashSet<String>,
}

pub struct QueueBrowserState {
    pub meta: QueueViewMeta,
    pub lines: Vec<WindowLine>,
    pub window_ms: u64,
    pub line_idx: usize,
    pub line_scroll: usize,
    pub word_idx: usize,
    pub word_scroll: usize,
    pub focus: QueueFocus,
    pub show_all_tokens: bool,
    pub status_note: Option<String>,
}

impl QueueBrowserState {
    pub fn build_with_cursor(
        meta: QueueViewMeta,
        subs: &[SubtitleSentence],
        tokenizer: &JapaneseTokenizer,
        filters: &WordFilterContext<'_>,
        resume: &QueueCursor,
    ) -> Self {
        let mut state = Self {
            meta,
            lines: Vec::new(),
            window_ms: resume.window_ms.clamp(MIN_WINDOW_MS, MAX_WINDOW_MS),
            line_idx: 0,
            line_scroll: 0,
            word_idx: 0,
            word_scroll: 0,
            focus: resume.focus,
            show_all_tokens: resume.show_all_tokens,
            status_note: None,
        };
        state.refresh_lines(subs, tokenizer, filters, resume.selected_sub_index);
        state.restore_selection(resume.selected_sub_index, resume.selected_word.as_deref());
        state
    }

    pub fn to_cursor(&self) -> QueueCursor {
        let selected_sub_index = self.current_line().map(|l| l.sub_index);
        let selected_word = self.current_word().map(|w| w.lemma.clone());
        QueueCursor {
            window_ms: self.window_ms,
            selected_sub_index,
            selected_word,
            focus: self.focus,
            show_all_tokens: self.show_all_tokens,
        }
    }

    pub fn refresh_lines(
        &mut self,
        subs: &[SubtitleSentence],
        tokenizer: &JapaneseTokenizer,
        filters: &WordFilterContext<'_>,
        preferred_sub: Option<usize>,
    ) {
        self.lines = filter_window_lines(subs, self.meta.timestamp_ms, self.window_ms);
        for line in &mut self.lines {
            let Some(cue) = subs.get(line.sub_index) else {
                continue;
            };
            let tokens = tokenizer.tokenize_cue(cue).unwrap_or_default();
            let (words, all_tokens, unknown_count, content_count) =
                build_word_lists(&tokens, filters);
            line.words = words;
            line.all_tokens = all_tokens;
            line.unknown_count = unknown_count;
            line.content_count = content_count;
        }
        self.restore_selection(preferred_sub, None);
    }

    fn restore_selection(&mut self, preferred_sub: Option<usize>, preferred_word: Option<&str>) {
        if self.lines.is_empty() {
            self.line_idx = 0;
            self.word_idx = 0;
            self.line_scroll = 0;
            self.word_scroll = 0;
            return;
        }
        let target_idx = preferred_sub
            .and_then(|sub_i| self.lines.iter().position(|l| l.sub_index == sub_i))
            .unwrap_or_else(|| pick_initial_line(&self.lines));
        self.line_idx = target_idx;
        let words = self.current_words();
        self.word_idx = preferred_word
            .and_then(|w| words.iter().position(|item| item.lemma == w))
            .unwrap_or(0)
            .min(words.len().saturating_sub(1));
    }

    pub fn current_line(&self) -> Option<&WindowLine> {
        self.lines.get(self.line_idx)
    }

    pub fn current_words(&self) -> &[QueueWord] {
        self.current_line()
            .map(|l| l.visible_words(self.show_all_tokens))
            .unwrap_or(&[])
    }

    pub fn current_word(&self) -> Option<&QueueWord> {
        self.current_words().get(self.word_idx)
    }

    pub fn adjust_window(&mut self, expand: bool) -> bool {
        let next = if expand {
            (self.window_ms + WINDOW_STEP_MS).min(MAX_WINDOW_MS)
        } else {
            self.window_ms
                .saturating_sub(WINDOW_STEP_MS)
                .max(MIN_WINDOW_MS)
        };
        if next == self.window_ms {
            return false;
        }
        self.window_ms = next;
        self.status_note = Some(format!("Window set to ±{}s", self.window_ms / 1000));
        true
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> QueueAction {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return QueueAction::Quit;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => QueueAction::Quit,
            KeyCode::Char('d') => QueueAction::RemoveCurrent,
            KeyCode::Char('n') | KeyCode::Char(']') => QueueAction::NextEntry,
            KeyCode::Char('p') | KeyCode::Char('[') => QueueAction::PrevEntry,
            KeyCode::Tab => self.toggle_focus(),
            KeyCode::Char('t') => self.toggle_all_tokens(),
            KeyCode::Char(' ') => self.play_selected_audio(),
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
            KeyCode::Left | KeyCode::Char('h') => {
                self.focus = QueueFocus::Lines;
                QueueAction::Continue
            }
            KeyCode::Right | KeyCode::Char('l') => {
                if !self.current_words().is_empty() {
                    self.focus = QueueFocus::Words;
                }
                QueueAction::Continue
            }
            KeyCode::Enter | KeyCode::Char('m') => self.activate_selection(),
            _ => QueueAction::Continue,
        }
    }

    fn toggle_focus(&mut self) -> QueueAction {
        self.focus = match self.focus {
            QueueFocus::Lines if !self.current_words().is_empty() => QueueFocus::Words,
            _ => QueueFocus::Lines,
        };
        QueueAction::Continue
    }

    fn toggle_all_tokens(&mut self) -> QueueAction {
        self.show_all_tokens = !self.show_all_tokens;
        let len = self.current_words().len();
        self.word_idx = self.word_idx.min(len.saturating_sub(1));
        self.word_scroll = 0;
        let label = if self.show_all_tokens {
            "Showing all tokens (including interjections/particles)"
        } else {
            "Showing content words only"
        };
        self.status_note = Some(label.to_string());
        QueueAction::Continue
    }

    fn play_selected_audio(&mut self) -> QueueAction {
        let Some((start_ms, end_ms, offset_ms)) = self
            .current_line()
            .map(|l| (l.start_ms, l.end_ms, l.offset_ms))
        else {
            return QueueAction::Continue;
        };
        self.status_note = Some(format!(
            "Playing {} ({})",
            crate::ui::helpers::format_timestamp(start_ms),
            format_offset(offset_ms)
        ));
        QueueAction::PlayAudio { start_ms, end_ms }
    }

    fn move_cursor(&mut self, delta: isize) -> QueueAction {
        match self.focus {
            QueueFocus::Lines if !self.lines.is_empty() => {
                let next = (self.line_idx as isize + delta)
                    .clamp(0, self.lines.len().saturating_sub(1) as isize)
                    as usize;
                if next != self.line_idx {
                    self.line_idx = next;
                    self.word_idx = 0;
                    self.word_scroll = 0;
                }
            }
            QueueFocus::Words => {
                let len = self.current_words().len();
                if len > 0 {
                    self.word_idx = (self.word_idx as isize + delta)
                        .clamp(0, len.saturating_sub(1) as isize)
                        as usize;
                }
            }
            QueueFocus::Lines => {}
        }
        QueueAction::Continue
    }

    fn activate_selection(&mut self) -> QueueAction {
        let Some(line) = self.current_line() else {
            return QueueAction::Continue;
        };
        let sub_index = line.sub_index;
        if self.focus == QueueFocus::Lines && !self.current_words().is_empty() {
            self.focus = QueueFocus::Words;
            return QueueAction::Continue;
        }
        let Some(word) = self.current_word() else {
            self.status_note = Some("No tokens on this line. Press t or pick another line.".into());
            return QueueAction::Continue;
        };
        QueueAction::Mine {
            sub_index,
            word: word.lemma.clone(),
        }
    }

    pub fn sync_scroll(&mut self, line_height: usize, word_height: usize) {
        self.line_scroll = adjust_scroll(self.line_idx, self.line_scroll, line_height.max(1));
        self.word_scroll = adjust_scroll(self.word_idx, self.word_scroll, word_height.max(1));
    }
}

fn adjust_scroll(idx: usize, scroll: usize, visible: usize) -> usize {
    if idx < scroll {
        idx
    } else if idx >= scroll + visible {
        idx + 1 - visible
    } else {
        scroll
    }
}

pub fn cue_offset_ms(start_ms: u64, end_ms: u64, ts_ms: u64) -> i64 {
    if ts_ms >= start_ms && ts_ms <= end_ms {
        0
    } else if end_ms < ts_ms {
        end_ms as i64 - ts_ms as i64
    } else {
        start_ms as i64 - ts_ms as i64
    }
}

pub fn format_offset(offset_ms: i64) -> String {
    if offset_ms == 0 {
        return "NOW".to_string();
    }
    let sign = if offset_ms < 0 { "-" } else { "+" };
    let abs = offset_ms.unsigned_abs();
    let secs = abs / 1000;
    let tenths = (abs % 1000) / 100;
    format!("{sign}{secs}.{tenths}s")
}

pub fn filter_window_lines(
    subs: &[SubtitleSentence],
    ts_ms: u64,
    window_ms: u64,
) -> Vec<WindowLine> {
    let low = ts_ms.saturating_sub(window_ms);
    let high = ts_ms.saturating_add(window_ms);
    subs.iter()
        .enumerate()
        .filter(|(_, s)| s.end_ms >= low && s.start_ms <= high)
        .map(|(sub_index, s)| WindowLine {
            sub_index,
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            offset_ms: cue_offset_ms(s.start_ms, s.end_ms, ts_ms),
            text: s.text.clone(),
            actor: s.actor.clone(),
            unknown_count: 0,
            content_count: 0,
            words: Vec::new(),
            all_tokens: Vec::new(),
        })
        .collect()
}

pub fn pick_initial_line(lines: &[WindowLine]) -> usize {
    if let Some(pos) = lines.iter().position(|l| l.offset_ms == 0) {
        return pos;
    }
    if let Some((pos, _)) = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.offset_ms < 0)
        .max_by_key(|(_, l)| l.offset_ms)
    {
        return pos;
    }
    0
}

fn word_status(lemma: &str, filters: &WordFilterContext<'_>) -> WordStatus {
    if filters.mined.contains(lemma) {
        WordStatus::Mined
    } else if filters.ignored.contains(lemma) {
        WordStatus::Ignored
    } else if filters.known.contains(lemma) {
        WordStatus::Known
    } else {
        WordStatus::Unknown
    }
}

fn build_word_lists(
    tokens: &[TokenInfo],
    filters: &WordFilterContext<'_>,
) -> (Vec<QueueWord>, Vec<QueueWord>, usize, usize) {
    let mut content = Vec::new();
    let mut extras = Vec::new();
    let mut seen_content = HashSet::new();
    let mut seen_extra = HashSet::new();
    let mut unknown_count = 0;

    for token in tokens {
        let lemma = token.dictionary_form.trim();
        if lemma.is_empty() {
            continue;
        }
        let status = word_status(lemma, filters);
        let item = QueueWord {
            surface: token.surface.clone(),
            lemma: lemma.to_string(),
            reading: token.reading.clone(),
            is_content_word: token.is_content_word,
            status,
        };
        if token.is_content_word {
            if seen_content.insert(item.lemma.clone()) {
                if status == WordStatus::Unknown {
                    unknown_count += 1;
                }
                content.push(item);
            }
        } else if seen_extra.insert(item.lemma.clone()) {
            extras.push(item);
        }
    }

    content.sort_by_key(|w| w.status.sort_rank());
    let content_count = content.len();
    let mut all_tokens = content.clone();
    all_tokens.extend(extras);
    (content, all_tokens, unknown_count, content_count)
}
