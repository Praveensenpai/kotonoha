use anyhow::Result;
use std::collections::VecDeque;
use std::time::Duration;

use super::prompt::build_groq_payload;
use super::{
    format_timeout, parse_analysis_results, AiAnalysisResult, BatchAnalysisOutcome, CardBatchInput,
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

enum GroqAttemptFailure {
    Retryable { reason: String, error: String },
    PayloadTooLarge(String),
    Fatal(anyhow::Error),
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
                cloudflare_quota_exhausted: false,
            });
        }

        let url = format!("{}/chat/completions", opts.base_url.trim_end_matches('/'));
        let mut all_results = Vec::new();
        let mut warnings = Vec::new();
        let mut queue = VecDeque::from([cards]);

        while let Some(slice) = queue.pop_front() {
            match analyze_groq_slice(client, &url, opts, slice, &mut warnings).await {
                Ok(mut res) => all_results.append(&mut res),
                Err(GroqAttemptFailure::PayloadTooLarge(msg)) if slice.len() > 1 => {
                    let mid = slice.len() / 2;
                    let (left, right) = slice.split_at(mid);
                    queue.push_front(right);
                    queue.push_front(left);
                    if !opts.buffer_warnings {
                        eprintln!(
                            " ✂ Groq split {} cards into {}+{} ({msg})",
                            slice.len(),
                            left.len(),
                            right.len()
                        );
                    }
                }
                Err(GroqAttemptFailure::PayloadTooLarge(msg)) => anyhow::bail!(msg),
                Err(GroqAttemptFailure::Retryable { error, .. }) => anyhow::bail!(error),
                Err(GroqAttemptFailure::Fatal(err)) => return Err(err),
            }
        }

        Ok(BatchAnalysisOutcome {
            results: all_results,
            model_used: opts.model.to_string(),
            warnings,
            cloudflare_quota_exhausted: false,
        })
    }
}

async fn analyze_groq_slice(
    client: &reqwest::Client,
    url: &str,
    opts: &GroqRequestOptions<'_>,
    cards: &[CardBatchInput<'_>],
    warnings: &mut Vec<String>,
) -> std::result::Result<Vec<AiAnalysisResult>, GroqAttemptFailure> {
    let payload = build_groq_payload(opts.model, cards);
    let total_attempts = opts.retry_delays.len() + 1;
    let mut last_failure = GroqAttemptFailure::Fatal(anyhow::anyhow!("Groq request failed"));

    for attempt in 1..=total_attempts {
        match send_groq_attempt(client, url, opts.api_key, &payload, opts.request_timeout).await {
            Ok(results) => return Ok(results),
            Err(GroqAttemptFailure::Retryable { reason, error }) => {
                wait_groq_retry(opts, attempt, &reason, warnings).await;
                last_failure = GroqAttemptFailure::Retryable { reason, error };
            }
            Err(other) => return Err(other),
        }
    }

    Err(last_failure)
}

async fn send_groq_attempt(
    client: &reqwest::Client,
    url: &str,
    api_key: &str,
    payload: &serde_json::Value,
    timeout: Duration,
) -> std::result::Result<Vec<AiAnalysisResult>, GroqAttemptFailure> {
    match tokio::time::timeout(timeout, send_groq_request(client, url, api_key, payload)).await {
        Ok(res) => res,
        Err(_) => {
            let label = format_timeout(timeout);
            Err(GroqAttemptFailure::Retryable {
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
) -> std::result::Result<Vec<AiAnalysisResult>, GroqAttemptFailure> {
    let resp = match client
        .post(url)
        .bearer_auth(api_key)
        .json(payload)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return Err(GroqAttemptFailure::Retryable {
                reason: "Network error".to_string(),
                error: e.to_string(),
            });
        }
    };

    if resp.status().is_success() {
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| GroqAttemptFailure::Fatal(e.into()))?;
        return parse_groq_response(body).map_err(GroqAttemptFailure::Fatal);
    }

    let status = resp.status();
    let err_text = resp.text().await.unwrap_or_default();
    let summary = summarize_groq_error(status, &err_text);
    if status.as_u16() == 413 {
        return Err(GroqAttemptFailure::PayloadTooLarge(summary));
    }
    if status.as_u16() == 429 && err_text.contains("rate_limit_exceeded") {
        return Err(GroqAttemptFailure::Fatal(anyhow::anyhow!("{summary}")));
    }

    let is_rate_limit = status.as_u16() == 429;
    if !is_rate_limit && !status.is_server_error() {
        return Err(GroqAttemptFailure::Fatal(anyhow::anyhow!("{summary}")));
    }

    Err(GroqAttemptFailure::Retryable {
        reason: summary.clone(),
        error: summary,
    })
}

pub(super) fn summarize_groq_error(status: reqwest::StatusCode, raw_body: &str) -> String {
    let parsed_msg = serde_json::from_str::<serde_json::Value>(raw_body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| raw_body.trim().to_string());

    if parsed_msg.contains("OTPM") {
        return "OTPM limit reached".to_string();
    }
    if parsed_msg.contains("ITPM") {
        return "ITPM limit reached".to_string();
    }
    if status.as_u16() == 429 {
        return "rate limit 429".to_string();
    }
    if status.as_u16() == 413 {
        return "payload too large 413".to_string();
    }

    let first_line = parsed_msg
        .lines()
        .next()
        .unwrap_or("")
        .split(". Need more tokens?")
        .next()
        .unwrap_or("")
        .trim();
    if first_line.is_empty() {
        return format!("HTTP {}", status.as_u16());
    }
    let truncated: String = first_line.chars().take(80).collect();
    format!("HTTP {}: {truncated}", status.as_u16())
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
