use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    style::{Color, Modifier, Style as TuiStyle},
    text::{Line, Span},
    Terminal,
};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::ui::format_timestamp;

mod render;

pub struct InspectSentencesParams<'a> {
    pub sentences: &'a [crate::srt::SubtitleSentence],
    pub tokenizer: &'a crate::nlp::JapaneseTokenizer,
    pub known_words: &'a std::collections::HashSet<String>,
    pub ignored_words: &'a std::collections::HashSet<String>,
    pub video_path: Option<&'a Path>,
}

fn build_sentence_spans(
    text: &str,
    tokens: &[crate::nlp::TokenInfo],
    known_words: &std::collections::HashSet<String>,
    ignored_words: &std::collections::HashSet<String>,
) -> (Vec<Span<'static>>, bool) {
    let mut unknown_set = std::collections::HashSet::new();
    let mut spans = Vec::new();
    let mut rest = text;
    for token in tokens {
        let is_unknown = token.is_content_word
            && !known_words.contains(&token.dictionary_form)
            && !ignored_words.contains(&token.dictionary_form);
        if is_unknown {
            unknown_set.insert(token.dictionary_form.clone());
        }
        let Some(offset) = rest.find(&token.surface) else {
            continue;
        };
        let (before, after_before) = rest.split_at(offset);
        if !before.is_empty() {
            spans.push(Span::raw(before.to_string()));
        }
        let (surface, after) = after_before.split_at(token.surface.len());
        let span = if is_unknown {
            Span::styled(
                surface.to_string(),
                TuiStyle::default()
                    .fg(Color::LightGreen)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::raw(surface.to_string())
        };
        spans.push(span);
        rest = after;
    }
    if !rest.is_empty() {
        spans.push(Span::raw(rest.to_string()));
    }
    (spans, unknown_set.len() == 1)
}

struct TerminalGuard;
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show);
    }
}

fn kill_and_reap(child: &mut Option<std::process::Child>) {
    if let Some(mut proc) = child.take() {
        let _ = proc.kill();
        let _ = proc.wait();
    }
}

pub fn inspect_sentences(p: InspectSentencesParams<'_>) -> Result<()> {
    let mut rows = Vec::new();
    for s in p.sentences {
        let tokens = p.tokenizer.tokenize_cue(s).unwrap_or_default();
        let (mut spans, is_i1) =
            build_sentence_spans(&s.text, &tokens, p.known_words, p.ignored_words);
        let marker = if is_i1 {
            Span::styled("★", TuiStyle::default().fg(Color::LightGreen))
        } else {
            Span::raw(" ")
        };
        let mut line = vec![
            Span::raw("  "),
            marker,
            Span::raw(" ["),
            Span::styled(
                format_timestamp(s.start_ms),
                TuiStyle::default().fg(Color::Yellow),
            ),
            Span::raw("]  "),
        ];
        line.append(&mut spans);
        rows.push((s, Line::from(line)));
    }
    if rows.is_empty() {
        return Ok(());
    }
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let _guard = TerminalGuard;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    run_inspector(&mut terminal, &rows, p.video_path)
}

struct InspectorState {
    filter: String,
    filter_dirty: bool,
    dirty: bool,
    selected: usize,
    audio_child: Option<std::process::Child>,
    loading_until: Option<Instant>,
    playing_row: Option<usize>,
    audio_error: bool,
    spinner_index: usize,
}

impl Drop for InspectorState {
    fn drop(&mut self) {
        kill_and_reap(&mut self.audio_child);
    }
}

impl InspectorState {
    fn new() -> Self {
        Self {
            filter: String::new(),
            filter_dirty: true,
            dirty: true,
            selected: 0,
            audio_child: None,
            loading_until: None,
            playing_row: None,
            audio_error: false,
            spinner_index: 0,
        }
    }

    fn reap_audio(&mut self) {
        if self
            .audio_child
            .as_mut()
            .is_some_and(|child| child.try_wait().ok().flatten().is_some())
        {
            self.audio_child = None;
            self.playing_row = None;
            self.dirty = true;
        }
        if self
            .loading_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.loading_until = None;
            self.dirty = true;
        }
    }
}

fn handle_inspector_key(
    key: crossterm::event::KeyEvent,
    video_path: Option<&Path>,
    visible: &[usize],
    rows: &[(&crate::srt::SubtitleSentence, Line<'static>)],
    state: &mut InspectorState,
) -> bool {
    let play_requested = matches!(key.code, KeyCode::Tab | KeyCode::Char(' '))
        || (key.code == KeyCode::Char('p') && key.modifiers.contains(event::KeyModifiers::CONTROL));
    if play_requested {
        play_inspector_row(
            video_path,
            visible,
            state.selected,
            rows,
            InspectorPlayback {
                audio_child: &mut state.audio_child,
                playing_row: &mut state.playing_row,
                audio_error: &mut state.audio_error,
                loading_until: &mut state.loading_until,
            },
        );
        return false;
    }
    match key.code {
        KeyCode::Up => {
            state.selected = state.selected.saturating_sub(1);
            state.dirty = true;
        }
        KeyCode::Down if state.selected + 1 < visible.len() => {
            state.selected += 1;
            state.dirty = true;
        }
        KeyCode::Enter => return true,
        KeyCode::Esc if state.filter.is_empty() => return true,
        KeyCode::Esc => {
            state.filter.clear();
            state.filter_dirty = true;
            state.dirty = true;
        }
        KeyCode::Backspace => {
            state.filter.pop();
            state.selected = 0;
            state.filter_dirty = true;
            state.dirty = true;
        }
        KeyCode::Char(c) => {
            state.filter.push(c);
            state.selected = 0;
            state.filter_dirty = true;
            state.dirty = true;
        }
        _ => {}
    }
    false
}

fn run_inspector(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    rows: &[(&crate::srt::SubtitleSentence, Line<'static>)],
    video_path: Option<&Path>,
) -> Result<()> {
    let mut state = InspectorState::new();
    let lower_texts: Vec<String> = rows.iter().map(|(s, _)| s.text.to_lowercase()).collect();
    let mut visible: Vec<usize> = (0..rows.len()).collect();
    loop {
        state.reap_audio();
        if state.filter_dirty {
            let needle = state.filter.to_lowercase();
            visible = lower_texts
                .iter()
                .enumerate()
                .filter_map(|(idx, text)| text.contains(&needle).then_some(idx))
                .collect();
            state.selected = state.selected.min(visible.len().saturating_sub(1));
            state.filter_dirty = false;
            state.dirty = true;
        }
        if state.dirty || state.loading_until.is_some() {
            terminal.draw(|f| {
                render::draw_inspector_frame(f, rows, &visible, &state, video_path.is_some())
            })?;
            state.dirty = false;
        }
        if !event::poll(Duration::from_millis(100))? {
            if state.loading_until.is_some() {
                state.spinner_index = state.spinner_index.wrapping_add(1);
            }
            continue;
        }
        let key = match event::read()? {
            Event::Resize(_, _) => {
                state.dirty = true;
                continue;
            }
            Event::Key(key) if key.kind == KeyEventKind::Press => key,
            _ => continue,
        };

        state.dirty = true;
        if handle_inspector_key(key, video_path, &visible, rows, &mut state) {
            break;
        }
    }
    Ok(())
}

struct InspectorPlayback<'a> {
    audio_child: &'a mut Option<std::process::Child>,
    playing_row: &'a mut Option<usize>,
    audio_error: &'a mut bool,
    loading_until: &'a mut Option<Instant>,
}

fn play_inspector_row(
    video_path: Option<&Path>,
    visible: &[usize],
    selected: usize,
    rows: &[(&crate::srt::SubtitleSentence, Line<'static>)],
    playback: InspectorPlayback<'_>,
) {
    let Some(video) = video_path else {
        return;
    };
    if visible.is_empty() {
        return;
    }
    kill_and_reap(playback.audio_child);
    let row_index = visible[selected];
    let sentence = rows[row_index].0;
    *playback.audio_child = crate::media::MediaExtractor::play_subtitle_segment(
        video,
        sentence.start_ms,
        sentence.end_ms,
    );
    *playback.playing_row = playback.audio_child.as_ref().map(|_| row_index);
    *playback.audio_error = playback.audio_child.is_none();
    *playback.loading_until = playback
        .playing_row
        .map(|_| Instant::now() + Duration::from_millis(500));
}
