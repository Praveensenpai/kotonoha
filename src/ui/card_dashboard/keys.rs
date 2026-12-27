use crossterm::event::{KeyCode, KeyModifiers};
use std::path::Path;

use super::editor::{handle_editor_key, CardEditorState, EditorOutcome};
use super::modal::ActiveModal;
use super::{kill_and_reap, DashboardAction, DashboardParams, DashboardState, ReportStatus};
use crate::dict::LookupResult;
use crate::domain::DraftEditableFields;
use crate::media::MediaExtractor;

enum ModalOutcome {
    Continue,
    Close,
    SelectCandidate(LookupResult),
    UpdateReading(String),
}

pub(super) fn handle_dashboard_key(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
    code: KeyCode,
    modifiers: KeyModifiers,
) -> Option<DashboardAction> {
    if modifiers.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
        return Some(DashboardAction::Quit);
    }
    match state.modal {
        ActiveModal::SelectCandidate { .. } => apply_candidate_modal_key(p, state, code),
        ActiveModal::EditReading { .. } => apply_reading_modal_key(p, state, code),
        ActiveModal::EditCard { .. } => apply_editor_modal_key(&mut state.modal, code, modifiers),
        ActiveModal::Help => {
            if matches!(code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q')) {
                state.modal = ActiveModal::None;
            }
            None
        }
        ActiveModal::None => handle_main_dashboard_key(p, state, code),
    }
}

fn apply_candidate_modal_key(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
    code: KeyCode,
) -> Option<DashboardAction> {
    let ActiveModal::SelectCandidate {
        ref candidates,
        ref mut selected_index,
    } = state.modal
    else {
        return None;
    };
    match handle_candidate_modal_key(code, candidates, selected_index) {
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

fn apply_reading_modal_key(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
    code: KeyCode,
) -> Option<DashboardAction> {
    let ActiveModal::EditReading { ref mut buffer } = state.modal else {
        return None;
    };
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

fn apply_editor_modal_key(
    modal: &mut ActiveModal,
    code: KeyCode,
    modifiers: KeyModifiers,
) -> Option<DashboardAction> {
    let ActiveModal::EditCard { ref mut editor } = modal else {
        return None;
    };
    match handle_editor_key(editor, code, modifiers) {
        EditorOutcome::Apply(fields) => {
            *modal = ActiveModal::None;
            Some(DashboardAction::ApplyEdits(fields))
        }
        EditorOutcome::Cancel => {
            *modal = ActiveModal::None;
            None
        }
        EditorOutcome::Continue => None,
    }
}

fn open_edit_card_modal(p: &DashboardParams<'_>, state: &mut DashboardState) {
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
}

pub(super) fn handle_main_dashboard_key(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
    code: KeyCode,
) -> Option<DashboardAction> {
    if let Some(action) = map_direct_action_key(code) {
        return Some(action);
    }
    match code {
        KeyCode::Char('e') | KeyCode::Char('E') => open_edit_card_modal(p, state),
        KeyCode::Char('?') => state.modal = ActiveModal::Help,
        KeyCode::Char('r') | KeyCode::Char('R') => replay_audio(p.audio_path, state),
        KeyCode::Char('b') | KeyCode::Char('B') => report_current_card(p, state),
        KeyCode::Char('c') | KeyCode::Char('C') if !p.all_candidates.is_empty() => {
            state.modal = ActiveModal::SelectCandidate {
                candidates: p.all_candidates.clone(),
                selected_index: 0,
            };
        }
        KeyCode::Char('f') | KeyCode::Char('F') => {
            state.modal = ActiveModal::EditReading {
                buffer: p.dict_info.reading.clone(),
            };
        }
        _ => {}
    }
    None
}

fn map_direct_action_key(code: KeyCode) -> Option<DashboardAction> {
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
        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => Some(DashboardAction::Quit),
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
    let meta = crate::reports::ReportAiMeta {
        tokenizer_warning: p.ai_parsing_warning,
        ai_suggestion: p.ai_suggestion,
        ai_translation_natural: p.ai_translation_natural,
        ai_translation_literal: p.ai_translation_literal,
    };
    let entry = if let Some(ex) = p.report_example {
        crate::reports::ReportEntry::from_example(ex, p.dict_info, meta)
    } else {
        crate::reports::ReportEntry::from_card(p.cand, p.dict_info, meta)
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
