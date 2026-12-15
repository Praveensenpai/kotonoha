use anyhow::Result;
use serde::{Deserialize, Serialize};

mod prompt;

#[cfg(test)]
use prompt::build_prompt;
use prompt::{build_gemini_payload, clean_json_text};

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

#[derive(Debug, Clone)]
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

pub struct GeminiAiService;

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
                model_used: cfg.ai.gemini_model.clone(),
                warnings: Vec::new(),
            });
        }

        if let Some(ref api_key) = cfg.ai.gemini_api_key {
            if cfg.ai.has_valid_gemini_key() {
                let opts = GeminiRequestOptions {
                    base_url: GeminiAiService::DEFAULT_BASE_URL,
                    api_key,
                    model: &cfg.ai.gemini_model,
                    fallback_models: &cfg.ai.fallback_models,
                    retry_delays: GeminiAiService::DEFAULT_RETRY_DELAYS,
                    buffer_warnings,
                };
                return GeminiAiService::analyze_batch_internal(client, &opts, cards).await;
            }
        }

        anyhow::bail!("No AI provider available (Gemini API key not configured or invalid)")
    }
}

fn parse_gemini_response(body: serde_json::Value) -> Result<Vec<AiAnalysisResult>> {
    let text = body["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid response structure from Gemini"))?;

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

pub struct GeminiRequestOptions<'a> {
    pub base_url: &'a str,
    pub api_key: &'a str,
    pub model: &'a str,
    pub fallback_models: &'a [String],
    pub retry_delays: &'a [u64],
    pub buffer_warnings: bool,
}

enum AttemptFailure {
    Retryable { reason: String, error: String },
    Fatal(anyhow::Error),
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

fn build_generate_url(base_url: &str, model: &str, api_key: &str) -> String {
    format!(
        "{}/v1beta/models/{}:generateContent?key={}",
        base_url.trim_end_matches('/'),
        urlencoding::encode(model),
        urlencoding::encode(api_key)
    )
}

async fn send_gemini_attempt(
    client: &reqwest::Client,
    url: &str,
    payload: &serde_json::Value,
    has_fallbacks: bool,
) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
    let resp = match client.post(url).json(payload).send().await {
        Ok(r) => r,
        Err(e) => {
            return Err(AttemptFailure::Retryable {
                reason: "Network error".to_string(),
                error: e.to_string(),
            });
        }
    };

    if resp.status().is_success() {
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AttemptFailure::Fatal(e.into()))?;
        return parse_gemini_response(body).map_err(AttemptFailure::Fatal);
    }

    let status = resp.status();
    let err_text = resp.text().await.unwrap_or_default();
    let is_rate_limit = status.as_u16() == 429;
    let is_model_unavailable = status.as_u16() == 404 && has_fallbacks;
    let error = if is_rate_limit {
        "Gemini API rate limit exceeded (429 Too Many Requests)".to_string()
    } else {
        format!("Gemini API error ({status}): {err_text}")
    };

    if !is_rate_limit && !status.is_server_error() && !is_model_unavailable {
        return Err(AttemptFailure::Fatal(anyhow::anyhow!("{error}")));
    }

    Err(AttemptFailure::Retryable {
        reason: format!("{status}"),
        error,
    })
}

struct RetryLogContext<'a> {
    attempt: usize,
    delays: &'a [u64],
    current_model: &'a str,
    next_model: &'a str,
    reason: &'a str,
}

async fn wait_for_retry(ctx: RetryLogContext<'_>, buffered_warnings: Option<&mut Vec<String>>) {
    let Some(&delay) = ctx.delays.get(ctx.attempt - 1) else {
        return;
    };
    let msg = format!(
        " ⚠️ Gemini API request failed on {} ({}). Retrying with {} in {delay}s (attempt {}/{})...",
        ctx.current_model,
        ctx.reason,
        ctx.next_model,
        ctx.attempt,
        ctx.delays.len()
    );
    if let Some(warnings) = buffered_warnings {
        warnings.push(msg);
    } else {
        eprintln!("{msg}");
    }
    if delay > 0 {
        tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
    }
}

impl GeminiAiService {
    pub const DEFAULT_RETRY_DELAYS: &'static [u64] = &[1, 2, 3, 4, 5];
    pub const DEFAULT_BASE_URL: &'static str = "https://generativelanguage.googleapis.com";

    pub async fn analyze_batch_internal(
        client: &reqwest::Client,
        opts: &GeminiRequestOptions<'_>,
        cards: &[CardBatchInput<'_>],
    ) -> Result<BatchAnalysisOutcome> {
        if cards.is_empty() {
            return Ok(BatchAnalysisOutcome {
                results: Vec::new(),
                model_used: opts.model.to_string(),
                warnings: Vec::new(),
            });
        }

        let models = build_model_rotation(opts.model, opts.fallback_models);
        let payload = build_gemini_payload(cards);

        let total_attempts = opts.retry_delays.len() + 1;
        let mut last_error = String::new();
        let mut warnings = Vec::new();

        for attempt in 1..=total_attempts {
            let current_model = &models[(attempt - 1) % models.len()];
            let url = build_generate_url(opts.base_url, current_model, opts.api_key);

            let (reason, error) =
                match send_gemini_attempt(client, &url, &payload, models.len() > 1).await {
                    Ok(results) => {
                        return Ok(BatchAnalysisOutcome {
                            results,
                            model_used: current_model.clone(),
                            warnings,
                        })
                    }
                    Err(AttemptFailure::Fatal(err)) => return Err(err),
                    Err(AttemptFailure::Retryable { reason, error }) => (reason, error),
                };

            last_error = error;
            let next_model = &models[attempt % models.len()];
            let buf = opts.buffer_warnings.then_some(&mut warnings);
            wait_for_retry(
                RetryLogContext {
                    attempt,
                    delays: opts.retry_delays,
                    current_model,
                    next_model,
                    reason: &reason,
                },
                buf,
            )
            .await;
        }

        anyhow::bail!(last_error)
    }
}

#[cfg(test)]
mod tests;
