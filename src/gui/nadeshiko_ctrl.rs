use std::collections::HashSet;
use std::sync::Arc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::db::Database;
use crate::gui::mining_ctrl;
use crate::gui::state::SharedState;
use crate::providers::nadeshiko::media::fetch_and_normalize_audio;
use crate::providers::nadeshiko::rank::{analyze_and_rank_examples, RankContext};
use crate::providers::nadeshiko::NadeshikoProvider;
use crate::providers::{SearchRequest, SentenceProvider};
use crate::ui_types::{MainWindow, OnlineRow};

pub fn open_drawer(ui: &MainWindow, state: &SharedState) {
    let Some(word) = state.lock().ok().and_then(|g| {
        let ex = g.session.as_ref()?.active_example()?;
        Some(ex.target_word)
    }) else {
        return;
    };
    if let Ok(mut g) = state.lock() {
        g.nadeshiko = crate::gui::state::NadeshikoState {
            target_word: word.clone(),
            ..Default::default()
        };
    }
    super::audio::stop(ui, state);
    ui.set_nadeshiko_selected(0);
    ui.set_nadeshiko_has_more(false);
    ui.set_nadeshiko_stale(false);
    ui.set_nadeshiko_filter("Recommended".into());
    ui.set_nadeshiko_word(word.into());
    ui.set_nadeshiko_open(true);
    ui.set_nadeshiko_rows(ModelRc::new(VecModel::from(Vec::<OnlineRow>::new())));
    ui.set_nadeshiko_error(String::new().into());
    fetch_page(ui, state, None);
}

pub fn close_drawer(ui: &MainWindow, state: &SharedState) {
    super::audio::stop(ui, state);
    ui.set_nadeshiko_open(false);
}

pub fn cycle_filter(ui: &MainWindow, state: &SharedState) {
    super::audio::stop(ui, state);
    ui.set_nadeshiko_error("".into());
    let rows = {
        let Ok(mut g) = state.lock() else {
            return;
        };
        g.nadeshiko.filter = g.nadeshiko.filter.next();
        refilter_locked(&mut g.nadeshiko)
    };
    let label = state
        .lock()
        .ok()
        .map(|g| g.nadeshiko.filter.label().to_string())
        .unwrap_or_default();
    ui.set_nadeshiko_filter(label.into());
    ui.set_nadeshiko_selected(0);
    ui.set_nadeshiko_rows(ModelRc::new(VecModel::from(rows)));
}

pub fn load_more(ui: &MainWindow, state: &SharedState) {
    let cursor = state
        .lock()
        .ok()
        .and_then(|g| g.nadeshiko.next_cursor.clone());
    if cursor.is_some() {
        fetch_page(ui, state, cursor);
    }
}

pub fn preview_row(ui: &MainWindow, state: &SharedState, idx: i32) {
    let Some((cfg, http, ex)) = state.lock().ok().and_then(|g| {
        let all_idx = *g
            .nadeshiko
            .visible_indices
            .get(usize::try_from(idx).ok()?)?;
        let ex = g.nadeshiko.all_results.get(all_idx)?.clone();
        Some((g.cfg.clone(), Arc::clone(&g.http), ex))
    }) else {
        return;
    };
    ui.set_nadeshiko_error("".into());
    let weak = ui.as_weak();
    let target = ex.target_word.clone();
    super::audio::toggle(ui, state, super::audio::Source::Online(idx), async move {
        let url = ex.audio_url.ok_or("This example has no audio.")?;
        let dst = cfg
            .media_dir
            .join(format!("{}.opus", ex.identity.media_stem()));
        let cached = dst.clone();
        let valid = tokio::task::spawn_blocking(move || {
            crate::media::cache::ogg_opus_duration_ms(&cached).is_some()
        })
        .await
        .unwrap_or(false);
        if !valid {
            super::progress::push_nadeshiko_status(
                &weak,
                format!("Downloading & normalizing audio for \"{target}\"..."),
            );
            let timeout = std::time::Duration::from_secs(cfg.nadeshiko.effective_timeout_secs());
            fetch_and_normalize_audio(&http, &url, &dst, timeout)
                .await
                .map_err(|e| e.to_string())?;
        }
        super::progress::push_nadeshiko_status(&weak, String::new());
        Ok(super::audio::Clip::File(dst))
    });
}

pub fn select_row(ui: &MainWindow, state: &SharedState, idx: i32, mine_now: bool) {
    if idx < 0 {
        return;
    }
    let Some((rt, cfg, http, ex)) = state.lock().ok().and_then(|g| {
        let all_idx = *g.nadeshiko.visible_indices.get(idx as usize)?;
        let ex = g.nadeshiko.all_results.get(all_idx)?.clone();
        Some((g.runtime.clone(), g.cfg.clone(), Arc::clone(&g.http), ex))
    }) else {
        return;
    };
    close_drawer(ui, state);
    super::progress::set_mine_card_loading(
        ui,
        &format!("Loading online example · {}", ex.target_word),
        "Fetching surrounding dialogue context from Nadeshiko...",
    );
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    rt.spawn(async move {
        let mut selected = ex;
        if let crate::domain::ExampleIdentity::Online { ref segment_id, .. } = selected.identity {
            let provider = NadeshikoProvider::from_settings((*http).clone(), &cfg.nadeshiko, None);
            if let Ok(ctx) = provider.fetch_context(segment_id).await {
                selected.before_context = ctx.before;
                selected.after_context = ctx.after;
            }
        }
        if let Ok(mut g) = st.lock() {
            if let Some(session) = g.session.as_mut() {
                session.select_online_example(selected);
            }
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                if mine_now {
                    mining_ctrl::commit_mine_with_sense(&win, &st, None);
                } else {
                    mining_ctrl::load_active_card(&win, &st);
                }
            }
        });
    });
}

type SearchOutcome = (
    Vec<crate::domain::SentenceExample>,
    bool,
    bool,
    Option<String>,
);

fn apply_search_page(win: &MainWindow, st: &SharedState, res: Result<SearchOutcome, String>) {
    let (ranked, stale, has_more, next_cursor) = match res {
        Ok(tuple) => tuple,
        Err(err) => {
            win.set_nadeshiko_error(err.into());
            return;
        }
    };
    let rows = {
        let Ok(mut g) = st.lock() else {
            return;
        };
        let existing: HashSet<_> = g
            .nadeshiko
            .all_results
            .iter()
            .map(|e| e.identity.clone())
            .collect();
        for item in ranked {
            if !existing.contains(&item.identity) {
                g.nadeshiko.all_results.push(item);
            }
        }
        g.nadeshiko.stale_cache |= stale;
        g.nadeshiko.has_more = has_more;
        g.nadeshiko.next_cursor = next_cursor;
        win.set_nadeshiko_stale(g.nadeshiko.stale_cache);
        win.set_nadeshiko_has_more(has_more);
        let rows = refilter_locked(&mut g.nadeshiko);
        win.set_nadeshiko_filter(g.nadeshiko.filter.label().into());
        rows
    };
    win.set_nadeshiko_error(String::new().into());
    win.set_nadeshiko_rows(ModelRc::new(VecModel::from(rows)));
}

fn fetch_page(ui: &MainWindow, state: &SharedState, cursor: Option<String>) {
    let Some((rt, cfg, http, word, tok, request)) = state.lock().ok().map(|g| {
        (
            g.runtime.clone(),
            g.cfg.clone(),
            Arc::clone(&g.http),
            g.nadeshiko.target_word.clone(),
            g.tokenizer.clone(),
            Arc::clone(&g.nadeshiko.request),
        )
    }) else {
        return;
    };
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let label = if cursor.is_some() {
        format!("Loading more results for \"{word}\"...")
    } else {
        format!("Searching Nadeshiko for \"{word}\"...")
    };
    ui.set_nadeshiko_loading(true);
    ui.set_nadeshiko_status(label.into());
    let task_weak = weak.clone();
    rt.spawn(async move {
        let res = run_search(&cfg, &http, word, (cursor, tok), &task_weak).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                if !win.get_nadeshiko_open()
                    || !st
                        .lock()
                        .is_ok_and(|g| Arc::ptr_eq(&request, &g.nadeshiko.request))
                {
                    return;
                }
                win.set_nadeshiko_loading(false);
                win.set_nadeshiko_status(String::new().into());
                apply_search_page(&win, &st, res);
            }
        });
    });
}

async fn run_search(
    cfg: &crate::config::AppConfig,
    http: &Arc<reqwest::Client>,
    word: String,
    (cursor, tok): (Option<String>, Option<Arc<crate::nlp::JapaneseTokenizer>>),
    weak: &slint::Weak<MainWindow>,
) -> Result<SearchOutcome, String> {
    let db = Database::open(&cfg.db_path)
        .await
        .map_err(|e| e.to_string())?;
    let known = db.get_known_words().await.unwrap_or_default();
    let ignored = db.get_ignored_words().await.unwrap_or_default();
    let provider =
        NadeshikoProvider::from_settings((**http).clone(), &cfg.nadeshiko, Some(db.clone()));
    let page = provider
        .search(&SearchRequest {
            target_word: word.to_string(),
            query: word.to_string(),
            page_size: cfg.nadeshiko.effective_page_size(),
            cursor,
        })
        .await
        .map_err(|e| e.to_string())?;
    let _ = page.estimated_total;
    let _ = db.close().await;
    let prefer_i1 = cfg.nadeshiko.prefer_i1;
    let count = page.examples.len();
    let examples = match tok {
        Some(tokenizer) => {
            super::progress::push_nadeshiko_status(
                weak,
                format!("Ranking {count} result(s) by i+1 fit & audio quality..."),
            );
            tokio::task::spawn_blocking(move || {
                analyze_and_rank_examples(
                    page.examples,
                    &word,
                    &RankContext {
                        tokenizer: &tokenizer,
                        known_words: &known,
                        ignored_words: &ignored,
                        prefer_i1,
                    },
                )
            })
            .await
            .map_err(|err| err.to_string())?
        }
        None => page.examples,
    };
    Ok((
        examples,
        page.from_stale_cache,
        page.has_more,
        page.next_cursor,
    ))
}

fn refilter_locked(st: &mut crate::gui::state::NadeshikoState) -> Vec<OnlineRow> {
    st.visible_indices = st
        .all_results
        .iter()
        .enumerate()
        .filter_map(|(i, ex)| st.filter.matches(ex).then_some(i))
        .collect();
    if st.filter == crate::providers::nadeshiko::rank::OnlineFilter::Recommended
        && st.visible_indices.is_empty()
        && !st.all_results.is_empty()
    {
        st.filter = crate::providers::nadeshiko::rank::OnlineFilter::All;
        st.visible_indices = (0..st.all_results.len()).collect();
    }
    st.visible_indices
        .iter()
        .filter_map(|&i| st.all_results.get(i))
        .map(|ex| OnlineRow {
            sentence: ex.sentence.clone().into(),
            translation: ex.translation_en.clone().unwrap_or_default().into(),
            source: ex
                .source_title
                .clone()
                .unwrap_or_else(|| "Nadeshiko".into())
                .into(),
            difficulty: ex.difficulty_label().into(),
            score: format!("{:.2}", ex.quality_score).into(),
            has_audio: ex.audio_url.is_some(),
            has_image: ex.image_url.is_some(),
        })
        .collect()
}
