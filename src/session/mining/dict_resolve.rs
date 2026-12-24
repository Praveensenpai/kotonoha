use anyhow::Result;
use std::sync::Arc;

use crate::ai;
use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::{self, DictionaryService, LookupLimits, LookupResult};
use crate::miner::CandidateSentence;

pub(super) struct ResolvedCardDict {
    pub(super) dict_info: LookupResult,
    pub(super) all_candidates: Vec<LookupResult>,
}

pub(super) async fn resolve_card_dict(
    cand: &CandidateSentence,
    ai_analysis: Option<&ai::AiAnalysisResult>,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
) -> Result<ResolvedCardDict> {
    const RAW_SENSE_LIMIT: usize = 12;
    let limits = LookupLimits {
        max_senses: cfg.dict.max_definition_senses.max(RAW_SENSE_LIMIT),
        max_glosses: cfg.dict.max_glosses_per_sense,
    };
    let mut all_candidates = DictionaryService::lookup_all_candidates_cached(
        http_client,
        Some(db),
        &cand.target_word,
        limits,
    )
    .await
    .unwrap_or_default();
    dict::sort_candidates_for_context(&mut all_candidates, &cand.target_word, &cand.target_reading);

    let mut dict_info =
        resolve_initial_dict_info(cand, cfg, db, &all_candidates, RAW_SENSE_LIMIT).await?;
    apply_ai_gloss_or_candidate(ai_analysis, &mut dict_info, &all_candidates);
    align_contextual_reading(cand, &mut dict_info, cfg, db, &all_candidates).await;

    Ok(ResolvedCardDict {
        dict_info,
        all_candidates,
    })
}

async fn resolve_initial_dict_info(
    cand: &CandidateSentence,
    cfg: &AppConfig,
    db: &mut Database,
    all_candidates: &[LookupResult],
    raw_sense_limit: usize,
) -> Result<LookupResult> {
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
            if let Some(first) = all_candidates.first() {
                cache_if_valid(db, &cand.target_word, first).await?;
                (
                    first.reading.clone(),
                    first.definition.clone(),
                    first.pitch_accent.clone(),
                )
            } else {
                let res = DictionaryService::lookup_with_db(
                    db,
                    &cand.target_word,
                    LookupLimits {
                        max_senses: cfg.dict.max_definition_senses.max(raw_sense_limit),
                        max_glosses: cfg.dict.max_glosses_per_sense,
                    },
                )
                .await?;
                cache_if_valid(db, &res.expression, &res).await?;
                (res.reading, res.definition, res.pitch_accent)
            }
        }
    };

    Ok(LookupResult {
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

async fn cache_if_valid(db: &Database, key: &str, res: &LookupResult) -> Result<()> {
    if !dict::is_placeholder_definition(&res.definition)
        && res.definition != "No dictionary definition found"
    {
        db.cache_definition(key, &res.reading, &res.definition, &res.pitch_accent)
            .await?;
    }
    Ok(())
}

fn apply_ai_gloss_or_candidate(
    ai_analysis: Option<&ai::AiAnalysisResult>,
    dict_info: &mut LookupResult,
    candidates: &[LookupResult],
) {
    let Some(res) = ai_analysis else {
        return;
    };

    if let Some(ref custom_sug) = res.custom_definition_suggestion {
        dict_info.definition = format!("1. [AI Suggestion] {}", custom_sug);
    } else if let Some(cand_idx) = res.recommended_candidate_index {
        apply_recommended_candidate(cand_idx, res.recommended_sense_index, dict_info, candidates);
    }

    if let Some(ref rec_reading) = res.recommended_reading {
        if !rec_reading.trim().is_empty() {
            dict_info.reading = rec_reading.trim().to_string();
        }
    }
}

fn apply_recommended_candidate(
    cand_idx: usize,
    sense_idx: Option<usize>,
    dict_info: &mut LookupResult,
    candidates: &[LookupResult],
) {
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

async fn align_contextual_reading(
    cand: &CandidateSentence,
    dict_info: &mut LookupResult,
    cfg: &AppConfig,
    db: &mut Database,
    all_cands: &[LookupResult],
) {
    if cand.target_reading.is_empty() {
        return;
    }
    let context_hint = dict::context_hint(&cand.sentence.text, &cand.target_word);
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
