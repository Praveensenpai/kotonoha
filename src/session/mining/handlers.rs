use anyhow::Result;
use std::sync::Arc;

use super::save::prepare_media_for_mine;
use super::save::save_draft_card;
use super::{BatchExit, SessionState};
use crate::config::AppConfig;
use crate::db::Database;
use crate::domain::{CardDraft, SentenceExample};
use crate::media::inspect_media_duration_ms;
use crate::nlp::JapaneseTokenizer;
use crate::session::overlays::{
    run_audio_editor_overlay, run_online_browser_overlay, DashboardTerminal, OnlineOverlayDeps,
    OnlineOverlayResult,
};
use crate::session::undo::{revert_undo_entry, UndoEntry, UndoKind};

pub(super) struct ActionDeps<'a> {
    pub(super) cfg: &'a AppConfig,
    pub(super) db: &'a mut Database,
    pub(super) http_client: &'a Arc<reqwest::Client>,
    pub(super) tokenizer: &'a JapaneseTokenizer,
}

pub(super) fn cycle_example(state: &mut SessionState, forward: bool) {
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

pub(super) fn open_audio_editor(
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

pub(super) async fn open_online_search(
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
            let _ = super::actions::ensure_draft(
                state,
                &online_ex,
                None,
                deps.cfg,
                deps.db,
                deps.http_client,
            )
            .await?;
            let (ok, used_picker) =
                handle_mine_action(state, &online_ex, deps.cfg, deps.db, deps.http_client).await?;
            if ok && !state.advance() {
                return Ok(Some(BatchExit::Finished));
            }
            Ok(used_picker.then_some(BatchExit::JumpBatch))
        }
    }
}

pub(super) async fn handle_mine_action(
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

pub(super) async fn commit_known_action(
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

pub(super) async fn commit_ignore_action(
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

pub(super) fn commit_skip_action(
    state: &mut SessionState,
    example: &SentenceExample,
) -> Option<BatchExit> {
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

pub(super) async fn perform_undo(state: &mut SessionState, db: &Database) {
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
