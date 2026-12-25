use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MiningSettings {
    pub max_alternatives: usize,
}

impl Default for MiningSettings {
    fn default() -> Self {
        Self {
            max_alternatives: 5,
        }
    }
}

impl MiningSettings {
    pub fn effective_max_alternatives(&self) -> usize {
        self.max_alternatives.clamp(1, 20)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NadeshikoSettings {
    pub enabled: bool,
    pub page_size: usize,
    pub cache_ttl_hours: u64,
    pub request_timeout_seconds: u64,
    pub prefer_i1: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

impl Default for NadeshikoSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            page_size: 20,
            cache_ttl_hours: 24,
            request_timeout_seconds: 10,
            prefer_i1: true,
            api_key: None,
            base_url: None,
        }
    }
}

impl NadeshikoSettings {
    pub const DEFAULT_BASE_URL: &'static str = "https://api.nadeshiko.co";

    pub fn effective_base_url(&self) -> &str {
        self.base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(Self::DEFAULT_BASE_URL)
    }

    pub fn effective_page_size(&self) -> usize {
        self.page_size.clamp(1, 50)
    }

    pub fn effective_timeout_secs(&self) -> u64 {
        self.request_timeout_seconds.clamp(1, 60)
    }

    pub fn resolved_api_key(&self) -> Option<String> {
        if let Ok(env_key) = std::env::var("NADESHIKO_API_KEY") {
            let trimmed = env_key.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        self.api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    pub fn has_api_key(&self) -> bool {
        self.resolved_api_key().is_some()
    }

    pub fn key_source_label(&self) -> &'static str {
        if std::env::var("NADESHIKO_API_KEY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
        {
            "env"
        } else if self
            .api_key
            .as_deref()
            .is_some_and(|v| !v.trim().is_empty())
        {
            "config"
        } else {
            "missing"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GrammarSettings {
    pub enabled: bool,
    pub language: String,
    pub cache_enabled: bool,
}

impl Default for GrammarSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            language: "English".to_string(),
            cache_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioEditorSettings {
    pub step_ms: u64,
    pub large_step_ms: u64,
    pub minimum_duration_ms: u64,
}

impl Default for AudioEditorSettings {
    fn default() -> Self {
        Self {
            step_ms: 100,
            large_step_ms: 500,
            minimum_duration_ms: 300,
        }
    }
}

impl AudioEditorSettings {
    pub fn effective_step_ms(&self) -> u64 {
        self.step_ms.clamp(10, 5_000)
    }

    pub fn effective_large_step_ms(&self) -> u64 {
        self.large_step_ms.clamp(self.effective_step_ms(), 10_000)
    }

    pub fn effective_min_duration_ms(&self) -> u64 {
        self.minimum_duration_ms.clamp(100, 10_000)
    }
}
