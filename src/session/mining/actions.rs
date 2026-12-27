use anyhow::Result;
use std::sync::Arc;

use super::dict_resolve::resolve_card_dict;
use super::handlers::{
    commit_ignore_action, commit_known_action, commit_skip_action, cycle_example,
    handle_mine_action, open_audio_editor, open_online_search, perform_undo, ActionDeps,
};
use super::save::ensure_example_preview_audio;
use super::{BatchExit, SessionState};
use crate::ai;
use crate::config::AppConfig;
use crate::db::Database;
use crate::domain::{
    CandidateGroup, CardDraft, DraftEditableFields, SelectedExample, SentenceExample,
    TranslationField,
};
use crate::nlp::JapaneseTokenizer;
use crate::session::overlays::{run_grammar_overlay, DashboardTerminal};
use crate::ui::card_dashboard::{
    run_card_dashboard_on, DashboardAction, DashboardParams, ExampleViewMeta,
};

pub(super) async fn ensure_draft<'a>(
    state: &'a mut SessionState,
    example: &SentenceExample,
    ai_analysis: Option<&ai::AiAnalysisResult>,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
) -> Result<&'a mut CardDraft> {
    let id = example.identity.clone();
    if let std::collections::hash_map::Entry::Vacant(e) = state.drafts.entry(id.clone()) {
        let cand = example.to_candidate_sentence();
        let resolved = resolve_card_dict(&cand, ai_analysis, cfg, db, http_client).await?;
        let mut draft = CardDraft::new(example, resolved.dict_info, cfg.audio_padding_secs);
        draft.all_dict_candidates = resolved.all_candidates;
        if let Some(ai_res) = ai_analysis {
            draft.set_ai_analysis(ai_res.clone());
        }
        e.insert(draft);
    } else if let (Some(ai_res), Some(existing)) = (ai_analysis, state.drafts.get_mut(&id)) {
        if existing.ai_analysis.is_none() {
            existing.set_ai_analysis(ai_res.clone());
        }
    }
    state
        .drafts
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("Draft missing after insertion"))
}

fn build_example_meta(
    group: &CandidateGroup,
    draft: &CardDraft,
    undo_available: usize,
    status_notice: Option<String>,
) -> ExampleViewMeta {
    let ex = group.active_example();
    let has_manual_edits = TranslationField::ALL
        .iter()
        .any(|&f| draft.is_field_modified(f))
        || draft.edited_reading.is_some()
        || draft.selected_dict.is_some();
    let source_label = ex.source_title.clone().unwrap_or_else(|| {
        if ex.is_online() {
            ex.identity.source().display_label().to_string()
        } else {
            "Local episode".to_string()
        }
    });
    ExampleViewMeta {
        example_pos: group.active_local_index(),
        example_total: group.local_count(),
        source_label,
        difficulty_label: ex.difficulty_label(),
        is_online: ex.is_online(),
        from_stale_cache: ex.from_stale_cache,
        has_manual_edits,
        has_custom_audio: draft.audio_bounds.is_custom(),
        undo_available,
        status_notice,
        at_session_end: false,
        audio_duration_label: Some(format!(
            "{:.2}s",
            draft.audio_bounds.duration_ms() as f64 / 1000.0
        )),
    }
}

fn build_baseline(draft: &CardDraft) -> DraftEditableFields {
    DraftEditableFields {
        definition: draft.baseline_field_value(TranslationField::Definition),
        english_natural: draft.baseline_field_value(TranslationField::EnglishNatural),
        english_literal: draft.baseline_field_value(TranslationField::EnglishLiteral),
        kannada_natural: draft.baseline_field_value(TranslationField::KannadaNatural),
        kannada_literal: draft.baseline_field_value(TranslationField::KannadaLiteral),
    }
}

struct TurnView {
    dict_info: crate::dict::LookupResult,
    all_candidates: Vec<crate::dict::LookupResult>,
    editable_current: DraftEditableFields,
    editable_baseline: DraftEditableFields,
    ai_suggestion: Option<String>,
    ai_warning: Option<String>,
    is_ai_selected: bool,
    eng_nat: Option<String>,
    eng_lit: Option<String>,
    example_meta: ExampleViewMeta,
    cand_view: crate::miner::CandidateSentence,
    report_path: std::path::PathBuf,
}

fn build_turn_view(
    group: &CandidateGroup,
    example: &SentenceExample,
    draft: &CardDraft,
    undo_len: usize,
    notice: Option<String>,
) -> TurnView {
    TurnView {
        dict_info: draft.effective_lookup(),
        all_candidates: draft.all_dict_candidates.clone(),
        editable_current: draft.editable_snapshot(),
        editable_baseline: build_baseline(draft),
        ai_suggestion: draft.ai_suggested_definition(),
        ai_warning: draft
            .ai_analysis
            .as_ref()
            .and_then(|a| a.parsing_warning.clone()),
        is_ai_selected: draft.ai_analysis.is_some(),
        eng_nat: draft.effective_eng_natural(),
        eng_lit: draft.effective_eng_literal(),
        example_meta: build_example_meta(group, draft, undo_len, notice),
        cand_view: example.to_candidate_sentence(),
        report_path: crate::reports::reports_file_path(),
    }
}

fn apply_draft_updates(
    state: &mut SessionState,
    identity: &crate::domain::ExampleIdentity,
    selected_candidate: Option<crate::dict::LookupResult>,
    updated_reading: Option<String>,
) {
    if let Some(d) = state.drafts.get_mut(identity) {
        if let Some(sel) = selected_candidate {
            d.select_dict_candidate(sel);
        }
        if let Some(reading) = updated_reading {
            d.set_reading(reading);
        }
    }
    state.status_notice = None;
}

fn build_dashboard_params<'a>(
    state_meta: (usize, usize, super::SessionCounters),
    view: &'a mut TurnView,
    audio_path: Option<&'a std::path::Path>,
    example: &'a SentenceExample,
) -> DashboardParams<'a> {
    let (card_index, total_cards, counters) = state_meta;
    DashboardParams {
        card_index,
        total_cards,
        mined_count: counters.mined,
        known_count: counters.known,
        skipped_count: counters.skipped,
        ignored_count: counters.ignored,
        cand: &view.cand_view,
        dict_info: &mut view.dict_info,
        ai_suggestion: view.ai_suggestion.as_deref(),
        ai_parsing_warning: view.ai_warning.as_deref(),
        is_ai_selected: view.is_ai_selected,
        ai_translation_natural: view.eng_nat.as_deref(),
        ai_translation_literal: view.eng_lit.as_deref(),
        audio_path,
        report_path: Some(view.report_path.as_path()),
        all_candidates: view.all_candidates.clone(),
        example_meta: view.example_meta.clone(),
        report_example: Some(example),
        editable_current: Some(view.editable_current.clone()),
        editable_baseline: Some(view.editable_baseline.clone()),
        updated_reading: None,
        selected_candidate: None,
    }
}

pub(super) async fn run_card_turn(
    terminal: &mut DashboardTerminal,
    state: &mut SessionState,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
    tokenizer: &JapaneseTokenizer,
) -> Result<Option<BatchExit>> {
    let Some(group) = state.current_group().cloned() else {
        return Ok(Some(BatchExit::Finished));
    };
    let example = group.active_example();
    let ai_owned = (group.selected == SelectedExample::Local(0))
        .then(|| state.current_ai().cloned())
        .flatten();
    let meta = (state.card_idx, state.batch_total(), state.counters);
    let (undo_len, notice) = (state.undo_stack.len(), state.status_notice.clone());
    let draft = ensure_draft(state, &example, ai_owned.as_ref(), cfg, db, http_client).await?;
    let audio_path = ensure_example_preview_audio(&example, draft, cfg, http_client).await;
    let mut view = build_turn_view(&group, &example, draft, undo_len, notice);
    let mut params = build_dashboard_params(meta, &mut view, audio_path.as_deref(), &example);
    let autoplay = std::mem::replace(&mut state.autoplay_next, true);
    let action = run_card_dashboard_on(terminal, &mut params, autoplay)?;
    apply_draft_updates(
        state,
        &example.identity,
        params.selected_candidate,
        params.updated_reading,
    );
    let deps = ActionDeps {
        cfg,
        db,
        http_client,
        tokenizer,
    };
    dispatch_action(terminal, state, &example, audio_path, action, deps).await
}

async fn dispatch_action(
    terminal: &mut DashboardTerminal,
    state: &mut SessionState,
    example: &SentenceExample,
    audio_path: Option<std::path::PathBuf>,
    action: DashboardAction,
    deps: ActionDeps<'_>,
) -> Result<Option<BatchExit>> {
    match action {
        DashboardAction::Quit => Ok(Some(BatchExit::Quit)),
        DashboardAction::NextExample => {
            cycle_example(state, true);
            Ok(None)
        }
        DashboardAction::PrevExample => {
            cycle_example(state, false);
            Ok(None)
        }
        DashboardAction::ApplyEdits(fields) => {
            if let Some(d) = state.drafts.get_mut(&example.identity) {
                d.apply_edited_fields(&fields);
            }
            state.status_notice = Some("Card edits applied to draft.".to_string());
            state.autoplay_next = false;
            Ok(None)
        }
        DashboardAction::OpenAudioEditor => {
            open_audio_editor(terminal, state, example, audio_path, deps.cfg)?;
            Ok(None)
        }
        DashboardAction::OpenOnlineSearch => {
            open_online_search(terminal, state, example, deps).await
        }
        DashboardAction::OpenGrammar => {
            run_grammar_overlay(terminal, example, deps.cfg, deps.db, deps.http_client).await?;
            state.autoplay_next = false;
            Ok(None)
        }
        DashboardAction::Mine => {
            let (mined, used_picker) =
                handle_mine_action(state, example, deps.cfg, deps.db, deps.http_client).await?;
            if mined && !state.advance() {
                return Ok(Some(BatchExit::Finished));
            }
            Ok(used_picker.then_some(BatchExit::JumpBatch))
        }
        DashboardAction::Known => commit_known_action(state, example, deps.db, true).await,
        DashboardAction::UnmarkKnown => commit_known_action(state, example, deps.db, false).await,
        DashboardAction::Ignore => commit_ignore_action(state, example, deps.db).await,
        DashboardAction::Skip => Ok(commit_skip_action(state, example)),
        DashboardAction::Undo => {
            let prev_batch = state.batch_idx;
            perform_undo(state, deps.db).await;
            Ok((state.batch_idx != prev_batch).then_some(BatchExit::JumpBatch))
        }
    }
}
