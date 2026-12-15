use anyhow::Result;
use std::sync::Arc;

use crate::ai;
use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::{self, DictionaryService, LookupLimits};
use crate::miner::CandidateSentence;

pub(super) async fn resolve_dict_info(
    cand: &CandidateSentence,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
) -> Result<dict::LookupResult> {
    const RAW_SENSE_LIMIT: usize = 12;
    let context_hint = dict::context_hint(&cand.sentence.text, &cand.target_word);
    let cached = db.get_cached_definition(&cand.target_word).await?;
    let needs_context_refresh = context_hint.is_some_and(|hint| {
        cached
            .as_ref()
            .is_some_and(|res| !dict::has_contextual_sense(&res.1, hint))
    });
    let (reading, raw_definition, pitch_accent) = match (cached, needs_context_refresh) {
        (Some(res), false) => res,
        (_, true) | (None, false) => {
            fetch_and_cache_definition(cand, cfg, db, http_client, RAW_SENSE_LIMIT).await?
        }
    };

    Ok(dict::LookupResult {
        expression: cand.target_word.clone(),
        reading,
        definition: dict::format_contextual_definition(
            &raw_definition,
            context_hint,
            cfg.dict.max_definition_senses,
            cfg.dict.max_glosses_per_sense,
        ),
        pitch_accent,
    })
}

async fn fetch_and_cache_definition(
    cand: &CandidateSentence,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
    raw_sense_limit: usize,
) -> Result<(String, String, String)> {
    let mut cands = DictionaryService::lookup_all_candidates_cached(
        http_client,
        Some(db),
        &cand.target_word,
        LookupLimits {
            max_senses: cfg.dict.max_definition_senses.max(raw_sense_limit),
            max_glosses: cfg.dict.max_glosses_per_sense,
        },
    )
    .await
    .unwrap_or_default();

    dict::sort_candidates_for_context(&mut cands, &cand.target_word, &cand.target_reading);

    if let Some(first) = cands.into_iter().next() {
        cache_if_valid(db, &cand.target_word, &first).await?;
        return Ok((first.reading, first.definition, first.pitch_accent));
    }

    let res = DictionaryService::lookup_with_limits(
        http_client,
        &cand.target_word,
        cfg.dict.max_definition_senses.max(raw_sense_limit),
        cfg.dict.max_glosses_per_sense,
    )
    .await?;
    cache_if_valid(db, &res.expression, &res).await?;
    Ok((res.reading, res.definition, res.pitch_accent))
}

async fn cache_if_valid(db: &Database, key: &str, res: &dict::LookupResult) -> Result<()> {
    if !dict::is_placeholder_definition(&res.definition)
        && res.definition != "No dictionary definition found"
    {
        db.cache_definition(key, &res.reading, &res.definition, &res.pitch_accent)
            .await?;
    }
    Ok(())
}

pub(super) async fn apply_ai_gloss_or_candidate(
    ai_analysis: Option<&ai::AiAnalysisResult>,
    dict_info: &mut dict::LookupResult,
    cand: &CandidateSentence,
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) {
    let Some(res) = ai_analysis else {
        return;
    };

    if let Some(ref custom_sug) = res.custom_definition_suggestion {
        dict_info.definition = format!("1. [AI Suggestion] {}", custom_sug);
    } else if let Some(cand_idx) = res.recommended_candidate_index {
        apply_recommended_candidate(
            cand_idx,
            res.recommended_sense_index,
            dict_info,
            cand,
            cfg,
            db,
            http_client,
        )
        .await;
    }

    if let Some(ref rec_reading) = res.recommended_reading {
        if !rec_reading.trim().is_empty() {
            dict_info.reading = rec_reading.trim().to_string();
        }
    }
}

async fn apply_recommended_candidate(
    cand_idx: usize,
    sense_idx: Option<usize>,
    dict_info: &mut dict::LookupResult,
    cand: &CandidateSentence,
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) {
    let mut candidates = DictionaryService::lookup_all_candidates_cached(
        http_client,
        Some(db),
        &cand.target_word,
        LookupLimits {
            max_senses: cfg.dict.max_definition_senses,
            max_glosses: cfg.dict.max_glosses_per_sense,
        },
    )
    .await
    .unwrap_or_default();

    dict::sort_candidates_for_context(&mut candidates, &cand.target_word, &cand.target_reading);

    let Some(rec_cand) = candidates.get(cand_idx) else {
        return;
    };
    let mut rec_def = rec_cand.definition.clone();
    if let Some(s_idx) = sense_idx {
        let senses = dict::parse_senses(&rec_def);
        if let Some(s) = senses.get(s_idx) {
            rec_def = s.clone();
        }
    }
    *dict_info = rec_cand.clone();
    dict_info.definition = rec_def;
}

pub(super) async fn align_contextual_reading(
    cand: &CandidateSentence,
    dict_info: &mut dict::LookupResult,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
) {
    if cand.target_reading.is_empty() {
        return;
    }
    let context_hint = dict::context_hint(&cand.sentence.text, &cand.target_word);
    let mut all_cands = DictionaryService::lookup_all_candidates_cached(
        http_client,
        Some(db),
        &cand.target_word,
        LookupLimits {
            max_senses: cfg.dict.max_definition_senses,
            max_glosses: cfg.dict.max_glosses_per_sense,
        },
    )
    .await
    .unwrap_or_default();

    dict::sort_candidates_for_context(&mut all_cands, &cand.target_word, &cand.target_reading);

    let Some(matched_cand) = all_cands.iter().find(|c| c.reading == cand.target_reading) else {
        if dict_info.reading != cand.target_reading && dict_info.expression == cand.target_word {
            dict_info.reading = cand.target_reading.clone();
        }
        return;
    };

    let current_def = dict_info.definition.clone();
    *dict_info = matched_cand.clone();
    if current_def.starts_with("1. [AI Suggestion]") {
        dict_info.definition = current_def;
        return;
    }

    dict_info.definition = dict::format_contextual_definition(
        &dict_info.definition,
        context_hint,
        cfg.dict.max_definition_senses,
        cfg.dict.max_glosses_per_sense,
    );
    let _ = db
        .cache_definition(
            &cand.target_word,
            &dict_info.reading,
            &dict_info.definition,
            &dict_info.pitch_accent,
        )
        .await;
}
