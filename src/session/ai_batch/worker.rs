use anyhow::Result;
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

pub(super) fn spawn_ai_batch_task(
    mut params: AiTaskParams,
) -> JoinHandle<Result<ai::BatchAnalysisOutcome>> {
    tokio::spawn(async move {
        let mut all_results = Vec::new();
        let mut all_warnings = Vec::new();
        let mut last_model_used = if params.cfg.ai.has_valid_cloudflare_key() {
            params.cfg.ai.cloudflare_model.clone()
        } else if params.cfg.ai.has_valid_groq_key() {
            params.cfg.ai.groq_model.clone()
        } else {
            params.cfg.ai.gemini_model.clone()
        };
        let configured_batch = params.cfg.ai.ai_batch_size.max(1);
        let ai_batch_size =
            if !params.cfg.ai.has_valid_cloudflare_key() && params.cfg.ai.has_valid_groq_key() {
                configured_batch.min(4)
            } else {
                configured_batch
            };
        let limits = LookupLimits {
            max_senses: params.cfg.dict.max_definition_senses,
            max_glosses: params.cfg.dict.max_glosses_per_sense,
        };

        for chunk in params.card_targets.chunks(ai_batch_size) {
            let owned = resolve_chunk_inputs(chunk, &params.client, &params.db, limits).await;
            let inputs = build_card_inputs(&owned);
            let res =
                ai::UnifiedAiService::analyze_batch_quiet(&params.client, &params.cfg, &inputs)
                    .await;

            match res {
                Ok(mut outcome) => {
                    params.cfg.ai.promote_model(&outcome.model_used);
                    last_model_used = outcome.model_used;
                    all_results.append(&mut outcome.results);
                    for warning in outcome.warnings {
                        if !all_warnings.contains(&warning) {
                            all_warnings.push(warning);
                        }
                    }
                }
                Err(e) => {
                    let msg = format!(" ⚠️ AI batch analysis error: {e}");
                    if !all_warnings.contains(&msg) {
                        all_warnings.push(msg);
                    }
                }
            }
        }

        Ok(ai::BatchAnalysisOutcome {
            results: all_results,
            model_used: last_model_used,
            warnings: all_warnings,
        })
    })
}
