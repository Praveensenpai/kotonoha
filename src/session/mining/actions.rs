use anyhow::Result;
use std::sync::Arc;

use super::dict_resolve::resolve_card_dict;
use super::save::{ensure_example_preview_audio, prepare_media_for_mine, save_draft_card};
use super::{BatchExit, SessionState};
use crate::ai;
use crate::config::AppConfig;
use crate::db::Database;
use crate::domain::{
    CandidateGroup, CardDraft, DraftEditableFields, SelectedExample, SentenceExample,
    TranslationField,
};
use crate::media::inspect_media_duration_ms;
use crate::nlp::JapaneseTokenizer;
use crate::session::overlays::{
    run_audio_editor_overlay, run_grammar_overlay, run_online_browser_overlay, DashboardTerminal,
    OnlineOverlayDeps, OnlineOverlayResult,
};
use crate::session::undo::{revert_undo_entry, UndoEntry, UndoKind};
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
    let (card_idx, batch_total, counters, undo_len, notice) = (
        state.card_idx,
        state.batch_total(),
        state.counters,
        state.undo_stack.len(),
        state.status_notice.clone(),
    );
    let draft = ensure_draft(state, &example, ai_owned.as_ref(), cfg, db, http_client).await?;
    let audio_path = ensure_example_preview_audio(&example, draft, cfg, http_client).await;
    let mut dict_info = draft.effective_lookup();
    let all_candidates = draft.all_dict_candidates.clone();
    let editable_current = draft.editable_snapshot();
    let editable_baseline = build_baseline(draft);
    let ai_suggestion = draft.ai_suggested_definition();
    let ai_warning = draft
        .ai_analysis
        .as_ref()
        .and_then(|a| a.parsing_warning.clone());
    let is_ai_selected = draft.ai_analysis.is_some();
    let (eng_nat, eng_lit) = (draft.effective_eng_natural(), draft.effective_eng_literal());
    let example_meta = build_example_meta(&group, draft, undo_len, notice);
    let cand_view = example.to_candidate_sentence();
    let report_path = crate::reports::reports_file_path();

    let mut params = DashboardParams {
        card_index: card_idx,
        total_cards: batch_total,
        mined_count: counters.mined,
        known_count: counters.known,
        skipped_count: counters.skipped,
        ignored_count: counters.ignored,
        cand: &cand_view,
        dict_info: &mut dict_info,
        ai_suggestion: ai_suggestion.as_deref(),
        ai_parsing_warning: ai_warning.as_deref(),
        is_ai_selected,
        ai_translation_natural: eng_nat.as_deref(),
        ai_translation_literal: eng_lit.as_deref(),
        audio_path: audio_path.as_deref(),
        report_path: Some(report_path.as_path()),
        all_candidates,
        example_meta,
        report_example: Some(&example),
        editable_current: Some(editable_current),
        editable_baseline: Some(editable_baseline),
        updated_reading: None,
        selected_candidate: None,
    };
    let autoplay = std::mem::replace(&mut state.autoplay_next, true);
    let action = run_card_dashboard_on(terminal, &mut params, autoplay)?;

    if let Some(d) = state.drafts.get_mut(&example.identity) {
        if let Some(sel) = params.selected_candidate {
            d.select_dict_candidate(sel);
        }
        if let Some(reading) = params.updated_reading {
            d.set_reading(reading);
        }
    }
    state.status_notice = None;
    let deps = ActionDeps {
        cfg,
        db,
        http_client,
        tokenizer,
    };
    dispatch_action(terminal, state, &example, audio_path, action, deps).await
}

struct ActionDeps<'a> {
    cfg: &'a AppConfig,
    db: &'a mut Database,
    http_client: &'a Arc<reqwest::Client>,
    tokenizer: &'a JapaneseTokenizer,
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

fn cycle_example(state: &mut SessionState, forward: bool) {
    let changed = state.current_group_mut().is_some_and(|g| {
        if forward {
            g.cycle_next()
        } else {
            g.cycle_prev()
        }
    });
    if !changed {
        state.status_notice = Some("Only 1 local example available.".to_string());
        state.autoplay_next = false;
    }
}

fn open_audio_editor(
    terminal: &mut DashboardTerminal,
    state: &mut SessionState,
    example: &SentenceExample,
    audio_path: Option<std::path::PathBuf>,
    cfg: &AppConfig,
) -> Result<()> {
    let src = if example.is_online() {
        audio_path
    } else {
        example.local_video_path.clone().or(audio_path)
    };
    let Some(source_path) = src else {
        state.status_notice = Some("No audio source available to trim.".to_string());
        return Ok(());
    };
    if let Some(d) = state.drafts.get_mut(&example.identity) {
        if d.audio_bounds.media_duration_ms.is_none() {
            if let Some(dur) = inspect_media_duration_ms(&source_path) {
                d.audio_bounds.set_media_duration(dur);
            }
        }
        if let Some(updated) = run_audio_editor_overlay(
            terminal,
            &example.target_word,
            &example.sentence,
            &source_path,
            d.audio_bounds.clone(),
            cfg,
        )? {
            d.audio_bounds = updated;
            state.status_notice = Some("Audio trim applied to draft.".to_string());
        }
    }
    state.autoplay_next = true;
    Ok(())
}

async fn open_online_search(
    terminal: &mut DashboardTerminal,
    state: &mut SessionState,
    example: &SentenceExample,
    deps: ActionDeps<'_>,
) -> Result<Option<BatchExit>> {
    let reading = state
        .drafts
        .get(&example.identity)
        .map(CardDraft::effective_reading)
        .filter(|r| !r.is_empty())
        .unwrap_or(&example.target_reading);
    let overlay_deps = OnlineOverlayDeps {
        cfg: deps.cfg,
        db: deps.db,
        http_client: deps.http_client,
        tokenizer: deps.tokenizer,
        known_words: &state.known_words,
        ignored_words: &state.ignored_words,
    };
    match run_online_browser_overlay(terminal, &example.target_word, reading, &overlay_deps).await?
    {
        OnlineOverlayResult::Cancelled => {
            state.autoplay_next = false;
            Ok(None)
        }
        OnlineOverlayResult::Selected(online_ex) => {
            if let Some(g) = state.current_group_mut() {
                g.select_online(online_ex);
            }
            state.status_notice =
                Some("Switched to online example. Press Tab to return to local.".to_string());
            Ok(None)
        }
        OnlineOverlayResult::MineDirectly(online_ex) => {
            if let Some(g) = state.current_group_mut() {
                g.select_online(online_ex.clone());
            }
            let _ =
                ensure_draft(state, &online_ex, None, deps.cfg, deps.db, deps.http_client).await?;
            let (ok, used_picker) =
                handle_mine_action(state, &online_ex, deps.cfg, deps.db, deps.http_client).await?;
            if ok && !state.advance() {
                return Ok(Some(BatchExit::Finished));
            }
            Ok(used_picker.then_some(BatchExit::JumpBatch))
        }
    }
}

async fn handle_mine_action(
    state: &mut SessionState,
    example: &SentenceExample,
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) -> Result<(bool, bool)> {
    let Some(draft) = state.drafts.get_mut(&example.identity) else {
        return Ok((false, false));
    };
    let prev_draft = draft.clone();
    let Some(media) = prepare_media_for_mine(example, draft, cfg, http_client).await? else {
        state.status_notice = Some(
            "Online media download failed. Draft preserved; press S to pick another or retry."
                .to_string(),
        );
        state.autoplay_next = false;
        return Ok((false, false));
    };
    let Some((card_id, prev_known, used_picker)) =
        save_draft_card(example, draft, &media, db).await?
    else {
        return Ok((false, false));
    };
    let prev_counters = state.counters;
    state.counters.mined += 1;
    state.counters.reached += 1;
    state.known_words.insert(example.target_word.clone());
    state.undo_stack.push(UndoEntry {
        kind: UndoKind::Mined {
            card_id,
            expected_sentence: example.sentence.clone(),
            previous_known: prev_known,
            media_paths: media.newly_created,
        },
        target_word: example.target_word.clone(),
        example_identity: example.identity.clone(),
        batch_idx: state.batch_idx,
        card_idx: state.card_idx,
        previous_draft: prev_draft,
        previous_counters: prev_counters,
    });
    state.status_notice = None;
    state.autoplay_next = true;
    Ok((true, used_picker))
}

async fn commit_known_action(
    state: &mut SessionState,
    example: &SentenceExample,
    db: &Database,
    mark_known: bool,
) -> Result<Option<BatchExit>> {
    let prev_draft = state.drafts.get(&example.identity).cloned();
    let prev_known = db.get_known_word_snapshot(&example.target_word).await?;
    let prev_counters = state.counters;
    if mark_known {
        db.add_known_words(std::slice::from_ref(&example.target_word))
            .await?;
        state.known_words.insert(example.target_word.clone());
        state.counters.known += 1;
    } else {
        db.remove_known_words(std::slice::from_ref(&example.target_word))
            .await?;
        state.known_words.remove(&example.target_word);
    }
    state.counters.reached += 1;
    if let Some(previous_draft) = prev_draft {
        let kind = if mark_known {
            UndoKind::Known {
                previous_known: prev_known,
            }
        } else {
            UndoKind::UnmarkedKnown {
                previous_known: prev_known,
            }
        };
        state.undo_stack.push(UndoEntry {
            kind,
            target_word: example.target_word.clone(),
            example_identity: example.identity.clone(),
            batch_idx: state.batch_idx,
            card_idx: state.card_idx,
            previous_draft,
            previous_counters: prev_counters,
        });
    }
    Ok((!state.advance()).then_some(BatchExit::Finished))
}

async fn commit_ignore_action(
    state: &mut SessionState,
    example: &SentenceExample,
    db: &Database,
) -> Result<Option<BatchExit>> {
    let prev_draft = state.drafts.get(&example.identity).cloned();
    let prev_ign = db.get_ignored_word_added_at(&example.target_word).await?;
    let prev_counters = state.counters;
    db.add_ignored_word(&example.target_word).await?;
    state.ignored_words.insert(example.target_word.clone());
    state.counters.ignored += 1;
    state.counters.reached += 1;
    if let Some(previous_draft) = prev_draft {
        state.undo_stack.push(UndoEntry {
            kind: UndoKind::Ignored {
                previous_ignored_added_at: prev_ign,
            },
            target_word: example.target_word.clone(),
            example_identity: example.identity.clone(),
            batch_idx: state.batch_idx,
            card_idx: state.card_idx,
            previous_draft,
            previous_counters: prev_counters,
        });
    }
    Ok((!state.advance()).then_some(BatchExit::Finished))
}

fn commit_skip_action(state: &mut SessionState, example: &SentenceExample) -> Option<BatchExit> {
    let prev_draft = state.drafts.get(&example.identity).cloned();
    let prev_counters = state.counters;
    state.counters.skipped += 1;
    state.counters.reached += 1;
    if let Some(previous_draft) = prev_draft {
        state.undo_stack.push(UndoEntry {
            kind: UndoKind::Skipped,
            target_word: example.target_word.clone(),
            example_identity: example.identity.clone(),
            batch_idx: state.batch_idx,
            card_idx: state.card_idx,
            previous_draft,
            previous_counters: prev_counters,
        });
    }
    (!state.advance()).then_some(BatchExit::Finished)
}

async fn perform_undo(state: &mut SessionState, db: &Database) {
    let Some(entry) = state.undo_stack.peek().cloned() else {
        state.status_notice = Some("Nothing to undo.".to_string());
        return;
    };
    match revert_undo_entry(db, &entry).await {
        Ok(msg) => {
            state.undo_stack.pop();
            state.batch_idx = entry.batch_idx;
            state.card_idx = entry.card_idx;
            state.counters = entry.previous_counters;
            state
                .drafts
                .insert(entry.example_identity.clone(), entry.previous_draft);
            state.status_notice = Some(msg);
            state.autoplay_next = false;
            state.known_words = db.get_known_words().await.unwrap_or_default();
            state.ignored_words = db.get_ignored_words().await.unwrap_or_default();
        }
        Err(err) => {
            state.status_notice = Some(format!("Undo refused: {err}"));
            state.autoplay_next = false;
        }
    }
}
