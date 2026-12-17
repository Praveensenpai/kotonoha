use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::task::JoinHandle;

use crate::ai;
use crate::config::AppConfig;
use crate::db::Database;
use crate::miner::CandidateSentence;

mod waiter;
mod worker;

use waiter::{wait_for_ai_task, WaitOutcome};
use worker::{spawn_ai_batch_task, AiTaskParams};

pub enum AiCollectOutcome {
    Ready(HashMap<usize, ai::AiAnalysisResult>),
    Cancelled,
}

pub struct AiBatchPreparation {
    pub cached_results: Vec<ai::AiAnalysisResult>,
    pub task_handle: Option<JoinHandle<Result<ai::BatchAnalysisOutcome>>>,
    pub prefetched: bool,
    pub started_at: std::time::Instant,
}

async fn lookup_cached_ai_for_candidate(
    db: &Database,
    cand: &CandidateSentence,
    models: &[String],
    card_index: usize,
    ttl_minutes: usize,
) -> Option<ai::AiAnalysisResult> {
    for model in models {
        if let Ok(Some(cached_res)) = db
            .get_cached_ai_analysis(crate::db::GetCachedAiParams {
                sentence: &cand.sentence.text,
                target_word: &cand.target_word,
                model,
                card_index,
                ttl_minutes,
            })
            .await
        {
            return Some(cached_res);
        }
    }
    None
}

pub async fn prepare_ai_batch(
    candidates_to_process: &[CandidateSentence],
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) -> AiBatchPreparation {
    prepare_ai_batch_with_mode(candidates_to_process, cfg, db, http_client, false).await
}

pub async fn prepare_ai_batch_background(
    candidates_to_process: &[CandidateSentence],
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) -> AiBatchPreparation {
    prepare_ai_batch_with_mode(candidates_to_process, cfg, db, http_client, true).await
}

async fn prepare_ai_batch_with_mode(
    candidates_to_process: &[CandidateSentence],
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
    quiet: bool,
) -> AiBatchPreparation {
    let mut cached_results = Vec::new();
    let mut uncached_card_targets = Vec::new();
    let cache_models = ai::build_cache_model_order(&cfg.ai);

    if cfg.ai.enable_ai {
        for (idx, cand) in candidates_to_process.iter().enumerate() {
            if let Some(cached_res) = lookup_cached_ai_for_candidate(
                db,
                cand,
                &cache_models,
                idx,
                cfg.ai.ai_cache_ttl_minutes,
            )
            .await
            {
                cached_results.push(cached_res);
            } else {
                uncached_card_targets.push((
                    idx,
                    cand.sentence.text.clone(),
                    cand.target_word.clone(),
                    cand.target_reading.clone(),
                    cand.series_title.clone(),
                    cand.before_context.clone(),
                    cand.after_context.clone(),
                ));
            }
        }
    }

    let task_handle =
        if cfg.ai.enable_ai && cfg.ai.has_valid_api_key() && !uncached_card_targets.is_empty() {
            Some(spawn_ai_batch_task(AiTaskParams {
                cfg: cfg.clone(),
                client: Arc::clone(http_client),
                db: db.clone(),
                card_targets: uncached_card_targets,
            }))
        } else {
            None
        };

    AiBatchPreparation {
        cached_results,
        task_handle,
        prefetched: quiet,
        started_at: std::time::Instant::now(),
    }
}

fn record_provider_state(cfg: &mut AppConfig, outcome: &ai::BatchAnalysisOutcome) {
    if outcome.cloudflare_quota_exhausted && cfg.ai.mark_cloudflare_exhausted_today() {
        if let Err(e) = AppConfig::persist_cloudflare_exhausted_today() {
            eprintln!(" ⚠️ Could not persist Cloudflare quota state: {e}");
        }
    }
    if !outcome.results.is_empty() {
        record_winning_model(cfg, &outcome.model_used);
    }
}

fn record_winning_model(cfg: &mut AppConfig, model_used: &str) {
    if !cfg.ai.promote_model(model_used) {
        return;
    }
    if let Err(e) = AppConfig::persist_ai_model_order(model_used) {
        eprintln!(" ⚠️ Could not persist Gemini model preference: {e}");
    } else {
        println!(
            " 🔀 Promoted {} as primary Gemini model for future runs.",
            model_used
        );
    }
}

async fn cache_fresh_ai_results(
    candidates: &[CandidateSentence],
    fresh_results: &[ai::AiAnalysisResult],
    model_used: &str,
    db: &Database,
) {
    for res in fresh_results {
        let Some(cand) = candidates.get(res.card_index) else {
            continue;
        };
        let _ = db
            .cache_ai_analysis(&cand.sentence.text, &cand.target_word, model_used, res)
            .await;
    }
}

fn index_results(results: Vec<ai::AiAnalysisResult>) -> HashMap<usize, ai::AiAnalysisResult> {
    results.into_iter().map(|r| (r.card_index, r)).collect()
}

pub async fn finalize_or_abort_prefetched(
    prep: AiBatchPreparation,
    candidates: &[CandidateSentence],
    cfg: &mut AppConfig,
    db: &Database,
) {
    let Some(handle) = prep.task_handle else {
        return;
    };
    if !handle.is_finished() {
        handle.abort();
        return;
    }
    if let Ok(Ok(outcome)) = handle.await {
        record_provider_state(cfg, &outcome);
        if !outcome.results.is_empty() {
            cache_fresh_ai_results(candidates, &outcome.results, &outcome.model_used, db).await;
        }
    }
}

struct OutcomePrintArgs<'a> {
    cached_count: usize,
    prefetched: bool,
    elapsed: f64,
    candidates: &'a [CandidateSentence],
}

async fn apply_completed_outcome(
    outcome: ai::BatchAnalysisOutcome,
    cached_results: Vec<ai::AiAnalysisResult>,
    args: OutcomePrintArgs<'_>,
    cfg: &mut AppConfig,
    db: &Database,
) -> HashMap<usize, ai::AiAnalysisResult> {
    for warning in &outcome.warnings {
        eprintln!("{warning}");
    }
    record_provider_state(cfg, &outcome);
    let fresh_results = outcome.results;
    let model_used = outcome.model_used;
    let mode_label = if args.prefetched {
        "prefetched in background: "
    } else {
        ""
    };
    println!(
        " ✔ [4/4] AI analysis ready ({}{} from cache, {} fetched from API via {} in {:.2}s).",
        mode_label,
        args.cached_count,
        fresh_results.len(),
        model_used,
        args.elapsed
    );

    println!();

    cache_fresh_ai_results(args.candidates, &fresh_results, &model_used, db).await;

    let mut merged = cached_results;
    merged.extend(fresh_results);
    index_results(merged)
}

pub async fn collect_ai_results(
    prep: AiBatchPreparation,
    candidates: &[CandidateSentence],
    cfg: &mut AppConfig,
    db: &Database,
) -> AiCollectOutcome {
    let cached_count = prep.cached_results.len();
    let Some(task_handle) = prep.task_handle else {
        if cached_count > 0 {
            let elapsed = prep.started_at.elapsed().as_secs_f64();
            println!(
                " ✔ Gemini AI analysis ready (all {} card(s) loaded from cache in {:.2}s).\n",
                cached_count, elapsed
            );
        }
        return AiCollectOutcome::Ready(index_results(prep.cached_results));
    };

    let wait_start = std::time::Instant::now();
    let was_finished = task_handle.is_finished();

    let provider_label = cfg.ai.primary_provider_label();
    match wait_for_ai_task(task_handle, &provider_label, prep.prefetched).await {
        WaitOutcome::Finished(Ok(Ok(outcome))) => {
            let elapsed = if prep.prefetched && !was_finished {
                wait_start.elapsed().as_secs_f64()
            } else {
                prep.started_at.elapsed().as_secs_f64()
            };
            let args = OutcomePrintArgs {
                cached_count,
                prefetched: prep.prefetched,
                elapsed,
                candidates,
            };
            AiCollectOutcome::Ready(
                apply_completed_outcome(outcome, prep.cached_results, args, cfg, db).await,
            )
        }
        WaitOutcome::Finished(Ok(Err(e))) => {
            let elapsed = prep.started_at.elapsed().as_secs_f64();
            eprintln!(" ⚠️ AI batch analysis failed after {:.2}s: {e}\n", elapsed);
            AiCollectOutcome::Ready(index_results(prep.cached_results))
        }
        WaitOutcome::Finished(Err(e)) => {
            eprintln!(" ⚠️ AI task join error: {e}\n");
            AiCollectOutcome::Ready(index_results(prep.cached_results))
        }
        WaitOutcome::Skipped => {
            println!(
                " ⏭ Skipped AI analysis — continuing with dictionary definitions ({cached_count} from cache).\n"
            );
            AiCollectOutcome::Ready(index_results(prep.cached_results))
        }
        WaitOutcome::Cancelled => {
            println!(" 🚫 Cancelled AI analysis. Finishing mining session...\n");
            AiCollectOutcome::Cancelled
        }
    }
}

#[cfg(test)]
mod tests;
