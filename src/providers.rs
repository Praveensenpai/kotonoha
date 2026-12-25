pub mod nadeshiko;

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use crate::domain::SentenceExample;

#[derive(Debug, Clone)]
pub struct SearchPage {
    pub examples: Vec<SentenceExample>,
    pub has_more: bool,
    pub next_cursor: Option<String>,
    pub estimated_total: Option<u64>,
    pub from_stale_cache: bool,
}

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub target_word: String,
    pub query: String,
    pub page_size: usize,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ProviderError {
    Disabled,
    MissingApiKey,
    Unauthorized(String),
    RateLimited {
        retry_after_secs: Option<u64>,
        message: String,
    },
    QuotaExceeded(String),
    Network(String),
    Timeout(String),
    ServerError {
        status: u16,
        message: String,
    },
    InvalidResponse(String),
    MediaTooLarge {
        limit_bytes: usize,
    },
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => write!(f, "Online sentence search is disabled in config."),
            Self::MissingApiKey => write!(
                f,
                "Missing Nadeshiko API key. Set NADESHIKO_API_KEY in your environment."
            ),
            Self::Unauthorized(msg) => write!(f, "Authentication failed: {msg}"),
            Self::RateLimited {
                retry_after_secs,
                message,
            } => match retry_after_secs {
                Some(s) => write!(f, "Rate limited ({message}). Retry after {s}s."),
                None => write!(f, "Rate limited: {message}"),
            },
            Self::QuotaExceeded(msg) => write!(f, "Monthly quota exceeded: {msg}"),
            Self::Network(msg) => write!(f, "Network error: {msg}"),
            Self::Timeout(msg) => write!(f, "Request timed out: {msg}"),
            Self::ServerError { status, message } => {
                write!(f, "Provider error (HTTP {status}): {message}")
            }
            Self::InvalidResponse(msg) => write!(f, "Invalid provider response: {msg}"),
            Self::MediaTooLarge { limit_bytes } => {
                write!(f, "Media exceeded size limit ({limit_bytes} bytes)")
            }
        }
    }
}

impl std::error::Error for ProviderError {}

#[derive(Debug, Clone)]
pub struct SegmentContext {
    pub before: Vec<String>,
    pub after: Vec<String>,
}

pub fn redact_secret(text: &str, secret: Option<&str>) -> String {
    let Some(key) = secret.map(str::trim).filter(|s| !s.is_empty()) else {
        return text.to_string();
    };
    text.replace(key, "[REDACTED]")
}

/// Narrow provider boundary so additional sources (e.g. Immersion Kit) can be added later.
pub trait SentenceProvider: Send + Sync {
    fn search<'a>(
        &'a self,
        req: &'a SearchRequest,
    ) -> Pin<Box<dyn Future<Output = Result<SearchPage, ProviderError>> + Send + 'a>>;

    fn fetch_context<'a>(
        &'a self,
        segment_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<SegmentContext, ProviderError>> + Send + 'a>>;
}
