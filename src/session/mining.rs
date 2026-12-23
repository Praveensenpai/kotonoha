use anyhow::Result;
use console::style;
use std::sync::Arc;

use super::ai_batch::{
    collect_ai_results, finalize_or_abort_prefetched, prepare_ai_batch,
    prepare_ai_batch_background, AiBatchPreparation, AiCollectOutcome,
};
use super::card_actions::{handle_card_interaction, CardActionContext, CardActionResult};
use super::media_preload::preload_batch_media;
use crate::ai;
use crate::anki;
use crate::config::AppConfig;
use crate::db::Database;
use crate::miner::CandidateSentence;
use crate::ui::TerminalUi;

mod dict_resolve;

use dict_resolve::{align_contextual_reading, apply_ai_gloss_or_candidate, resolve_dict_info};

#[derive(Default)]
struct MiningStats {
    mined: usize,
    known: usize,
    skipped: usize,
    ignored: usize,
    reached: usize,
}

async fn take_or_prepare_batch_ai(
    prefetched: &mut Option<(usize, AiBatchPreparation)>,
    batch_chunks: &[Vec<CandidateSentence>],
    batch_idx: usize,
    ctx: &mut (&mut AppConfig, &mut Database, &Arc<reqwest::Client>),
) -> AiBatchPreparation {
    match prefetched.take() {
        Some((idx, prep)) if idx == batch_idx => prep,
        Some((idx, prep)) => {
            finalize_or_abort_prefetched(prep, &batch_chunks[idx], ctx.0, ctx.1).await;
            prepare_ai_batch(&batch_chunks[batch_idx], ctx.0, ctx.1, ctx.2).await
        }
        None => prepare_ai_batch(&batch_chunks[batch_idx], ctx.0, ctx.1, ctx.2).await,
    }
}

impl MiningStats {
    fn record_action(&mut self, action: CardActionResult) -> bool {
        match action {
            CardActionResult::Mined => {
                self.mined += 1;
                self.reached += 1;
            }
            CardActionResult::Known => {
                self.known += 1;
                self.reached += 1;
            }
            CardActionResult::UnmarkedKnown => self.reached += 1,
            CardActionResult::Ignored => {
                self.ignored += 1;
                self.reached += 1;
            }
            CardActionResult::Skipped => {
                self.skipped += 1;
                self.reached += 1;
            }
            CardActionResult::Quit => return true,
        }
        false
    }
}

async fn mine_batch_cards(
    candidates: &[CandidateSentence],
    ai_results_map: &std::collections::HashMap<usize, ai::AiAnalysisResult>,
    stats: &mut MiningStats,
    ctx_deps: &mut (&AppConfig, &mut Database, &Arc<reqwest::Client>),
) -> Result<bool> {
    let total_cards = candidates.len();
    let (cfg, db, http_client) = ctx_deps;

    for (idx, cand) in candidates.iter().enumerate() {
        let mut dict_info = resolve_dict_info(cand, cfg, db, http_client).await?;
        let ai_analysis = ai_results_map.get(&idx);

        apply_ai_gloss_or_candidate(ai_analysis, &mut dict_info, cand, cfg, db, http_client).await;
        align_contextual_reading(cand, &mut dict_info, cfg, db, http_client).await;

        let is_ai_selected = ai_analysis.is_some_and(|r| {
            r.custom_definition_suggestion.is_some()
                || r.recommended_candidate_index.is_some()
                || r.recommended_sense_index.is_some()
        });

        let action = handle_card_interaction(CardActionContext {
            card_idx: idx,
            total_cards,
            mined_count: stats.mined,
            known_count: stats.known,
            skipped_count: stats.skipped,
            ignored_count: stats.ignored,
            cand,
            dict_info: &mut dict_info,
            ai_analysis,
            is_ai_selected,
            video_path: &cand.video_path,
            cfg,
            db,
            http_client,
        })
        .await?;
        if stats.record_action(action) {
            return Ok(true);
        }
    }

    Ok(false)
}

async fn auto_sync_unsynced_cards(cfg: &AppConfig, db: &Database) -> Result<()> {
    let unsynced = db.get_cards_pending_anki_sync().await?;
    if unsynced.is_empty() {
        return Ok(());
    }
    if anki::anki_connected(&cfg.anki.connect_url).await {
        println!(" 🔄 Auto-syncing mined cards to Anki...");
        if let Err(e) = anki::sync_to_anki(cfg, db).await {
            eprintln!(" ❌ Auto-sync error: {e}");
        }
    } else {
        println!(
            " ⚠ Anki is not connected — {} card(s) saved locally in database.\n   Run {} once Anki is open to push them.",
            unsynced.len(),
            style("kotonoha --sync").cyan()
        );
    }
    Ok(())
}

async fn prepare_current_batch_ai_map(
    prefetched: &mut Option<(usize, AiBatchPreparation)>,
    batch_chunks: &[Vec<CandidateSentence>],
    batch_idx: usize,
    deps: &mut (&mut AppConfig, &mut Database, &Arc<reqwest::Client>),
) -> Option<std::collections::HashMap<usize, ai::AiAnalysisResult>> {
    let candidates = &batch_chunks[batch_idx];
    let _ = deps
        .1
        .clean_expired_ai_cache(deps.0.ai.ai_cache_ttl_minutes)
        .await;

    let ai_prep = take_or_prepare_batch_ai(prefetched, batch_chunks, batch_idx, deps).await;
    if !candidates.is_empty() {
        preload_batch_media(candidates, deps.0, deps.1, deps.2).await;
    }
    match collect_ai_results(ai_prep, candidates, deps.0, deps.1).await {
        AiCollectOutcome::Ready(map) => Some(map),
        AiCollectOutcome::Cancelled => None,
    }
}

fn print_batch_banner(batch_idx: usize, total_batches: usize, count: usize, remaining: usize) {
    if total_batches <= 1 {
        return;
    }
    println!(
        "\n 📦 Processing Batch {}/{} ({} candidates in batch, {} lines remaining)...",
        batch_idx + 1,
        total_batches,
        count,
        remaining
    );
}

fn should_continue_after_batch(
    batch_idx: usize,
    total_batches: usize,
    remaining_lines: usize,
) -> Result<bool> {
    if batch_idx + 1 >= total_batches {
        return Ok(true);
    }
    if TerminalUi::ask_next_batch(batch_idx + 2, total_batches, remaining_lines)? {
        return Ok(true);
    }
    println!(
        " 🚪 Finishing mining session after Batch {}/{}.",
        batch_idx + 1,
        total_batches
    );
    Ok(false)
}

async fn prefetch_next_batch_ai(
    batch_chunks: &[Vec<CandidateSentence>],
    batch_idx: usize,
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) -> Option<(usize, AiBatchPreparation)> {
    let next_idx = batch_idx + 1;
    let next_batch = batch_chunks.get(next_idx)?;
    let prep = prepare_ai_batch_background(next_batch, cfg, db, http_client).await;
    Some((next_idx, prep))
}

pub async fn run_mining_loop(
    all_candidates: Vec<CandidateSentence>,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: reqwest::Client,
) -> Result<usize> {
    let batch_size = cfg.default_card_limit.max(1);
    let total_all_candidates = all_candidates.len();
    let batch_chunks: Vec<Vec<_>> = all_candidates
        .chunks(batch_size)
        .map(|c| c.to_vec())
        .collect();
    let total_batches = batch_chunks.len();

    let mut active_cfg = cfg.clone();
    let http_client = Arc::new(http_client);
    let mut stats = MiningStats::default();
    let mut prefetched_next: Option<(usize, AiBatchPreparation)> = None;

    for batch_idx in 0..total_batches {
        let candidates = &batch_chunks[batch_idx];
        let remaining = total_all_candidates.saturating_sub((batch_idx + 1) * batch_size);
        print_batch_banner(batch_idx, total_batches, candidates.len(), remaining);

        let mut deps = (&mut active_cfg, &mut *db, &http_client);
        let Some(ai_results_map) =
            prepare_current_batch_ai_map(&mut prefetched_next, &batch_chunks, batch_idx, &mut deps)
                .await
        else {
            break;
        };

        prefetched_next =
            prefetch_next_batch_ai(&batch_chunks, batch_idx, &active_cfg, db, &http_client).await;

        let mut card_deps = (&active_cfg, &mut *db, &http_client);
        let user_quit =
            mine_batch_cards(candidates, &ai_results_map, &mut stats, &mut card_deps).await?;
        if user_quit || !should_continue_after_batch(batch_idx, total_batches, remaining)? {
            break;
        }
    }

    if let Some((idx, prep)) = prefetched_next.take() {
        finalize_or_abort_prefetched(prep, &batch_chunks[idx], &mut active_cfg, db).await;
    }

    println!(
        "\n🎉 Mining session finished! Mined {} cards.\n",
        stats.mined
    );
    auto_sync_unsynced_cards(&active_cfg, db).await?;
    Ok(stats.reached)
}
