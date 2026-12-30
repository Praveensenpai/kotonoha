use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use slint::ComponentHandle;

use crate::commands;
use crate::db::Database;
use crate::dict::{DictionaryService, LookupLimits};
use crate::gui::explore_item::{build_explore_lines, filter_lines, sort_lines};
use crate::gui::explore_sync::sync_ui;
use crate::gui::mining_media::start_single_word_session;
use crate::gui::state::{ExploreState, SharedState, VIEW_EXPLORE};
use crate::miner::{context, BuildCandidateParams, MiningEngine};
use crate::nlp::JapaneseTokenizer;
use crate::ui_types::MainWindow;

pub fn start_explore(ui: &MainWindow, state: &SharedState, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    ui.set_active_view(VIEW_EXPLORE);
    ui.set_exp_loading(true);
    ui.set_exp_has_data(false);
    ui.set_exp_status("Loading subtitles and tokenizer...".into());

    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg, http) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone(), Arc::clone(&g.http))
    };
    rt.spawn(async move {
        let res = prepare_explore(&paths, &cfg, &http).await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(win) = weak.upgrade() else {
                return;
            };
            win.set_exp_loading(false);
            match res {
                Ok((tok, exp_state)) => {
                    if let Ok(mut g) = st.lock() {
                        g.tokenizer = Some(tok);
                        g.explore = Some(exp_state);
                    }
                    win.set_exp_has_data(true);
                    win.set_exp_status(String::new().into());
                    sync_ui(&win, &st);
                    lookup_active_word(&win, &st);
                }
                Err(e) => {
                    win.set_exp_has_data(false);
                    win.set_exp_status(format!("Error: {e}").into());
                }
            }
        });
    });
}

async fn prepare_explore(
    paths: &[PathBuf],
    cfg: &crate::config::AppConfig,
    http: &Arc<reqwest::Client>,
) -> anyhow::Result<(Arc<JapaneseTokenizer>, ExploreState)> {
    let mut db = Database::open(&cfg.db_path).await?;
    let _ = DictionaryService::ensure_offline_dictionaries_ready(http, &mut db).await;
    let mut subs = Vec::new();
    for p in paths {
        let Ok((sub, vid)) = commands::find_paired_media(p) else {
            continue;
        };
        let Ok(mut parsed) = crate::srt::parse_subtitle(&sub) else {
            continue;
        };
        for s in &mut parsed {
            s.video_path = Some(vid.clone());
        }
        subs.extend(parsed);
    }
    if subs.is_empty() {
        let _ = db.close().await;
        anyhow::bail!("No readable subtitle lines found.");
    }
    let tok = Arc::new(crate::session::prepare_session_tokenizer(&db, &subs, None).await?);
    let known = db.get_known_words().await.unwrap_or_default();
    let ignored = db.get_ignored_words().await.unwrap_or_default();
    let _ = db.close().await;
    let sentences = build_explore_lines(&subs, &tok, &known, &ignored);
    let visible_indices = filter_lines(&sentences, 0, "");
    let video_path = subs.iter().find_map(|s| s.video_path.clone());
    Ok((
        tok,
        ExploreState {
            sentences,
            visible_indices,
            selected_row: 0,
            filter: 0,
            sort_timeline: false,
            search: String::new(),
            queued_cards: HashMap::new(),
            video_path,
            all_subs: subs,
            dict_cache: HashMap::new(),
            known,
            ignored,
        },
    ))
}

pub fn set_filter(ui: &MainWindow, state: &SharedState, tier: i32) {
    if let Ok(mut g) = state.lock() {
        if let Some(exp) = g.explore.as_mut() {
            exp.filter = tier;
            exp.selected_row = 0;
            exp.visible_indices = filter_lines(&exp.sentences, exp.filter, &exp.search);
        }
    }
    sync_ui(ui, state);
}

pub fn toggle_sort(ui: &MainWindow, state: &SharedState) {
    if let Ok(mut g) = state.lock() {
        if let Some(exp) = g.explore.as_mut() {
            exp.sort_timeline = !exp.sort_timeline;
            sort_lines(&mut exp.sentences, exp.sort_timeline);
            exp.selected_row = 0;
            exp.visible_indices = filter_lines(&exp.sentences, exp.filter, &exp.search);
        }
    }
    sync_ui(ui, state);
}

pub fn set_search(ui: &MainWindow, state: &SharedState, query: String) {
    if let Ok(mut g) = state.lock() {
        if let Some(exp) = g.explore.as_mut() {
            exp.search = query;
            exp.selected_row = 0;
            exp.visible_indices = filter_lines(&exp.sentences, exp.filter, &exp.search);
        }
    }
    sync_ui(ui, state);
}

pub fn select_row(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    if let Ok(mut g) = state.lock() {
        if let Some(exp) = g.explore.as_mut() {
            exp.selected_row = (idx as usize).min(exp.visible_indices.len().saturating_sub(1));
        }
    }
    sync_ui(ui, state);
    lookup_active_word(ui, state);
}

pub fn select_unknown(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    let Ok(mut g) = state.lock() else {
        return;
    };
    let Some(exp) = g.explore.as_mut() else {
        return;
    };
    let Some(&line_idx) = exp.visible_indices.get(exp.selected_row) else {
        return;
    };
    if let Some(line) = exp.sentences.get_mut(line_idx) {
        line.selected_unknown = (idx as usize).min(line.unknowns.len().saturating_sub(1));
    }
    drop(g);
    sync_ui(ui, state);
    lookup_active_word(ui, state);
}

pub fn toggle_row_mine(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    let Ok(mut g) = state.lock() else {
        return;
    };
    let tok = g.tokenizer.clone();
    let Some(exp) = g.explore.as_mut() else {
        return;
    };
    let Some(&line_idx) = exp.visible_indices.get(idx as usize) else {
        return;
    };
    let Some(line) = exp.sentences.get(line_idx) else {
        return;
    };
    let Some(u) = line.unknowns.get(line.selected_unknown) else {
        return;
    };
    let key = (line.uid, u.dictionary_form.clone());
    if exp.queued_cards.remove(&key).is_none() {
        if let Some(tokenizer) = tok.as_deref() {
            let cand = build_queued_cand(exp, line, &u.dictionary_form, tokenizer);
            exp.queued_cards.insert(key, cand);
        }
    }
    drop(g);
    sync_ui(ui, state);
}

fn build_queued_cand(
    exp: &ExploreState,
    line: &crate::gui::explore_item::ExploreLine,
    target_word: &str,
    tokenizer: &JapaneseTokenizer,
) -> crate::miner::CandidateSentence {
    let tokens = tokenizer.tokenize_cue(&line.sentence).unwrap_or_default();
    let (before, after) = context::extract_dialogue_context(
        &exp.all_subs,
        line.sentence.index.saturating_sub(1),
        context::DEFAULT_MAX_CONTEXT_LINES,
        context::DEFAULT_MAX_CONTEXT_LINES,
        context::DEFAULT_MAX_DIALOGUE_GAP_MS,
    );
    let title = exp
        .video_path
        .as_deref()
        .map(crate::media::extract_clean_show_context);
    MiningEngine::build_candidate(BuildCandidateParams {
        sentence: &line.sentence,
        target_word,
        tokens: &tokens,
        known_words: &exp.known,
        ignored_words: &exp.ignored,
        before_context: before,
        after_context: after,
        series_title: title,
    })
}

pub fn preview_audio(state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    let Ok(mut g) = state.lock() else {
        return;
    };
    let seg = g.explore.as_ref().and_then(|exp| {
        let &line_idx = exp.visible_indices.get(idx as usize)?;
        let line = exp.sentences.get(line_idx)?;
        let vid = line
            .sentence
            .video_path
            .clone()
            .or_else(|| exp.video_path.clone())?;
        Some((vid, line.sentence.start_ms, line.sentence.end_ms))
    });
    if let Some((vid, s, e)) = seg {
        g.audio.play_segment(&vid, s, e);
    }
}

pub fn mark_word(ui: &MainWindow, state: &SharedState, ignore: bool) {
    let Some(word) = active_word(state) else {
        return;
    };
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    rt.spawn(async move {
        persist_word_mark(&cfg, &word, ignore).await;
        apply_word_mark(&st, &word, ignore);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                let kind = if ignore { "ignored" } else { "known" };
                win.set_exp_status(format!("Marked \"{word}\" as {kind}.").into());
                sync_ui(&win, &st);
                lookup_active_word(&win, &st);
            }
        });
    });
}

async fn persist_word_mark(cfg: &crate::config::AppConfig, word: &str, ignore: bool) {
    let Ok(db) = Database::open(&cfg.db_path).await else {
        return;
    };
    if ignore {
        let _ = db.add_ignored_word(word).await;
    } else {
        let _ = db.add_known_words(&[word.to_string()]).await;
    }
    let _ = db.close().await;
}

fn apply_word_mark(st: &SharedState, word: &str, ignore: bool) {
    let Ok(mut g) = st.lock() else {
        return;
    };
    let Some(exp) = g.explore.as_mut() else {
        return;
    };
    if ignore {
        exp.ignored.insert(word.to_string());
    } else {
        exp.known.insert(word.to_string());
    }
    for line in &mut exp.sentences {
        line.refresh_unknowns(&exp.known, &exp.ignored);
    }
    exp.visible_indices = filter_lines(&exp.sentences, exp.filter, &exp.search);
}

pub fn mine_selected(ui: &MainWindow, state: &SharedState) {
    let candidates: Vec<_> = state
        .lock()
        .ok()
        .and_then(|mut g| {
            g.explore
                .as_mut()
                .map(|e| e.queued_cards.drain().map(|(_, c)| c).collect())
        })
        .unwrap_or_default();
    start_single_word_session(ui, state, candidates);
}

fn active_word(state: &SharedState) -> Option<String> {
    state.lock().ok().and_then(|g| {
        let exp = g.explore.as_ref()?;
        let &line_idx = exp.visible_indices.get(exp.selected_row)?;
        let line = exp.sentences.get(line_idx)?;
        line.unknowns
            .get(line.selected_unknown)
            .map(|u| u.dictionary_form.clone())
    })
}

fn lookup_active_word(ui: &MainWindow, state: &SharedState) {
    let Some(word) = active_word(state) else {
        return;
    };
    let cached = state
        .lock()
        .ok()
        .and_then(|g| g.explore.as_ref()?.dict_cache.get(&word).cloned());
    if let Some(def) = cached {
        ui.set_exp_dict(def.into());
        return;
    }
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    rt.spawn(async move {
        let def = fetch_def(&cfg, &word).await;
        if let Ok(mut g) = st.lock() {
            if let Some(exp) = g.explore.as_mut() {
                exp.dict_cache.insert(word, def.clone());
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_exp_dict(def.into());
            }
        });
    });
}

async fn fetch_def(cfg: &crate::config::AppConfig, word: &str) -> String {
    let Ok(db) = Database::open(&cfg.db_path).await else {
        return "Database unavailable.".to_string();
    };
    let res = DictionaryService::lookup_with_db(
        &db,
        word,
        LookupLimits {
            max_senses: cfg.dict.max_definition_senses,
            max_glosses: cfg.dict.max_glosses_per_sense,
        },
    )
    .await
    .map(|r| r.definition)
    .unwrap_or_else(|_| "No definition found.".to_string());
    let _ = db.close().await;
    res
}
