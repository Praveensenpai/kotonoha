pub mod modal;
pub mod panes;
pub mod render;
pub mod theme;

#[cfg(test)]
mod tests;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::dict::LookupResult;
use crate::media::MediaExtractor;
use crate::miner::CandidateSentence;
use modal::ActiveModal;
use render::{render_dashboard, DashboardRenderContext};

pub enum DashboardAction {
    Mine,
    Skip,
    Known,
    UnmarkKnown,
    Ignore,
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
        if let Some(mut child) = self.audio_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct TerminalGuard;
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

fn kill_and_reap(child: &mut Option<std::process::Child>) {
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
        modal: &state.modal,
    }
}

pub fn run_card_dashboard(mut p: DashboardParams<'_>) -> Result<DashboardAction> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let _guard = TerminalGuard;

    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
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
    let mut state = DashboardState {
        modal: ActiveModal::None,
        audio_child: p.audio_path.and_then(MediaExtractor::play_preview_audio),
        audio_playing: p.audio_path.is_some(),
        report_status,
        dirty: true,
    };

    loop {
        if state.dirty {
            terminal.draw(|f| render_dashboard(f, &build_render_ctx(&p, &state)))?;
            state.dirty = false;
        }
        if let Some(action) = poll_dashboard_action(&mut p, &mut state)? {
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

fn handle_candidate_modal_event(
    code: KeyCode,
    candidates: &[LookupResult],
    selected_index: &mut usize,
    dict_info: &mut LookupResult,
) -> bool {
    match handle_candidate_modal_key(code, candidates, selected_index) {
        ModalOutcome::SelectCandidate(chosen) => {
            *dict_info = chosen;
            true
        }
        ModalOutcome::Close => true,
        ModalOutcome::Continue | ModalOutcome::UpdateReading(_) => false,
    }
}

fn handle_reading_modal_event(
    code: KeyCode,
    buffer: &mut String,
    dict_info: &mut LookupResult,
) -> bool {
    match handle_reading_modal_key(code, buffer) {
        ModalOutcome::UpdateReading(reading) => {
            dict_info.reading = reading;
            true
        }
        ModalOutcome::Close => true,
        ModalOutcome::Continue | ModalOutcome::SelectCandidate(_) => false,
    }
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
    let close_modal = match state.modal {
        ActiveModal::SelectCandidate {
            ref candidates,
            ref mut selected_index,
        } => handle_candidate_modal_event(code, candidates, selected_index, p.dict_info),
        ActiveModal::EditReading { ref mut buffer } => {
            handle_reading_modal_event(code, buffer, p.dict_info)
        }
        ActiveModal::None => return handle_main_dashboard_key(p, state, code),
    };
    if close_modal {
        state.modal = ActiveModal::None;
    }
    None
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
        KeyCode::Up => {
            if *selected_index > 0 {
                *selected_index -= 1;
            }
            ModalOutcome::Continue
        }
        KeyCode::Down => {
            if *selected_index + 1 < candidates.len() {
                *selected_index += 1;
            }
            ModalOutcome::Continue
        }
        KeyCode::Enter => {
            if let Some(cand) = candidates.get(*selected_index) {
                ModalOutcome::SelectCandidate(cand.clone())
            } else {
                ModalOutcome::Close
            }
        }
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
    let entry = crate::reports::ReportEntry::from_card(
        p.cand,
        p.dict_info,
        crate::reports::ReportAiMeta {
            tokenizer_warning: p.ai_parsing_warning,
            ai_suggestion: p.ai_suggestion,
            ai_translation_natural: p.ai_translation_natural,
            ai_translation_literal: p.ai_translation_literal,
        },
    );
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
