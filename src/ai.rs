use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::Duration;

mod cloudflare;
mod gemini;
mod groq;
mod prompt;

pub use cloudflare::{CloudflareAiService, CloudflareRequestOptions};
#[cfg(test)]
use gemini::parse_gemini_response;
pub use gemini::{GeminiAiService, GeminiRequestOptions};
pub use groq::{GroqAiService, GroqRequestOptions};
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
    pub cloudflare_quota_exhausted: bool,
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

pub(super) struct DispatchEndpoints<'a> {
    pub cloudflare_base_url: &'a str,
    pub groq_base_url: &'a str,
    pub gemini_base_url: &'a str,
    pub cloudflare_retry_delays: &'a [u64],
    pub groq_retry_delays: &'a [u64],
    pub gemini_retry_delays: &'a [u64],
    pub request_timeout: Duration,
    pub buffer_warnings: bool,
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
        let endpoints = DispatchEndpoints {
            cloudflare_base_url: CloudflareAiService::DEFAULT_BASE_URL,
            groq_base_url: GroqAiService::DEFAULT_BASE_URL,
            gemini_base_url: GeminiAiService::DEFAULT_BASE_URL,
            cloudflare_retry_delays: CloudflareAiService::DEFAULT_RETRY_DELAYS,
            groq_retry_delays: GroqAiService::DEFAULT_RETRY_DELAYS,
            gemini_retry_delays: GeminiAiService::DEFAULT_RETRY_DELAYS,
            request_timeout: CloudflareAiService::DEFAULT_REQUEST_TIMEOUT,
            buffer_warnings,
        };
        Self::analyze_with_endpoints(client, cfg, cards, &endpoints).await
    }

    pub(super) async fn analyze_with_endpoints(
        client: &reqwest::Client,
        cfg: &crate::config::AppConfig,
        cards: &[CardBatchInput<'_>],
        endpoints: &DispatchEndpoints<'_>,
    ) -> Result<BatchAnalysisOutcome> {
        if cards.is_empty() {
            return Ok(BatchAnalysisOutcome {
                results: Vec::new(),
                model_used: cfg.ai.primary_provider_label(),
                warnings: Vec::new(),
                cloudflare_quota_exhausted: false,
            });
        }

        let providers = cfg.ai.active_providers();
        if providers.is_empty() {
            anyhow::bail!(
                "No AI provider available (set CLOUDFLARE_API_TOKEN, GROQ_API_KEY, or GEMINI_API_KEY)"
            );
        }

        let mut fallback_warnings = Vec::new();
        let mut cf_quota_exhausted = false;
        for (idx, &provider) in providers.iter().enumerate() {
            let next_provider = providers.get(idx + 1).copied();
            match dispatch_provider(provider, client, cfg, cards, endpoints).await {
                Ok(mut outcome) => {
                    if !fallback_warnings.is_empty() {
                        fallback_warnings.extend(outcome.warnings);
                        outcome.warnings = fallback_warnings;
                    }
                    outcome.cloudflare_quota_exhausted |= cf_quota_exhausted;
                    return Ok(outcome);
                }
                Err(e) => {
                    let is_cf_quota = provider == crate::config::AiProvider::Cloudflare
                        && e.to_string().contains(cloudflare::DAILY_QUOTA_SUMMARY);
                    cf_quota_exhausted |= is_cf_quota;
                    let Some(next) = next_provider else {
                        return Err(e);
                    };
                    let suffix = if is_cf_quota { " until 00:00 UTC" } else { "" };
                    let msg = format!(
                        " ⚠️ {} skipped ({e}) — using {}{suffix}.",
                        cfg.ai.provider_label(provider),
                        cfg.ai.provider_label(next)
                    );
                    if endpoints.buffer_warnings {
                        fallback_warnings.push(msg);
                    } else {
                        eprintln!("{msg}");
                    }
                }
            }
        }

        anyhow::bail!("No AI provider succeeded")
    }
}

async fn dispatch_provider(
    provider: crate::config::AiProvider,
    client: &reqwest::Client,
    cfg: &crate::config::AppConfig,
    cards: &[CardBatchInput<'_>],
    endpoints: &DispatchEndpoints<'_>,
) -> Result<BatchAnalysisOutcome> {
    match provider {
        crate::config::AiProvider::Cloudflare => {
            call_cloudflare(client, cfg, cards, endpoints).await
        }
        crate::config::AiProvider::Groq => call_groq(client, cfg, cards, endpoints).await,
        crate::config::AiProvider::Gemini => call_gemini(client, cfg, cards, endpoints).await,
    }
}

async fn call_cloudflare(
    client: &reqwest::Client,
    cfg: &crate::config::AppConfig,
    cards: &[CardBatchInput<'_>],
    endpoints: &DispatchEndpoints<'_>,
) -> Result<BatchAnalysisOutcome> {
    let (Some(acct_id), Some(token)) = (
        cfg.ai.cloudflare_account_id.as_ref(),
        cfg.ai.cloudflare_api_token.as_ref(),
    ) else {
        anyhow::bail!("Cloudflare credentials missing");
    };
    let opts = CloudflareRequestOptions {
        base_url: endpoints.cloudflare_base_url,
        account_id: acct_id,
        api_token: token,
        model: &cfg.ai.cloudflare_model,
        retry_delays: endpoints.cloudflare_retry_delays,
        request_timeout: endpoints.request_timeout,
        buffer_warnings: endpoints.buffer_warnings,
    };
    CloudflareAiService::analyze_batch_internal(client, &opts, cards).await
}

async fn call_groq(
    client: &reqwest::Client,
    cfg: &crate::config::AppConfig,
    cards: &[CardBatchInput<'_>],
    endpoints: &DispatchEndpoints<'_>,
) -> Result<BatchAnalysisOutcome> {
    let Some(ref groq_key) = cfg.ai.groq_api_key else {
        anyhow::bail!("Groq API key missing");
    };
    let opts = GroqRequestOptions {
        base_url: endpoints.groq_base_url,
        api_key: groq_key,
        model: &cfg.ai.groq_model,
        retry_delays: endpoints.groq_retry_delays,
        request_timeout: endpoints.request_timeout,
        buffer_warnings: endpoints.buffer_warnings,
    };
    GroqAiService::analyze_batch_internal(client, &opts, cards).await
}

async fn call_gemini(
    client: &reqwest::Client,
    cfg: &crate::config::AppConfig,
    cards: &[CardBatchInput<'_>],
    endpoints: &DispatchEndpoints<'_>,
) -> Result<BatchAnalysisOutcome> {
    let Some(ref api_key) = cfg.ai.gemini_api_key else {
        anyhow::bail!("Gemini API key missing");
    };
    let opts = GeminiRequestOptions {
        base_url: endpoints.gemini_base_url,
        api_key,
        model: &cfg.ai.gemini_model,
        fallback_models: &cfg.ai.fallback_models,
        retry_delays: endpoints.gemini_retry_delays,
        request_timeout: endpoints
            .request_timeout
            .min(GeminiAiService::DEFAULT_REQUEST_TIMEOUT),
        buffer_warnings: endpoints.buffer_warnings,
    };
    GeminiAiService::analyze_batch_internal(client, &opts, cards).await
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
    for provider in ai_cfg.provider_dispatch_order() {
        match provider {
            crate::config::AiProvider::Cloudflare if ai_cfg.has_valid_cloudflare_key() => {
                push_unique_model(&mut models, &ai_cfg.cloudflare_model);
            }
            crate::config::AiProvider::Groq if ai_cfg.has_valid_groq_key() => {
                push_unique_model(&mut models, &ai_cfg.groq_model);
            }
            crate::config::AiProvider::Gemini => {
                for m in build_model_rotation(&ai_cfg.gemini_model, &ai_cfg.fallback_models) {
                    push_unique_model(&mut models, &m);
                }
            }
            _ => {}
        }
    }
    models
}

fn push_unique_model(models: &mut Vec<String>, model: &str) {
    let trimmed = model.trim();
    if !trimmed.is_empty() && !models.iter().any(|existing| existing == trimmed) {
        models.push(trimmed.to_string());
    }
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
mod cloudflare_tests;
#[cfg(test)]
mod groq_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timeout_tests;
