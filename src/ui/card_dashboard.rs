pub mod audio_editor;
pub mod editor;
pub mod grammar_view;
pub mod help;
pub mod modal;
pub mod online_browser;
pub mod panes;
pub mod render;
pub mod theme;

#[cfg(test)]
mod quality_tests;
#[cfg(test)]
mod tests;

use anyhow::Result;
use crossterm::{
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind,
        KeyModifiers,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::dict::LookupResult;
use crate::domain::DraftEditableFields;
use crate::media::MediaExtractor;
use crate::miner::CandidateSentence;
use editor::{handle_editor_key, CardEditorState, EditorOutcome};
use modal::ActiveModal;
pub use render::ExampleViewMeta;
use render::{render_dashboard, DashboardRenderContext};

#[derive(Debug, Clone)]
pub enum DashboardAction {
    Mine,
    Skip,
    Known,
    UnmarkKnown,
    Ignore,
    Undo,
    NextExample,
    PrevExample,
    OpenOnlineSearch,
    OpenAudioEditor,
    OpenGrammar,
    ApplyEdits(DraftEditableFields),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportStatus {
    Saved,
    AlreadyReported,
    Failed,
}

pub struct DashboardParams<'a> {
    pub card_index: usize,
    pub total_cards: usize,
    pub mined_count: usize,
    pub known_count: usize,
    pub skipped_count: usize,
    pub ignored_count: usize,
    pub cand: &'a CandidateSentence,
    pub dict_info: &'a mut LookupResult,
    pub ai_suggestion: Option<&'a str>,
    pub ai_parsing_warning: Option<&'a str>,
    pub is_ai_selected: bool,
    pub ai_translation_natural: Option<&'a str>,
    pub ai_translation_literal: Option<&'a str>,
    pub audio_path: Option<&'a Path>,
    pub report_path: Option<&'a Path>,
    pub all_candidates: Vec<LookupResult>,
    pub example_meta: ExampleViewMeta,
    pub report_example: Option<&'a crate::domain::SentenceExample>,
    pub editable_current: Option<DraftEditableFields>,
    pub editable_baseline: Option<DraftEditableFields>,
    pub updated_reading: Option<String>,
    pub selected_candidate: Option<LookupResult>,
}

struct DashboardState {
    modal: ActiveModal,
    audio_child: Option<std::process::Child>,
    audio_playing: bool,
    report_status: Option<ReportStatus>,
    dirty: bool,
}

impl Drop for DashboardState {
    fn drop(&mut self) {
        kill_and_reap(&mut self.audio_child);
    }
}

pub struct DashboardTerminalGuard;

impl Drop for DashboardTerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableBracketedPaste, LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}

pub fn enter_dashboard_terminal() -> Result<(
    Terminal<CrosstermBackend<io::Stdout>>,
    DashboardTerminalGuard,
)> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    if let Err(err) = execute!(stdout, EnterAlternateScreen, EnableBracketedPaste) {
        let _ = disable_raw_mode();
        return Err(err.into());
    }
    let guard = DashboardTerminalGuard;
    let terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    Ok((terminal, guard))
}

pub fn kill_and_reap(child: &mut Option<std::process::Child>) {
    if let Some(mut proc) = child.take() {
        let _ = proc.kill();
        let _ = proc.wait();
    }
}

fn poll_dashboard_action(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
) -> Result<Option<DashboardAction>> {
    if !event::poll(Duration::from_millis(100))? {
        return Ok(None);
    }
    match event::read()? {
        Event::Resize(_, _) => {
            state.dirty = true;
            Ok(None)
        }
        Event::Paste(text) => {
            if let ActiveModal::EditCard { ref mut editor } = state.modal {
                editor.insert_str(&text);
                state.dirty = true;
            } else if let ActiveModal::EditReading { ref mut buffer } = state.modal {
                buffer.push_str(&text.replace(['\r', '\n'], ""));
                state.dirty = true;
            }
            Ok(None)
        }
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            state.dirty = true;
            Ok(handle_dashboard_key(p, state, key.code, key.modifiers))
        }
        _ => Ok(None),
    }
}

fn build_render_ctx<'a>(
    p: &'a DashboardParams<'a>,
    state: &'a DashboardState,
) -> DashboardRenderContext<'a> {
    DashboardRenderContext {
        card_index: p.card_index,
        total_cards: p.total_cards,
        mined_count: p.mined_count,
        known_count: p.known_count,
        skipped_count: p.skipped_count,
        ignored_count: p.ignored_count,
        cand: p.cand,
        dict_info: p.dict_info,
        ai_suggestion: p.ai_suggestion,
        ai_parsing_warning: p.ai_parsing_warning,
        is_ai_selected: p.is_ai_selected,
        ai_translation_natural: p.ai_translation_natural,
        ai_translation_literal: p.ai_translation_literal,
        audio_playing: state.audio_playing,
        report_status: state.report_status.as_ref(),
        example_meta: &p.example_meta,
        modal: &state.modal,
    }
}

pub fn run_card_dashboard_on(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    p: &mut DashboardParams<'_>,
    autoplay: bool,
) -> Result<DashboardAction> {
    let report_status = p
        .report_path
        .filter(|path| {
            crate::reports::is_reported(
                path,
                &p.cand.video_path,
                p.cand.sentence.index,
                &p.cand.target_word,
            )
        })
        .map(|_| ReportStatus::AlreadyReported);
    let audio_child = if autoplay {
        p.audio_path.and_then(MediaExtractor::play_preview_audio)
    } else {
        None
    };
    let audio_playing = audio_child.is_some();
    let mut state = DashboardState {
        modal: ActiveModal::None,
        audio_child,
        audio_playing,
        report_status,
        dirty: true,
    };

    loop {
        if state.dirty {
            terminal.draw(|f| render_dashboard(f, &build_render_ctx(p, &state)))?;
            state.dirty = false;
        }
        if let Some(action) = poll_dashboard_action(p, &mut state)? {
            kill_and_reap(&mut state.audio_child);
            return Ok(action);
        }
        if state
            .audio_child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            state.audio_child = None;
            state.audio_playing = false;
            state.dirty = true;
        }
    }
}

enum ModalOutcome {
    Continue,
    Close,
    SelectCandidate(LookupResult),
    UpdateReading(String),
}

fn handle_dashboard_key(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
    code: KeyCode,
    modifiers: KeyModifiers,
) -> Option<DashboardAction> {
    if modifiers.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
        return Some(DashboardAction::Quit);
    }
    match state.modal {
        ActiveModal::SelectCandidate {
            ref candidates,
            ref mut selected_index,
        } => {
            let outcome = handle_candidate_modal_key(code, candidates, selected_index);
            match outcome {
                ModalOutcome::SelectCandidate(chosen) => {
                    *p.dict_info = chosen.clone();
                    p.selected_candidate = Some(chosen);
                    state.modal = ActiveModal::None;
                }
                ModalOutcome::Close => state.modal = ActiveModal::None,
                ModalOutcome::Continue | ModalOutcome::UpdateReading(_) => {}
            }
            None
        }
        ActiveModal::EditReading { ref mut buffer } => {
            match handle_reading_modal_key(code, buffer) {
                ModalOutcome::UpdateReading(reading) => {
                    p.dict_info.reading = reading.clone();
                    p.updated_reading = Some(reading);
                    state.modal = ActiveModal::None;
                }
                ModalOutcome::Close => state.modal = ActiveModal::None,
                ModalOutcome::Continue | ModalOutcome::SelectCandidate(_) => {}
            }
            None
        }
        ActiveModal::EditCard { ref mut editor } => {
            match handle_editor_key(editor, code, modifiers) {
                EditorOutcome::Apply(fields) => {
                    state.modal = ActiveModal::None;
                    Some(DashboardAction::ApplyEdits(fields))
                }
                EditorOutcome::Cancel => {
                    state.modal = ActiveModal::None;
                    None
                }
                EditorOutcome::Continue => None,
            }
        }
        ActiveModal::Help => {
            if matches!(code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q')) {
                state.modal = ActiveModal::None;
            }
            None
        }
        ActiveModal::None => handle_main_dashboard_key(p, state, code),
    }
}

fn handle_main_dashboard_key(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
    code: KeyCode,
) -> Option<DashboardAction> {
    match code {
        KeyCode::Char('M') => Some(DashboardAction::Mine),
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Char(' ') => Some(DashboardAction::Skip),
        KeyCode::Char('k') | KeyCode::Char('K') => Some(DashboardAction::Known),
        KeyCode::Char('u') | KeyCode::Char('U') => Some(DashboardAction::UnmarkKnown),
        KeyCode::Char('i') | KeyCode::Char('I') => Some(DashboardAction::Ignore),
        KeyCode::Char('z') | KeyCode::Char('Z') => Some(DashboardAction::Undo),
        KeyCode::Tab => Some(DashboardAction::NextExample),
        KeyCode::BackTab => Some(DashboardAction::PrevExample),
        KeyCode::Char('s') | KeyCode::Char('S') => Some(DashboardAction::OpenOnlineSearch),
        KeyCode::Char('a') | KeyCode::Char('A') => Some(DashboardAction::OpenAudioEditor),
        KeyCode::Char('g') | KeyCode::Char('G') => Some(DashboardAction::OpenGrammar),
        KeyCode::Char('e') | KeyCode::Char('E') => {
            let current = p
                .editable_current
                .clone()
                .unwrap_or_else(|| DraftEditableFields {
                    definition: p.dict_info.definition.clone(),
                    english_natural: p.ai_translation_natural.unwrap_or_default().to_string(),
                    english_literal: p.ai_translation_literal.unwrap_or_default().to_string(),
                    kannada_natural: String::new(),
                    kannada_literal: String::new(),
                });
            let baseline = p
                .editable_baseline
                .clone()
                .unwrap_or_else(|| current.clone());
            state.modal = ActiveModal::EditCard {
                editor: Box::new(CardEditorState::new(current, baseline)),
            };
            None
        }
        KeyCode::Char('?') => {
            state.modal = ActiveModal::Help;
            None
        }
        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => Some(DashboardAction::Quit),
        KeyCode::Char('r') | KeyCode::Char('R') => {
            replay_audio(p.audio_path, state);
            None
        }
        KeyCode::Char('b') | KeyCode::Char('B') => {
            report_current_card(p, state);
            None
        }
        KeyCode::Char('c') | KeyCode::Char('C') => {
            if !p.all_candidates.is_empty() {
                state.modal = ActiveModal::SelectCandidate {
                    candidates: p.all_candidates.clone(),
                    selected_index: 0,
                };
            }
            None
        }
        KeyCode::Char('f') | KeyCode::Char('F') => {
            state.modal = ActiveModal::EditReading {
                buffer: p.dict_info.reading.clone(),
            };
            None
        }
        _ => None,
    }
}

fn handle_candidate_modal_key(
    code: KeyCode,
    candidates: &[LookupResult],
    selected_index: &mut usize,
) -> ModalOutcome {
    match code {
        KeyCode::Up if *selected_index > 0 => {
            *selected_index -= 1;
            ModalOutcome::Continue
        }
        KeyCode::Down if *selected_index + 1 < candidates.len() => {
            *selected_index += 1;
            ModalOutcome::Continue
        }
        KeyCode::Enter => candidates
            .get(*selected_index)
            .cloned()
            .map(ModalOutcome::SelectCandidate)
            .unwrap_or(ModalOutcome::Close),
        KeyCode::Esc => ModalOutcome::Close,
        _ => ModalOutcome::Continue,
    }
}

fn handle_reading_modal_key(code: KeyCode, buffer: &mut String) -> ModalOutcome {
    match code {
        KeyCode::Char(c) => {
            buffer.push(c);
            ModalOutcome::Continue
        }
        KeyCode::Backspace => {
            buffer.pop();
            ModalOutcome::Continue
        }
        KeyCode::Enter => {
            let trimmed = buffer.trim();
            if trimmed.is_empty() {
                ModalOutcome::Close
            } else {
                ModalOutcome::UpdateReading(trimmed.to_string())
            }
        }
        KeyCode::Esc => ModalOutcome::Close,
        _ => ModalOutcome::Continue,
    }
}

fn report_current_card(p: &DashboardParams<'_>, state: &mut DashboardState) {
    let Some(path) = p.report_path else {
        return;
    };
    let entry = if let Some(ex) = p.report_example {
        crate::reports::ReportEntry::from_example(
            ex,
            p.dict_info,
            crate::reports::ReportAiMeta {
                tokenizer_warning: p.ai_parsing_warning,
                ai_suggestion: p.ai_suggestion,
                ai_translation_natural: p.ai_translation_natural,
                ai_translation_literal: p.ai_translation_literal,
            },
        )
    } else {
        crate::reports::ReportEntry::from_card(
            p.cand,
            p.dict_info,
            crate::reports::ReportAiMeta {
                tokenizer_warning: p.ai_parsing_warning,
                ai_suggestion: p.ai_suggestion,
                ai_translation_natural: p.ai_translation_natural,
                ai_translation_literal: p.ai_translation_literal,
            },
        )
    };
    state.report_status = Some(match crate::reports::append_report(path, &entry) {
        Ok(true) => ReportStatus::Saved,
        Ok(false) => ReportStatus::AlreadyReported,
        Err(_) => ReportStatus::Failed,
    });
}

fn replay_audio(audio_path: Option<&Path>, state: &mut DashboardState) {
    kill_and_reap(&mut state.audio_child);
    if let Some(path) = audio_path {
        state.audio_child = MediaExtractor::play_preview_audio(path);
        state.audio_playing = state.audio_child.is_some();
    }
}
