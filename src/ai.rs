use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::Duration;

mod agy;
mod gemini;
pub mod grammar;
mod opencode;
mod prompt;

use agy::AgyAiService;
#[cfg(test)]
use gemini::parse_gemini_response;
pub use gemini::{GeminiAiService, GeminiRequestOptions};
use opencode::OpenCodeAiService;
#[cfg(test)]
use prompt::build_prompt;
use prompt::clean_json_text;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiAnalysisResult {
    pub card_index: usize,
    pub recommended_candidate_index: Option<usize>,
    pub recommended_sense_index: Option<usize>,
    pub recommended_reading: Option<String>,
    pub parsing_warning: Option<String>,
    pub custom_definition_suggestion: Option<String>,
    pub explanation: Option<String>,
    pub english_natural: Option<String>,
    pub english_literal: Option<String>,
    pub kannada_natural: Option<String>,
    pub kannada_literal: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchAiAnalysisResponse {
    pub results: Vec<AiAnalysisResult>,
}

#[derive(Debug, Clone, Default)]
pub struct BatchAnalysisOutcome {
    pub results: Vec<AiAnalysisResult>,
    pub model_used: String,
    pub warnings: Vec<String>,
}

pub struct CardBatchInput<'a> {
    pub card_index: usize,
    pub sentence: &'a str,
    pub target_word: &'a str,
    pub target_reading: &'a str,
    pub candidates: &'a [crate::dict::LookupResult],
    pub series_title: Option<&'a str>,
    pub before_context: &'a [String],
    pub after_context: &'a [String],
}

pub fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub(super) enum AttemptFailure {
    Retryable { reason: String, error: String },
    Fatal(anyhow::Error),
}

pub struct UnifiedAiService;

impl UnifiedAiService {
    pub async fn analyze_batch(
        client: &reqwest::Client,
        cfg: &crate::config::AppConfig,
        cards: &[CardBatchInput<'_>],
    ) -> Result<BatchAnalysisOutcome> {
        Self::analyze_batch_with_mode(client, cfg, cards, false).await
    }

    pub async fn analyze_batch_quiet(
        client: &reqwest::Client,
        cfg: &crate::config::AppConfig,
        cards: &[CardBatchInput<'_>],
    ) -> Result<BatchAnalysisOutcome> {
        Self::analyze_batch_with_mode(client, cfg, cards, true).await
    }

    async fn analyze_batch_with_mode(
        client: &reqwest::Client,
        cfg: &crate::config::AppConfig,
        cards: &[CardBatchInput<'_>],
        buffer_warnings: bool,
    ) -> Result<BatchAnalysisOutcome> {
        if cards.is_empty() {
            return Ok(BatchAnalysisOutcome {
                results: Vec::new(),
                model_used: cfg.ai.primary_provider_label(),
                warnings: Vec::new(),
            });
        }
        let mut warnings = Vec::new();
        if cfg.ai.has_agy_cli() {
            let res = AgyAiService::analyze_batch(
                &cfg.ai.agy_model,
                &cfg.ai.agy_effort,
                cards,
                Vec::new(),
            )
            .await;
            match res {
                Ok(outcome) if !outcome.results.is_empty() => return Ok(outcome),
                Ok(_) => warnings.push("AGY returned empty results; falling back.".into()),
                Err(err) => warnings.push(format!("AGY failed ({err}); falling back.")),
            }
        }
        let ctx = FallbackCtx {
            client,
            cfg,
            cards,
            buffer_warnings,
        };
        Self::run_fallback_providers(&ctx, warnings).await
    }

    async fn run_fallback_providers(
        ctx: &FallbackCtx<'_, '_>,
        mut warnings: Vec<String>,
    ) -> Result<BatchAnalysisOutcome> {
        let has_oc = ctx.cfg.ai.has_opencode_cli();
        let has_gm = ctx.cfg.ai.has_valid_gemini_key();
        match (has_oc, has_gm) {
            (true, true) => race_opencode_and_gemini(ctx, warnings).await,
            (true, false) => {
                OpenCodeAiService::analyze_batch(&ctx.cfg.ai.opencode_model, ctx.cards, warnings)
                    .await
            }
            (false, true) => run_gemini_provider(ctx, warnings).await,
            (false, false) => {
                if let Some(last_warn) = warnings.pop() {
                    anyhow::bail!("{last_warn}");
                }
                anyhow::bail!(
                    "No AI provider available (install agy/opencode or set GEMINI_API_KEY)"
                )
            }
        }
    }
}

struct FallbackCtx<'a, 'b> {
    client: &'a reqwest::Client,
    cfg: &'a crate::config::AppConfig,
    cards: &'a [CardBatchInput<'b>],
    buffer_warnings: bool,
}

async fn run_gemini_provider(
    ctx: &FallbackCtx<'_, '_>,
    mut warnings: Vec<String>,
) -> Result<BatchAnalysisOutcome> {
    let Some(ref api_key) = ctx.cfg.ai.gemini_api_key else {
        anyhow::bail!("Gemini API key not configured");
    };
    let opts = GeminiRequestOptions {
        base_url: GeminiAiService::DEFAULT_BASE_URL,
        api_key,
        model: &ctx.cfg.ai.gemini_model,
        fallback_models: &ctx.cfg.ai.fallback_models,
        retry_delays: GeminiAiService::DEFAULT_RETRY_DELAYS,
        request_timeout: GeminiAiService::DEFAULT_REQUEST_TIMEOUT,
        buffer_warnings: ctx.buffer_warnings,
    };
    let mut outcome = GeminiAiService::analyze_batch_internal(ctx.client, &opts, ctx.cards).await?;
    if !warnings.is_empty() {
        warnings.extend(outcome.warnings);
        outcome.warnings = warnings;
    }
    Ok(outcome)
}

async fn race_opencode_and_gemini(
    ctx: &FallbackCtx<'_, '_>,
    mut warnings: Vec<String>,
) -> Result<BatchAnalysisOutcome> {
    let oc_fut =
        OpenCodeAiService::analyze_batch(&ctx.cfg.ai.opencode_model, ctx.cards, Vec::new());
    let gm_fut = run_gemini_provider(ctx, Vec::new());
    tokio::pin!(oc_fut);
    tokio::pin!(gm_fut);

    let mut oc_done = false;
    let mut gm_done = false;
    while !(oc_done && gm_done) {
        let (provider, res) = tokio::select! {
            res = &mut oc_fut, if !oc_done => { oc_done = true; ("OpenCode", res) }
            res = &mut gm_fut, if !gm_done => { gm_done = true; ("Gemini", res) }
        };
        if let Some(outcome) = handle_race_branch(provider, res, &mut warnings) {
            return Ok(outcome);
        }
    }
    anyhow::bail!("{}", warnings.join(" "))
}

fn handle_race_branch(
    provider: &str,
    res: Result<BatchAnalysisOutcome>,
    warnings: &mut Vec<String>,
) -> Option<BatchAnalysisOutcome> {
    match res {
        Ok(mut outcome) if !outcome.results.is_empty() => {
            if !warnings.is_empty() {
                warnings.extend(outcome.warnings);
                outcome.warnings = std::mem::take(warnings);
            }
            Some(outcome)
        }
        Ok(_) => {
            warnings.push(format!("{provider} returned empty results."));
            None
        }
        Err(err) => {
            warnings.push(format!("{provider} failed ({err})."));
            None
        }
    }
}

pub(super) fn parse_analysis_results(text: &str) -> Result<Vec<AiAnalysisResult>> {
    let cleaned = clean_json_text(text);
    let value: serde_json::Value = serde_json::from_str(&cleaned)?;
    let mut parsed: BatchAiAnalysisResponse = serde_json::from_value(value)?;
    for res in &mut parsed.results {
        if let Some(cand_idx) = res.recommended_candidate_index {
            if cand_idx > 0 {
                res.recommended_candidate_index = Some(cand_idx - 1);
            }
        }
        if let Some(sense_idx) = res.recommended_sense_index {
            if sense_idx > 0 {
                res.recommended_sense_index = Some(sense_idx - 1);
            }
        }
    }
    Ok(parsed.results)
}

pub fn build_cache_model_order(ai_cfg: &crate::config::AiSettings) -> Vec<String> {
    let mut models = Vec::new();
    let agy_model = ai_cfg.agy_model.trim();
    if ai_cfg.enable_agy && !agy_model.is_empty() {
        models.push(format!("AGY ({agy_model})"));
    }
    let opencode_model = ai_cfg.opencode_model.trim();
    if ai_cfg.enable_opencode && !opencode_model.is_empty() {
        models.push(format!("OpenCode ({opencode_model})"));
    }
    for gemini_model in build_model_rotation(&ai_cfg.gemini_model, &ai_cfg.fallback_models) {
        if !models.iter().any(|existing| existing == &gemini_model) {
            models.push(gemini_model);
        }
    }
    models
}

/// Builds a deduplicated sequence of Gemini models starting with `primary`.
pub fn build_model_rotation(primary: &str, fallbacks: &[String]) -> Vec<String> {
    let mut models = Vec::new();
    let trimmed_primary = primary.trim();
    if !trimmed_primary.is_empty() {
        models.push(trimmed_primary.to_string());
    }
    for candidate in fallbacks {
        let trimmed = candidate.trim();
        if !trimmed.is_empty() && !models.iter().any(|existing| existing == trimmed) {
            models.push(trimmed.to_string());
        }
    }
    if models.is_empty() {
        models.push("gemini-3.5-flash-lite".to_string());
    }
    models
}

pub(super) fn format_timeout(timeout: Duration) -> String {
    let secs = timeout.as_secs();
    if secs >= 1 && timeout.subsec_millis() == 0 {
        format!("{secs}s")
    } else {
        format!("{}ms", timeout.as_millis())
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod timeout_tests;
