pub mod media;
pub mod rank;
pub mod types;

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use crate::config::NadeshikoSettings;
use crate::db::Database;

use super::{
    redact_secret, ProviderError, SearchPage, SearchRequest, SegmentContext, SentenceProvider,
};
use types::{
    normalize_segment, NadeshikoContextResponse, NadeshikoErrorBody, NadeshikoQuery,
    NadeshikoSearchBody, NadeshikoSearchResponse,
};

const MAX_RETRIES: usize = 2;

#[derive(Clone)]
pub struct NadeshikoProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    enabled: bool,
    timeout: Duration,
    cache_ttl_secs: i64,
    db: Option<Database>,
}

impl NadeshikoProvider {
    pub fn from_settings(
        client: reqwest::Client,
        settings: &NadeshikoSettings,
        db: Option<Database>,
    ) -> Self {
        Self {
            client,
            base_url: settings
                .effective_base_url()
                .trim_end_matches('/')
                .to_string(),
            api_key: settings.resolved_api_key(),
            enabled: settings.enabled,
            timeout: Duration::from_secs(settings.effective_timeout_secs()),
            cache_ttl_secs: (settings.cache_ttl_hours as i64).saturating_mul(3600),
            db,
        }
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    pub fn cache_key(req: &SearchRequest) -> String {
        let cursor = req.cursor.as_deref().unwrap_or("");
        format!(
            "nadeshiko:{}:{}:{}",
            req.query.trim(),
            req.page_size.clamp(1, 50),
            cursor
        )
    }

    fn require_ready(&self) -> Result<&str, ProviderError> {
        if !self.enabled {
            return Err(ProviderError::Disabled);
        }
        self.api_key.as_deref().ok_or(ProviderError::MissingApiKey)
    }

    async fn search_cached(&self, req: &SearchRequest) -> Result<SearchPage, ProviderError> {
        let api_key = self.require_ready()?;
        let cache_key = Self::cache_key(req);
        let stale_fallback = self.load_cached_response(&cache_key).await;

        if let Some((ref raw, is_fresh)) = stale_fallback {
            if is_fresh {
                return parse_search_page(raw, &req.target_word, false);
            }
        }

        let body = NadeshikoSearchBody {
            query: NadeshikoQuery {
                search: req.query.trim(),
                match_mode: "WORD",
            },
            take: req.page_size.clamp(1, 50),
            cursor: req.cursor.as_deref(),
            include: ["media"],
        };
        let url = format!("{}/v1/search", self.base_url);
        let raw_json = match self.post_json_with_retry(&url, &body, api_key).await {
            Ok(json) => json,
            Err(err) => return fallback_to_stale(&stale_fallback, &req.target_word, err),
        };
        let page = parse_search_page(&raw_json, &req.target_word, false)?;
        if let Some(ref db) = self.db {
            let _ = db
                .put_online_search_cache(&cache_key, "nadeshiko", req.query.trim(), &raw_json)
                .await;
        }
        Ok(page)
    }

    async fn load_cached_response(&self, cache_key: &str) -> Option<(String, bool)> {
        let db = self.db.as_ref()?;
        let cached = db.get_online_search_cache(cache_key).await.ok()??;
        let now = chrono::Utc::now().timestamp();
        let is_fresh = self.cache_ttl_secs > 0
            && now.saturating_sub(cached.created_at_unix) < self.cache_ttl_secs;
        Some((cached.response_json, is_fresh))
    }

    async fn post_json_with_retry<T: serde::Serialize>(
        &self,
        url: &str,
        body: &T,
        api_key: &str,
    ) -> Result<String, ProviderError> {
        let mut attempt = 0usize;
        loop {
            let res = self
                .send_once(self.client.post(url).bearer_auth(api_key).json(body))
                .await;
            match res {
                Ok(text) => return Ok(text),
                Err(err) if attempt < MAX_RETRIES && is_retryable(&err) => {
                    let delay = retry_delay_secs(&err, attempt);
                    tokio::time::sleep(Duration::from_secs(delay)).await;
                    attempt += 1;
                }
                Err(err) => return Err(err),
            }
        }
    }

    async fn send_once(&self, req: reqwest::RequestBuilder) -> Result<String, ProviderError> {
        let secret = self.api_key.as_deref();
        let resp = tokio::time::timeout(self.timeout, req.send())
            .await
            .map_err(|_| ProviderError::Timeout("Nadeshiko request timed out".to_string()))?
            .map_err(|e| {
                ProviderError::Network(redact_secret(&e.without_url().to_string(), secret))
            })?;

        let status = resp.status();
        let retry_after = parse_retry_after(resp.headers());
        let text = resp
            .text()
            .await
            .map_err(|e| ProviderError::Network(redact_secret(&e.to_string(), secret)))?;
        if status.is_success() {
            return Ok(text);
        }
        Err(map_http_error(status.as_u16(), &text, retry_after, secret))
    }

    async fn fetch_segment_context(
        &self,
        segment_id: &str,
    ) -> Result<SegmentContext, ProviderError> {
        let api_key = self.require_ready()?;
        let url = format!(
            "{}/v1/media/segments/{}/context?take=2",
            self.base_url,
            urlencoding::encode(segment_id)
        );
        let text = self
            .send_once(self.client.get(&url).bearer_auth(api_key))
            .await?;
        let parsed: NadeshikoContextResponse = serde_json::from_str(&text)
            .map_err(|e| ProviderError::InvalidResponse(format!("Invalid context JSON: {e}")))?;
        let Some(pos) = parsed
            .segments
            .iter()
            .position(|s| s.public_id == segment_id)
        else {
            return Ok(SegmentContext {
                before: Vec::new(),
                after: Vec::new(),
            });
        };
        let before = parsed.segments[..pos]
            .iter()
            .map(|s| s.text_ja.content.clone())
            .collect();
        let after = parsed.segments[pos + 1..]
            .iter()
            .map(|s| s.text_ja.content.clone())
            .collect();
        Ok(SegmentContext { before, after })
    }
}

impl SentenceProvider for NadeshikoProvider {
    fn search<'a>(
        &'a self,
        req: &'a SearchRequest,
    ) -> Pin<Box<dyn Future<Output = Result<SearchPage, ProviderError>> + Send + 'a>> {
        Box::pin(self.search_cached(req))
    }

    fn fetch_context<'a>(
        &'a self,
        segment_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<SegmentContext, ProviderError>> + Send + 'a>> {
        Box::pin(self.fetch_segment_context(segment_id))
    }
}

fn fallback_to_stale(
    stale: &Option<(String, bool)>,
    target_word: &str,
    err: ProviderError,
) -> Result<SearchPage, ProviderError> {
    let can_use_stale = matches!(
        err,
        ProviderError::Network(_) | ProviderError::Timeout(_) | ProviderError::ServerError { .. }
    );
    if can_use_stale {
        if let Some((ref raw, _)) = stale {
            return parse_search_page(raw, target_word, true);
        }
    }
    Err(err)
}

fn parse_search_page(
    raw_json: &str,
    target_word: &str,
    from_stale_cache: bool,
) -> Result<SearchPage, ProviderError> {
    let parsed: NadeshikoSearchResponse = serde_json::from_str(raw_json)
        .map_err(|e| ProviderError::InvalidResponse(format!("Invalid search JSON: {e}")))?;
    let media_map = parsed.includes.as_ref().map(|inc| &inc.media);
    let examples = parsed
        .segments
        .iter()
        .filter_map(|seg| normalize_segment(seg, target_word, media_map, from_stale_cache))
        .collect();
    Ok(SearchPage {
        examples,
        has_more: parsed.pagination.has_more,
        next_cursor: parsed.pagination.cursor,
        estimated_total: parsed.pagination.estimated_total_hits,
        from_stale_cache,
    })
}

fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|s| s.min(30))
}

fn map_http_error(
    status: u16,
    body: &str,
    retry_after_secs: Option<u64>,
    secret: Option<&str>,
) -> ProviderError {
    let parsed = serde_json::from_str::<NadeshikoErrorBody>(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|p| p.code.as_deref())
        .unwrap_or("");
    let raw_msg = parsed
        .as_ref()
        .and_then(|p| p.detail.as_deref().or(p.title.as_deref()))
        .unwrap_or("request failed");
    let message = redact_secret(raw_msg, secret);

    match status {
        401 | 403 => ProviderError::Unauthorized(message),
        429 if code == "QUOTA_EXCEEDED" => ProviderError::QuotaExceeded(message),
        429 => ProviderError::RateLimited {
            retry_after_secs,
            message,
        },
        _ => ProviderError::ServerError { status, message },
    }
}

fn is_retryable(err: &ProviderError) -> bool {
    match err {
        ProviderError::Network(_) | ProviderError::Timeout(_) => true,
        ProviderError::RateLimited { .. } => true,
        ProviderError::ServerError { status, .. } => matches!(status, 500..=599 | 408),
        ProviderError::Disabled
        | ProviderError::MissingApiKey
        | ProviderError::Unauthorized(_)
        | ProviderError::QuotaExceeded(_)
        | ProviderError::InvalidResponse(_)
        | ProviderError::MediaTooLarge { .. } => false,
    }
}

fn retry_delay_secs(err: &ProviderError, attempt: usize) -> u64 {
    if let ProviderError::RateLimited {
        retry_after_secs: Some(s),
        ..
    } = err
    {
        return (*s).clamp(1, 5);
    }
    (1u64 << attempt).min(4)
}

#[cfg(test)]
mod tests;
