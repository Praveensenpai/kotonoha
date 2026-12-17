use anyhow::Result;
use std::time::Duration;

use super::prompt::build_groq_payload;
use super::{
    format_timeout, parse_analysis_results, AiAnalysisResult, AttemptFailure, BatchAnalysisOutcome,
    CardBatchInput,
};

pub struct GroqAiService;

pub struct GroqRequestOptions<'a> {
    pub base_url: &'a str,
    pub api_key: &'a str,
    pub model: &'a str,
    pub retry_delays: &'a [u64],
    pub request_timeout: Duration,
    pub buffer_warnings: bool,
}

impl GroqAiService {
    pub const DEFAULT_BASE_URL: &'static str = "https://api.groq.com/openai/v1";
    pub const DEFAULT_RETRY_DELAYS: &'static [u64] = &[1];

    pub async fn analyze_batch_internal(
        client: &reqwest::Client,
        opts: &GroqRequestOptions<'_>,
        cards: &[CardBatchInput<'_>],
    ) -> Result<BatchAnalysisOutcome> {
        if cards.is_empty() {
            return Ok(BatchAnalysisOutcome {
                results: Vec::new(),
                model_used: opts.model.to_string(),
                warnings: Vec::new(),
            });
        }

        let url = format!("{}/chat/completions", opts.base_url.trim_end_matches('/'));
        let payload = build_groq_payload(opts.model, cards);
        let total_attempts = opts.retry_delays.len() + 1;
        let mut last_error = String::new();
        let mut warnings = Vec::new();

        for attempt in 1..=total_attempts {
            match send_groq_attempt(client, &url, opts.api_key, &payload, opts.request_timeout)
                .await
            {
                Ok(results) => {
                    return Ok(BatchAnalysisOutcome {
                        results,
                        model_used: opts.model.to_string(),
                        warnings,
                    });
                }
                Err(AttemptFailure::Fatal(err)) => return Err(err),
                Err(AttemptFailure::Retryable { reason, error }) => {
                    last_error = error;
                    wait_groq_retry(opts, attempt, &reason, &mut warnings).await;
                }
            }
        }

        anyhow::bail!(last_error)
    }
}

async fn send_groq_attempt(
    client: &reqwest::Client,
    url: &str,
    api_key: &str,
    payload: &serde_json::Value,
    timeout: Duration,
) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
    match tokio::time::timeout(timeout, send_groq_request(client, url, api_key, payload)).await {
        Ok(res) => res,
        Err(_) => {
            let label = format_timeout(timeout);
            Err(AttemptFailure::Retryable {
                reason: format!("Timeout after {label}"),
                error: format!("Groq API request timed out after {label}"),
            })
        }
    }
}

async fn send_groq_request(
    client: &reqwest::Client,
    url: &str,
    api_key: &str,
    payload: &serde_json::Value,
) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
    let resp = match client
        .post(url)
        .bearer_auth(api_key)
        .json(payload)
        .send()
        .await
    {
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
        return parse_groq_response(body).map_err(AttemptFailure::Fatal);
    }

    let status = resp.status();
    let err_text = resp.text().await.unwrap_or_default();
    let is_rate_limit = status.as_u16() == 429;
    let error = if is_rate_limit {
        "Groq API rate limit exceeded (429 Too Many Requests)".to_string()
    } else {
        format!("Groq API error ({status}): {err_text}")
    };

    if !is_rate_limit && !status.is_server_error() {
        return Err(AttemptFailure::Fatal(anyhow::anyhow!("{error}")));
    }

    Err(AttemptFailure::Retryable {
        reason: format!("{status}"),
        error,
    })
}

fn parse_groq_response(body: serde_json::Value) -> Result<Vec<AiAnalysisResult>> {
    let text = body["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid response structure from Groq"))?;
    parse_analysis_results(text)
}

async fn wait_groq_retry(
    opts: &GroqRequestOptions<'_>,
    attempt: usize,
    reason: &str,
    warnings: &mut Vec<String>,
) {
    let Some(&delay) = opts.retry_delays.get(attempt - 1) else {
        return;
    };
    let msg = format!(
        " ⚠️ Groq API request failed on {} ({reason}). Retrying in {delay}s (attempt {attempt}/{})...",
        opts.model,
        opts.retry_delays.len()
    );
    if opts.buffer_warnings {
        warnings.push(msg);
    } else {
        eprintln!("{msg}");
    }
    if delay > 0 {
        tokio::time::sleep(Duration::from_secs(delay)).await;
    }
}
