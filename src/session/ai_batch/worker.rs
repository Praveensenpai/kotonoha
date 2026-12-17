use anyhow::Result;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::task::JoinHandle;

use crate::ai;
use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::{self, DictionaryService, LookupLimits};

pub(super) type CardTarget = (
    usize,
    String,
    String,
    String,
    Option<String>,
    Vec<String>,
    Vec<String>,
);

struct ResolvedCardInput {
    card_index: usize,
    sentence: String,
    target_word: String,
    target_reading: String,
    candidates: Vec<dict::LookupResult>,
    series_title: Option<String>,
    before_context: Vec<String>,
    after_context: Vec<String>,
}

pub(super) struct AiTaskParams {
    pub(super) cfg: AppConfig,
    pub(super) client: Arc<reqwest::Client>,
    pub(super) db: Database,
    pub(super) card_targets: Vec<CardTarget>,
}

async fn lookup_single_card_candidates(
    target: CardTarget,
    semaphore: Arc<tokio::sync::Semaphore>,
    client: Arc<reqwest::Client>,
    db: Database,
    limits: LookupLimits,
) -> ResolvedCardInput {
    let (idx, sentence, target_word, target_reading, series_title, before_ctx, after_ctx) = target;
    let target_for_lookup = target_word.clone();
    let mut candidates = match tokio::time::timeout(std::time::Duration::from_secs(4), async move {
        let _permit = semaphore.acquire().await;
        DictionaryService::lookup_all_candidates_cached(
            &client,
            Some(&db),
            &target_for_lookup,
            limits,
        )
        .await
    })
    .await
    {
        Ok(Ok(res)) => res,
        _ => Vec::new(),
    };

    dict::sort_candidates_for_context(&mut candidates, &target_word, &target_reading);
    ResolvedCardInput {
        card_index: idx,
        sentence,
        target_word,
        target_reading,
        candidates,
        series_title,
        before_context: before_ctx,
        after_context: after_ctx,
    }
}

async fn resolve_chunk_inputs(
    chunk: &[CardTarget],
    client: &Arc<reqwest::Client>,
    db: &Database,
    limits: LookupLimits,
) -> Vec<ResolvedCardInput> {
    let semaphore = Arc::new(tokio::sync::Semaphore::new(10));
    let mut lookup_futures = Vec::new();

    for target in chunk {
        let sem = Arc::clone(&semaphore);
        let client = Arc::clone(client);
        let db_for_cand = db.clone();
        let owned_target = target.clone();
        lookup_futures.push(tokio::spawn(lookup_single_card_candidates(
            owned_target,
            sem,
            client,
            db_for_cand,
            limits,
        )));
    }

    let mut batch_inputs_owned = Vec::new();
    for fut in lookup_futures {
        if let Ok(item) = fut.await {
            batch_inputs_owned.push(item);
        }
    }
    batch_inputs_owned
}

fn build_card_inputs(owned: &[ResolvedCardInput]) -> Vec<ai::CardBatchInput<'_>> {
    owned
        .iter()
        .map(|item| ai::CardBatchInput {
            card_index: item.card_index,
            sentence: item.sentence.as_str(),
            target_word: item.target_word.as_str(),
            target_reading: item.target_reading.as_str(),
            candidates: item.candidates.as_slice(),
            series_title: item.series_title.as_deref(),
            before_context: item.before_context.as_slice(),
            after_context: item.after_context.as_slice(),
        })
        .collect()
}

struct ChunkRunner {
    cfg: AppConfig,
    client: Arc<reqwest::Client>,
    db: Database,
    sem: Arc<tokio::sync::Semaphore>,
    cf_exhausted: Arc<AtomicBool>,
}

async fn run_single_chunk(
    chunk: Vec<CardTarget>,
    mut runner: ChunkRunner,
) -> Result<ai::BatchAnalysisOutcome> {
    let _permit = runner.sem.acquire().await;
    if runner.cf_exhausted.load(Ordering::Relaxed) {
        runner.cfg.ai.mark_cloudflare_exhausted_today();
    }
    let limits = LookupLimits {
        max_senses: runner.cfg.dict.max_definition_senses,
        max_glosses: runner.cfg.dict.max_glosses_per_sense,
    };
    let owned = resolve_chunk_inputs(&chunk, &runner.client, &runner.db, limits).await;
    let inputs = build_card_inputs(&owned);
    let outcome =
        ai::UnifiedAiService::analyze_batch_quiet(&runner.client, &runner.cfg, &inputs).await?;
    if outcome.cloudflare_quota_exhausted {
        runner.cf_exhausted.store(true, Ordering::Relaxed);
    }
    Ok(outcome)
}

fn push_unique_warning(all_warnings: &mut Vec<String>, warning: String) {
    if !all_warnings.contains(&warning) {
        all_warnings.push(warning);
    }
}

async fn collect_chunk_handles(
    handles: Vec<JoinHandle<Result<ai::BatchAnalysisOutcome>>>,
    cfg: &mut AppConfig,
    last_model_used: &mut String,
) -> (Vec<ai::AiAnalysisResult>, Vec<String>, bool) {
    let mut all_results = Vec::new();
    let mut all_warnings = Vec::new();
    let mut cf_exhausted = false;
    for handle in handles {
        match handle.await {
            Ok(Ok(mut outcome)) => {
                cf_exhausted |= outcome.cloudflare_quota_exhausted;
                cfg.ai.promote_model(&outcome.model_used);
                *last_model_used = outcome.model_used;
                all_results.append(&mut outcome.results);
                for warning in outcome.warnings {
                    push_unique_warning(&mut all_warnings, warning);
                }
            }
            Ok(Err(e)) => push_unique_warning(
                &mut all_warnings,
                format!(" ⚠️ AI batch analysis error: {e}"),
            ),
            Err(e) => {
                push_unique_warning(&mut all_warnings, format!(" ⚠️ AI chunk task error: {e}"))
            }
        }
    }
    (all_results, all_warnings, cf_exhausted)
}

pub(super) fn spawn_ai_batch_task(
    mut params: AiTaskParams,
) -> JoinHandle<Result<ai::BatchAnalysisOutcome>> {
    tokio::spawn(async move {
        let primary = params.cfg.ai.active_providers().into_iter().next();
        let has_cf_primary = primary == Some(crate::config::AiProvider::Cloudflare);
        let has_groq_primary = primary == Some(crate::config::AiProvider::Groq);
        let mut last_model_used = params.cfg.ai.primary_provider_label();
        let configured_batch = params.cfg.ai.ai_batch_size.max(1);
        let ai_batch_size = if has_cf_primary || has_groq_primary {
            configured_batch.min(4)
        } else {
            configured_batch
        };
        let chunk_sem = Arc::new(tokio::sync::Semaphore::new(if has_cf_primary {
            3
        } else {
            1
        }));
        let cf_exhausted_flag = Arc::new(AtomicBool::new(false));
        let handles = params
            .card_targets
            .chunks(ai_batch_size)
            .map(|chunk| {
                let runner = ChunkRunner {
                    cfg: params.cfg.clone(),
                    client: Arc::clone(&params.client),
                    db: params.db.clone(),
                    sem: Arc::clone(&chunk_sem),
                    cf_exhausted: Arc::clone(&cf_exhausted_flag),
                };
                tokio::spawn(run_single_chunk(chunk.to_vec(), runner))
            })
            .collect();

        let (all_results, all_warnings, cf_exhausted) =
            collect_chunk_handles(handles, &mut params.cfg, &mut last_model_used).await;

        Ok(ai::BatchAnalysisOutcome {
            results: all_results,
            model_used: last_model_used,
            warnings: all_warnings,
            cloudflare_quota_exhausted: cf_exhausted,
        })
    })
}
