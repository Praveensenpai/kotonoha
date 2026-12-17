use anyhow::Result;
use std::time::Duration;

use super::prompt::build_gemini_payload;
use super::{
    build_model_rotation, format_timeout, parse_analysis_results, AiAnalysisResult, AttemptFailure,
    BatchAnalysisOutcome, CardBatchInput,
};

pub struct GeminiAiService;

pub struct GeminiRequestOptions<'a> {
    pub base_url: &'a str,
    pub api_key: &'a str,
    pub model: &'a str,
    pub fallback_models: &'a [String],
    pub retry_delays: &'a [u64],
    pub request_timeout: Duration,
    pub buffer_warnings: bool,
}

struct GeminiAttempt<'a> {
    url: &'a str,
    payload: &'a serde_json::Value,
    has_fallbacks: bool,
    timeout: Duration,
}

struct RetryLogContext<'a> {
    attempt: usize,
    delays: &'a [u64],
    current_model: &'a str,
    next_model: &'a str,
    reason: &'a str,
}

fn build_generate_url(base_url: &str, model: &str, api_key: &str) -> String {
    format!(
        "{}/v1beta/models/{}:generateContent?key={}",
        base_url.trim_end_matches('/'),
        urlencoding::encode(model),
        urlencoding::encode(api_key)
    )
}

pub(super) fn parse_gemini_response(body: serde_json::Value) -> Result<Vec<AiAnalysisResult>> {
    let text = body["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid response structure from Gemini"))?;
    parse_analysis_results(text)
}

async fn send_gemini_attempt(
    client: &reqwest::Client,
    attempt: GeminiAttempt<'_>,
) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
    match tokio::time::timeout(
        attempt.timeout,
        send_gemini_request(client, attempt.url, attempt.payload, attempt.has_fallbacks),
    )
    .await
    {
        Ok(res) => res,
        Err(_) => {
            let label = format_timeout(attempt.timeout);
            Err(AttemptFailure::Retryable {
                reason: format!("Timeout after {label}"),
                error: format!("Gemini API request timed out after {label}"),
            })
        }
    }
}

async fn send_gemini_request(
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
        tokio::time::sleep(Duration::from_secs(delay)).await;
    }
}

impl GeminiAiService {
    pub const DEFAULT_RETRY_DELAYS: &'static [u64] = &[1, 2, 3, 4, 5];
    pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
    pub const DEFAULT_BASE_URL: &'static str = "https://generativelanguage.googleapis.com";

    async fn try_gemini_attempt(
        client: &reqwest::Client,
        opts: &GeminiRequestOptions<'_>,
        model: &str,
        payload: &serde_json::Value,
        has_fallbacks: bool,
    ) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
        let url = build_generate_url(opts.base_url, model, opts.api_key);
        let attempt = GeminiAttempt {
            url: &url,
            payload,
            has_fallbacks,
            timeout: opts.request_timeout,
        };
        send_gemini_attempt(client, attempt).await
    }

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
                cloudflare_quota_exhausted: false,
            });
        }

        let models = build_model_rotation(opts.model, opts.fallback_models);
        let payload = build_gemini_payload(cards);
        let total_attempts = opts.retry_delays.len() + 1;
        let mut last_error = String::new();
        let mut warnings = Vec::new();

        for attempt in 1..=total_attempts {
            let current_model = &models[(attempt - 1) % models.len()];
            let (reason, error) = match Self::try_gemini_attempt(
                client,
                opts,
                current_model,
                &payload,
                models.len() > 1,
            )
            .await
            {
                Ok(results) => {
                    return Ok(BatchAnalysisOutcome {
                        results,
                        model_used: current_model.clone(),
                        warnings,
                        cloudflare_quota_exhausted: false,
                    });
                }
                Err(AttemptFailure::Fatal(err)) => return Err(err),
                Err(AttemptFailure::Retryable { reason, error }) => (reason, error),
            };

            last_error = error;
            let next_model = &models[attempt % models.len()];
            let ctx = RetryLogContext {
                attempt,
                delays: opts.retry_delays,
                current_model,
                next_model,
                reason: &reason,
            };
            wait_for_retry(ctx, opts.buffer_warnings.then_some(&mut warnings)).await;
        }

        anyhow::bail!(last_error)
    }
}
