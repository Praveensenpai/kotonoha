use anyhow::Result;
use console::style;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::ai_batch::{
    collect_ai_results, finalize_or_abort_prefetched, prepare_ai_batch,
    prepare_ai_batch_background, AiBatchPreparation, AiCollectOutcome,
};
use super::media_preload::preload_batch_media;
use super::undo::{SessionCounters, UndoStack};
use crate::ai;
use crate::anki;
use crate::config::AppConfig;
use crate::db::Database;
use crate::domain::{CandidateGroup, CardDraft, ExampleIdentity};
use crate::media::clean_abandoned_temp_media;
use crate::miner::CandidateSentence;
use crate::nlp::JapaneseTokenizer;
use crate::ui::card_dashboard::enter_dashboard_terminal;
use crate::ui::TerminalUi;

mod actions;
mod dict_resolve;
mod handlers;
mod save;

use actions::run_card_turn;

#[derive(Debug, Default)]
pub struct MiningSessionOutcome {
    pub reached: usize,
    pub mined_words: HashSet<String>,
}

pub(super) struct SessionState {
    pub(super) groups: Vec<Vec<CandidateGroup>>,
    pub(super) drafts: HashMap<ExampleIdentity, CardDraft>,
    pub(super) ai_maps: HashMap<usize, HashMap<usize, ai::AiAnalysisResult>>,
    pub(super) undo_stack: UndoStack,
    pub(super) counters: SessionCounters,
    pub(super) batch_idx: usize,
    pub(super) card_idx: usize,
    pub(super) status_notice: Option<String>,
    pub(super) autoplay_next: bool,
    pub(super) known_words: HashSet<String>,
    pub(super) ignored_words: HashSet<String>,
}

impl SessionState {
    fn current_group_mut(&mut self) -> Option<&mut CandidateGroup> {
        self.groups.get_mut(self.batch_idx)?.get_mut(self.card_idx)
    }

    fn current_group(&self) -> Option<&CandidateGroup> {
        self.groups.get(self.batch_idx)?.get(self.card_idx)
    }

    fn current_ai(&self) -> Option<&ai::AiAnalysisResult> {
        self.ai_maps.get(&self.batch_idx)?.get(&self.card_idx)
    }

    fn batch_total(&self) -> usize {
        self.groups.get(self.batch_idx).map_or(0, Vec::len)
    }

    fn advance(&mut self) -> bool {
        if self.card_idx + 1 < self.batch_total() {
            self.card_idx += 1;
            true
        } else {
            false
        }
    }

    fn mined_words_remaining(&self) -> HashSet<String> {
        self.groups
            .iter()
            .flatten()
            .filter(|g| self.undo_stack.mined_card_count_for_word(&g.target_word) > 0)
            .map(|g| g.target_word.clone())
            .collect()
    }
}

pub(super) enum BatchExit {
    Finished,
    JumpBatch,
    Quit,
}

async fn auto_sync_unsynced_cards(
    cfg: &AppConfig,
    db: &Database,
    http_client: &reqwest::Client,
) -> Result<()> {
    let unsynced = db.get_cards_pending_anki_sync().await?;
    if unsynced.is_empty() {
        return Ok(());
    }
    if anki::anki_connected(http_client, &cfg.anki.connect_url).await {
        println!(" Auto-syncing mined cards to Anki...");
        if let Err(e) = anki::sync_to_anki(cfg, db).await {
            eprintln!(" Auto-sync error: {e}");
        }
    } else {
        println!(
            " Anki is not connected — {} card(s) saved locally in database.\n Run {} once Anki is open to push them.",
            unsynced.len(),
            style("kotonoha --sync").cyan()
        );
    }
    Ok(())
}

async fn prepare_batch_ai(
    prefetched: &mut Option<(usize, AiBatchPreparation)>,
    primary_batches: &[Vec<CandidateSentence>],
    batch_idx: usize,
    cfg: &mut AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
) -> Option<HashMap<usize, ai::AiAnalysisResult>> {
    let candidates = &primary_batches[batch_idx];
    let _ = db.clean_expired_ai_cache(cfg.ai.ai_cache_ttl_minutes).await;
    let prep = match prefetched.take() {
        Some((idx, p)) if idx == batch_idx => p,
        Some((idx, p)) => {
            finalize_or_abort_prefetched(p, &primary_batches[idx], cfg, db).await;
            prepare_ai_batch(candidates, cfg, db, http_client).await
        }
        None => prepare_ai_batch(candidates, cfg, db, http_client).await,
    };
    if !candidates.is_empty() {
        preload_batch_media(candidates, cfg, db, http_client).await;
    }
    match collect_ai_results(prep, candidates, cfg, db).await {
        AiCollectOutcome::Ready(map) => Some(map),
        AiCollectOutcome::Cancelled => None,
    }
}

async fn ensure_batch_ai(
    state: &mut SessionState,
    prefetched: &mut Option<(usize, AiBatchPreparation)>,
    primary_batches: &[Vec<CandidateSentence>],
    deps: (&mut AppConfig, &mut Database, &Arc<reqwest::Client>),
) -> bool {
    let b_idx = state.batch_idx;
    if let std::collections::hash_map::Entry::Vacant(e) = state.ai_maps.entry(b_idx) {
        if primary_batches.len() > 1 {
            println!(
                "\n Processing Batch {}/{} ({} candidates)...",
                b_idx + 1,
                primary_batches.len(),
                primary_batches[b_idx].len()
            );
        }
        let Some(ai_map) =
            prepare_batch_ai(prefetched, primary_batches, b_idx, deps.0, deps.1, deps.2).await
        else {
            return false;
        };
        e.insert(ai_map);
        if let Some(next_batch) = primary_batches.get(b_idx + 1) {
            let prep = prepare_ai_batch_background(next_batch, deps.0, deps.1, deps.2).await;
            *prefetched = Some((b_idx + 1, prep));
        }
    }
    true
}

pub async fn run_mining_loop(
    all_candidates: Vec<CandidateSentence>,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: reqwest::Client,
) -> Result<usize> {
    let groups = all_candidates
        .into_iter()
        .map(CandidateGroup::from_single)
        .collect();
    let outcome = run_mining_groups_loop(groups, cfg, db, http_client).await?;
    Ok(outcome.reached)
}

pub async fn run_mining_groups_loop(
    all_groups: Vec<CandidateGroup>,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: reqwest::Client,
) -> Result<MiningSessionOutcome> {
    let batch_size = cfg.default_card_limit.max(1);
    let total_groups = all_groups.len();
    let grouped_batches: Vec<Vec<CandidateGroup>> =
        all_groups.chunks(batch_size).map(|c| c.to_vec()).collect();
    let primary_batches: Vec<Vec<CandidateSentence>> = grouped_batches
        .iter()
        .map(|b| b.iter().map(|g| g.primary_candidate().clone()).collect())
        .collect();
    let mut active_cfg = cfg.clone();
    let http_client = Arc::new(http_client);
    let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
    let mut prefetched_next: Option<(usize, AiBatchPreparation)> = None;
    let mut state = init_session_state(grouped_batches, db).await;

    while state.batch_idx < primary_batches.len() {
        let ready = ensure_batch_ai(
            &mut state,
            &mut prefetched_next,
            &primary_batches,
            (&mut active_cfg, db, &http_client),
        )
        .await;
        if !ready {
            break;
        }
        let exit = run_batch_loop(&mut state, &active_cfg, db, &http_client, &tokenizer).await?;
        if !advance_after_batch(
            &mut state,
            exit,
            primary_batches.len(),
            total_groups,
            batch_size,
        )? {
            break;
        }
    }

    if let Some((idx, prep)) = prefetched_next.take() {
        finalize_or_abort_prefetched(prep, &primary_batches[idx], &mut active_cfg, db).await;
    }
    let _ = clean_abandoned_temp_media(&active_cfg.media_dir, 60);
    let mined_words = state.mined_words_remaining();
    println!(
        "\n Mining session finished! Mined {} card(s).\n",
        state.counters.mined
    );
    auto_sync_unsynced_cards(&active_cfg, db, &http_client).await?;
    Ok(MiningSessionOutcome {
        reached: state.counters.reached,
        mined_words,
    })
}

async fn init_session_state(groups: Vec<Vec<CandidateGroup>>, db: &Database) -> SessionState {
    SessionState {
        groups,
        drafts: HashMap::new(),
        ai_maps: HashMap::new(),
        undo_stack: UndoStack::default(),
        counters: SessionCounters::default(),
        batch_idx: 0,
        card_idx: 0,
        status_notice: None,
        autoplay_next: true,
        known_words: db.get_known_words().await.unwrap_or_default(),
        ignored_words: db.get_ignored_words().await.unwrap_or_default(),
    }
}

async fn run_batch_loop(
    state: &mut SessionState,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
    tokenizer: &JapaneseTokenizer,
) -> Result<BatchExit> {
    let (mut terminal, _guard) = enter_dashboard_terminal()?;
    loop {
        if let Some(exit) =
            run_card_turn(&mut terminal, state, cfg, db, http_client, tokenizer).await?
        {
            return Ok(exit);
        }
    }
}

fn advance_after_batch(
    state: &mut SessionState,
    exit: BatchExit,
    total_batches: usize,
    total_groups: usize,
    batch_size: usize,
) -> Result<bool> {
    match exit {
        BatchExit::Quit => Ok(false),
        BatchExit::JumpBatch => Ok(true),
        BatchExit::Finished => {
            let next = state.batch_idx + 1;
            let remaining = total_groups.saturating_sub(next * batch_size);
            if next >= total_batches
                || !TerminalUi::ask_next_batch(next + 1, total_batches, remaining)?
            {
                return Ok(false);
            }
            state.batch_idx = next;
            state.card_idx = 0;
            Ok(true)
        }
    }
}
