use anyhow::Result;
use std::time::Duration;

use super::prompt::build_cloudflare_payload;
use super::{
    format_timeout, parse_analysis_results, AiAnalysisResult, AttemptFailure, BatchAnalysisOutcome,
    CardBatchInput,
};

pub struct CloudflareAiService;

pub struct CloudflareRequestOptions<'a> {
    pub base_url: &'a str,
    pub account_id: &'a str,
    pub api_token: &'a str,
    pub model: &'a str,
    pub retry_delays: &'a [u64],
    pub request_timeout: Duration,
    pub buffer_warnings: bool,
}

impl CloudflareAiService {
    pub const DEFAULT_BASE_URL: &'static str = "https://api.cloudflare.com/client/v4";
    pub const DEFAULT_RETRY_DELAYS: &'static [u64] = &[1];
    pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

    pub async fn analyze_batch_internal(
        client: &reqwest::Client,
        opts: &CloudflareRequestOptions<'_>,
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

        let url = format!(
            "{}/accounts/{}/ai/v1/chat/completions",
            opts.base_url.trim_end_matches('/'),
            urlencoding::encode(opts.account_id.trim())
        );
        let payload = build_cloudflare_payload(opts.model, cards);
        let total_attempts = opts.retry_delays.len() + 1;
        let mut last_error = String::new();
        let mut warnings = Vec::new();

        for attempt in 1..=total_attempts {
            match send_cloudflare_attempt(
                client,
                &url,
                opts.api_token,
                &payload,
                opts.request_timeout,
            )
            .await
            {
                Ok(results) => {
                    return Ok(BatchAnalysisOutcome {
                        results,
                        model_used: opts.model.to_string(),
                        warnings,
                        cloudflare_quota_exhausted: false,
                    });
                }
                Err(AttemptFailure::Fatal(err)) => return Err(err),
                Err(AttemptFailure::Retryable { reason, error }) => {
                    last_error = error;
                    wait_cloudflare_retry(opts, attempt, &reason, &mut warnings).await;
                }
            }
        }

        anyhow::bail!(last_error)
    }
}

async fn send_cloudflare_attempt(
    client: &reqwest::Client,
    url: &str,
    api_token: &str,
    payload: &serde_json::Value,
    timeout: Duration,
) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
    match tokio::time::timeout(
        timeout,
        send_cloudflare_request(client, url, api_token, payload),
    )
    .await
    {
        Ok(res) => res,
        Err(_) => {
            let label = format_timeout(timeout);
            Err(AttemptFailure::Fatal(anyhow::anyhow!(
                "request timed out after {label}"
            )))
        }
    }
}

async fn send_cloudflare_request(
    client: &reqwest::Client,
    url: &str,
    api_token: &str,
    payload: &serde_json::Value,
) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
    let resp = match client
        .post(url)
        .bearer_auth(api_token)
        .json(payload)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return Err(AttemptFailure::Retryable {
                reason: "network error".to_string(),
                error: e.to_string(),
            });
        }
    };

    if resp.status().is_success() {
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AttemptFailure::Fatal(e.into()))?;
        return parse_cloudflare_response(body).map_err(AttemptFailure::Fatal);
    }

    let status = resp.status();
    let err_text = resp.text().await.unwrap_or_default();
    if is_daily_neuron_quota(status, &err_text) {
        return Err(AttemptFailure::Fatal(anyhow::anyhow!(
            "{DAILY_QUOTA_SUMMARY}"
        )));
    }
    let summary = summarize_cloudflare_error(status, &err_text);
    let is_rate_limit = status.as_u16() == 429;
    if !is_rate_limit && !status.is_server_error() {
        return Err(AttemptFailure::Fatal(anyhow::anyhow!("{summary}")));
    }

    Err(AttemptFailure::Retryable {
        reason: summary.clone(),
        error: summary,
    })
}

pub(super) const DAILY_QUOTA_SUMMARY: &str = "10K daily neuron quota reached (3036)";

pub(super) fn is_daily_neuron_quota(status: reqwest::StatusCode, raw_body: &str) -> bool {
    let lower = raw_body.to_ascii_lowercase();
    (status.as_u16() == 429 || raw_body.contains("3036"))
        && (raw_body.contains("3036")
            || lower.contains("10,000 neurons")
            || lower.contains("daily free allocation"))
}

fn parse_cloudflare_response(body: serde_json::Value) -> Result<Vec<AiAnalysisResult>> {
    let text = body["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid response structure from Cloudflare Workers AI"))?;
    parse_analysis_results(text)
}

pub(super) fn summarize_cloudflare_error(status: reqwest::StatusCode, raw_body: &str) -> String {
    if is_daily_neuron_quota(status, raw_body) {
        return DAILY_QUOTA_SUMMARY.to_string();
    }
    let parsed_msg = serde_json::from_str::<serde_json::Value>(raw_body)
        .ok()
        .and_then(|v| {
            v["errors"][0]["message"]
                .as_str()
                .or_else(|| v["error"]["message"].as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| raw_body.trim().to_string());

    let lower = parsed_msg.to_ascii_lowercase();
    if status.as_u16() == 429 || lower.contains("neuron") || lower.contains("quota") {
        return "neuron/rate limit reached".to_string();
    }

    let first_line = parsed_msg.lines().next().unwrap_or("").trim();
    if first_line.is_empty() {
        return format!("HTTP {}", status.as_u16());
    }
    let truncated: String = first_line.chars().take(80).collect();
    format!("HTTP {}: {truncated}", status.as_u16())
}

async fn wait_cloudflare_retry(
    opts: &CloudflareRequestOptions<'_>,
    attempt: usize,
    reason: &str,
    warnings: &mut Vec<String>,
) {
    let Some(&delay) = opts.retry_delays.get(attempt - 1) else {
        return;
    };
    let msg = format!(
        " ⚠️ Cloudflare ({}) retry {attempt}/{} ({reason}) in {delay}s...",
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
