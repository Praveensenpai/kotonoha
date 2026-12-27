use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

use super::DashboardTerminal;
use crate::config::AppConfig;
use crate::db::Database;
use crate::domain::{ExampleIdentity, SentenceExample};
use crate::media::MediaExtractor;
use crate::nlp::JapaneseTokenizer;
use crate::providers::nadeshiko::media::fetch_and_normalize_audio;
use crate::providers::nadeshiko::rank::{analyze_and_rank_examples, OnlineFilter, RankContext};
use crate::providers::nadeshiko::NadeshikoProvider;
use crate::providers::{SearchPage, SearchRequest, SentenceProvider};
use crate::ui::card_dashboard::kill_and_reap;
use crate::ui::card_dashboard::online_browser::{
    handle_online_browser_key, render_online_browser, OnlineBrowserOutcome, OnlineBrowserState,
};

type SearchTask = JoinHandle<Result<SearchPage, String>>;
type AudioTask = JoinHandle<Result<PathBuf, String>>;

pub enum OnlineOverlayResult {
    Cancelled,
    Selected(SentenceExample),
    MineDirectly(SentenceExample),
}

pub struct OnlineOverlayDeps<'a> {
    pub cfg: &'a AppConfig,
    pub db: &'a Database,
    pub http_client: &'a Arc<reqwest::Client>,
    pub tokenizer: &'a JapaneseTokenizer,
    pub known_words: &'a HashSet<String>,
    pub ignored_words: &'a HashSet<String>,
}

struct OnlineTasks {
    search: Option<SearchTask>,
    audio: Option<AudioTask>,
    player: Option<std::process::Child>,
}

impl Drop for OnlineTasks {
    fn drop(&mut self) {
        if let Some(h) = self.search.take() {
            h.abort();
        }
        if let Some(h) = self.audio.take() {
            h.abort();
        }
        kill_and_reap(&mut self.player);
    }
}

async fn poll_tasks(
    tasks: &mut OnlineTasks,
    state: &mut OnlineBrowserState,
    deps: &OnlineOverlayDeps<'_>,
) -> bool {
    let mut changed = false;
    if tasks.search.as_ref().is_some_and(JoinHandle::is_finished) {
        if let Some(h) = tasks.search.take() {
            apply_search_result(state, h.await, deps);
            changed = true;
        }
    }
    if tasks.audio.as_ref().is_some_and(JoinHandle::is_finished) {
        if let Some(h) = tasks.audio.take() {
            apply_audio_result(h.await, &mut tasks.player, state);
            changed = true;
        }
    }
    if tasks
        .player
        .as_mut()
        .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
    {
        tasks.player = None;
        state.previewing = false;
        changed = true;
    }
    changed
}

fn apply_audio_result(
    res: Result<Result<PathBuf, String>, tokio::task::JoinError>,
    player: &mut Option<std::process::Child>,
    state: &mut OnlineBrowserState,
) {
    match res {
        Ok(Ok(path)) => {
            kill_and_reap(player);
            *player = MediaExtractor::play_preview_audio(&path);
            state.previewing = player.is_some();
            state.status_msg = None;
        }
        Ok(Err(err)) => {
            state.previewing = false;
            state.status_msg = Some(format!("Audio preview failed: {err}"));
        }
        Err(err) => {
            state.previewing = false;
            state.status_msg = Some(format!("Audio task failed: {err}"));
        }
    }
}

fn start_preview(
    tasks: &mut OnlineTasks,
    state: &mut OnlineBrowserState,
    provider: &NadeshikoProvider,
    deps: &OnlineOverlayDeps<'_>,
) {
    if state.previewing {
        kill_and_reap(&mut tasks.player);
        state.previewing = false;
        return;
    }
    let Some(ex) = state.selected_example() else {
        return;
    };
    let Some(url) = ex.audio_url.clone() else {
        state.status_msg = Some("No audio available for this example.".to_string());
        return;
    };
    if let Some(h) = tasks.audio.take() {
        h.abort();
    }
    let dest = deps
        .cfg
        .media_dir
        .join(format!("{}.opus", ex.identity.media_stem()));
    let client = (**deps.http_client).clone();
    let timeout = provider.timeout();
    state.status_msg = Some("Downloading audio preview...".to_string());
    tasks.audio = Some(tokio::spawn(async move {
        if dest.exists() {
            return Ok(dest);
        }
        fetch_and_normalize_audio(&client, &url, &dest, timeout)
            .await
            .map_err(|e| e.to_string())
    }));
}

async fn attach_context(provider: &NadeshikoProvider, mut ex: SentenceExample) -> SentenceExample {
    if let ExampleIdentity::Online { ref segment_id, .. } = ex.identity {
        if let Ok(ctx) = provider.fetch_context(segment_id).await {
            ex.before_context = ctx.before;
            ex.after_context = ctx.after;
        }
    }
    ex
}

async fn handle_online_outcome(
    outcome: OnlineBrowserOutcome,
    tasks: &mut OnlineTasks,
    state: &mut OnlineBrowserState,
    provider: &NadeshikoProvider,
    deps: &OnlineOverlayDeps<'_>,
) -> Option<OnlineOverlayResult> {
    match outcome {
        OnlineBrowserOutcome::Continue => None,
        OnlineBrowserOutcome::Close => Some(OnlineOverlayResult::Cancelled),
        OnlineBrowserOutcome::Select(ex) => Some(OnlineOverlayResult::Selected(
            attach_context(provider, ex).await,
        )),
        OnlineBrowserOutcome::Mine(ex) => Some(OnlineOverlayResult::MineDirectly(
            attach_context(provider, ex).await,
        )),
        OnlineBrowserOutcome::LoadMore if state.has_more && tasks.search.is_none() => {
            state.loading = true;
            state.status_msg = Some("Loading next page...".to_string());
            tasks.search = Some(spawn_search(
                provider.clone(),
                state,
                deps.cfg.nadeshiko.effective_page_size(),
                state.next_cursor.clone(),
            ));
            None
        }
        OnlineBrowserOutcome::LoadMore => None,
        OnlineBrowserOutcome::PreviewSelected => {
            start_preview(tasks, state, provider, deps);
            None
        }
    }
}

pub async fn run_online_browser_overlay(
    terminal: &mut DashboardTerminal,
    target_word: &str,
    target_reading: &str,
    deps: &OnlineOverlayDeps<'_>,
) -> Result<OnlineOverlayResult> {
    let provider = NadeshikoProvider::from_settings(
        (**deps.http_client).clone(),
        &deps.cfg.nadeshiko,
        Some(deps.db.clone()),
    );
    let mut state = OnlineBrowserState::new(
        target_word.to_string(),
        target_reading.to_string(),
        target_word.to_string(),
    );
    let mut tasks = OnlineTasks {
        search: Some(spawn_search(
            provider.clone(),
            &state,
            deps.cfg.nadeshiko.effective_page_size(),
            None,
        )),
        audio: None,
        player: None,
    };
    let mut dirty = true;

    loop {
        if poll_tasks(&mut tasks, &mut state, deps).await {
            dirty = true;
        }
        if dirty {
            terminal.draw(|f| render_online_browser(f, f.area(), &state))?;
            dirty = false;
        }
        let Some(outcome) = poll_online_key(&mut state, &mut dirty)? else {
            continue;
        };
        dirty = true;
        if let Some(res) =
            handle_online_outcome(outcome, &mut tasks, &mut state, &provider, deps).await
        {
            return Ok(res);
        }
    }
}

fn poll_online_key(
    state: &mut OnlineBrowserState,
    dirty: &mut bool,
) -> Result<Option<OnlineBrowserOutcome>> {
    if !event::poll(Duration::from_millis(60))? {
        return Ok(None);
    }
    match event::read()? {
        Event::Resize(_, _) => {
            *dirty = true;
            Ok(None)
        }
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            Ok(Some(handle_online_browser_key(state, key.code)))
        }
        _ => Ok(None),
    }
}

fn spawn_search(
    provider: NadeshikoProvider,
    state: &OnlineBrowserState,
    page_size: usize,
    cursor: Option<String>,
) -> SearchTask {
    let req = SearchRequest {
        target_word: state.target_word.clone(),
        query: state.query.clone(),
        page_size,
        cursor,
    };
    tokio::spawn(async move { provider.search(&req).await.map_err(|e| e.to_string()) })
}

fn apply_search_result(
    state: &mut OnlineBrowserState,
    res: Result<Result<SearchPage, String>, tokio::task::JoinError>,
    deps: &OnlineOverlayDeps<'_>,
) {
    state.loading = false;
    let page = match res {
        Ok(Ok(p)) => p,
        Ok(Err(err)) => {
            state.error_msg = Some(err);
            state.status_msg = None;
            return;
        }
        Err(err) => {
            state.error_msg = Some(format!("Search task failed: {err}"));
            state.status_msg = None;
            return;
        }
    };
    state.from_stale_cache |= page.from_stale_cache;
    state.has_more = page.has_more;
    state.next_cursor = page.next_cursor;
    state.estimated_total = page.estimated_total;
    let ranked = analyze_and_rank_examples(
        page.examples,
        &state.target_word,
        &RankContext {
            tokenizer: deps.tokenizer,
            known_words: deps.known_words,
            ignored_words: deps.ignored_words,
            prefer_i1: deps.cfg.nadeshiko.prefer_i1,
        },
    );
    let existing_ids: HashSet<_> = state
        .all_results
        .iter()
        .map(|e| e.identity.clone())
        .collect();
    for ex in ranked {
        if !existing_ids.contains(&ex.identity) {
            state.all_results.push(ex);
        }
    }
    state.refilter();
    if state.visible_indices.is_empty() && !state.all_results.is_empty() {
        state.filter = OnlineFilter::All;
        state.refilter();
    }
    state.status_msg = None;
    state.error_msg = None;
}
