use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    Cloudflare,
    #[default]
    Groq,
    Gemini,
}

impl AiProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cloudflare => "cloudflare",
            Self::Groq => "groq",
            Self::Gemini => "gemini",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSettings {
    #[serde(default = "default_enable_ai")]
    pub enable_ai: bool,
    #[serde(default)]
    pub primary_provider: AiProvider,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloudflare_exhausted_utc_date: Option<String>,
    #[serde(default)]
    pub cloudflare_account_id: Option<String>,
    #[serde(default)]
    pub cloudflare_api_token: Option<String>,
    #[serde(default = "default_cloudflare_model")]
    pub cloudflare_model: String,
    #[serde(default)]
    pub groq_api_key: Option<String>,
    #[serde(default = "default_groq_model")]
    pub groq_model: String,
    #[serde(default)]
    pub gemini_api_key: Option<String>,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    #[serde(default = "default_gemini_fallback_models")]
    pub fallback_models: Vec<String>,
    #[serde(default = "default_ai_batch_size")]
    pub ai_batch_size: usize,
    #[serde(default = "default_ai_cache_ttl_minutes")]
    pub ai_cache_ttl_minutes: usize,
}

pub fn current_utc_date() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

fn default_enable_ai() -> bool {
    true
}
fn default_cloudflare_model() -> String {
    std::env::var("CLOUDFLARE_MODEL").unwrap_or_else(|_| "@cf/qwen/qwen3.8-27b".to_string())
}
fn default_groq_model() -> String {
    std::env::var("GROQ_MODEL").unwrap_or_else(|_| "qwen/qwen3.8-27b".to_string())
}
fn default_gemini_model() -> String {
    std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-3.5-flash-lite".to_string())
}
fn default_gemini_fallback_models() -> Vec<String> {
    vec![
        "gemini-3.5-flash-lite".to_string(),
        "gemini-3.8-flash".to_string(),
        "gemini-3.6-flash".to_string(),
        "gemini-4-hydrogen".to_string(),
        "gemini-3.1-flash-lite".to_string(),
    ]
}
fn default_ai_batch_size() -> usize {
    10
}
fn default_ai_cache_ttl_minutes() -> usize {
    30
}

fn is_valid_key(key: Option<&str>, placeholders: &[&str]) -> bool {
    let Some(raw) = key else {
        return false;
    };
    let trimmed = raw.trim();
    !trimmed.is_empty() && !placeholders.contains(&trimmed)
}

impl AiSettings {
    pub fn has_valid_api_key(&self) -> bool {
        !self.active_providers().is_empty()
    }

    pub fn has_valid_cloudflare_key(&self) -> bool {
        let valid_acct = is_valid_key(
            self.cloudflare_account_id.as_deref(),
            &["YOUR_CLOUDFLARE_ACCOUNT_ID", "your_cloudflare_account_id"],
        );
        let valid_token = is_valid_key(
            self.cloudflare_api_token.as_deref(),
            &["YOUR_CLOUDFLARE_API_TOKEN", "your_cloudflare_api_token"],
        );
        valid_acct && valid_token
    }

    pub fn is_cloudflare_exhausted_on(&self, utc_date: &str) -> bool {
        self.cloudflare_exhausted_utc_date.as_deref() == Some(utc_date)
    }

    pub fn is_cloudflare_exhausted_today(&self) -> bool {
        self.is_cloudflare_exhausted_on(&current_utc_date())
    }

    pub fn is_cloudflare_ready(&self) -> bool {
        self.has_valid_cloudflare_key() && !self.is_cloudflare_exhausted_today()
    }

    pub fn mark_cloudflare_exhausted_on(&mut self, utc_date: &str) -> bool {
        if self.is_cloudflare_exhausted_on(utc_date) {
            return false;
        }
        self.cloudflare_exhausted_utc_date = Some(utc_date.to_string());
        true
    }

    pub fn mark_cloudflare_exhausted_today(&mut self) -> bool {
        self.mark_cloudflare_exhausted_on(&current_utc_date())
    }

    pub fn has_valid_groq_key(&self) -> bool {
        is_valid_key(
            self.groq_api_key.as_deref(),
            &["YOUR_GROQ_API_KEY_HERE", "your_groq_api_key_here"],
        )
    }

    pub fn has_valid_gemini_key(&self) -> bool {
        is_valid_key(
            self.gemini_api_key.as_deref(),
            &["YOUR_GEMINI_API_KEY_HERE", "your_api_key_here"],
        )
    }

    pub fn provider_dispatch_order(&self) -> [AiProvider; 3] {
        match self.primary_provider {
            AiProvider::Cloudflare => {
                [AiProvider::Cloudflare, AiProvider::Groq, AiProvider::Gemini]
            }
            AiProvider::Groq => [AiProvider::Groq, AiProvider::Cloudflare, AiProvider::Gemini],
            AiProvider::Gemini => [AiProvider::Gemini, AiProvider::Cloudflare, AiProvider::Groq],
        }
    }

    pub fn active_providers(&self) -> Vec<AiProvider> {
        self.provider_dispatch_order()
            .into_iter()
            .filter(|provider| match provider {
                AiProvider::Cloudflare => self.is_cloudflare_ready(),
                AiProvider::Groq => self.has_valid_groq_key(),
                AiProvider::Gemini => self.has_valid_gemini_key(),
            })
            .collect()
    }

    pub fn provider_label(&self, provider: AiProvider) -> String {
        match provider {
            AiProvider::Cloudflare => format!("Cloudflare ({})", self.cloudflare_model),
            AiProvider::Groq => format!("Groq ({})", self.groq_model),
            AiProvider::Gemini => format!("Gemini ({})", self.gemini_model),
        }
    }

    pub fn primary_provider_label(&self) -> String {
        let active = self.active_providers();
        let chosen = active.first().copied().unwrap_or(self.primary_provider);
        self.provider_label(chosen)
    }

    pub fn provider_chain_labels(&self) -> Vec<String> {
        self.active_providers()
            .into_iter()
            .map(|provider| match provider {
                AiProvider::Cloudflare => format!("Cloudflare {}", self.cloudflare_model),
                AiProvider::Groq => format!("Groq {}", self.groq_model),
                AiProvider::Gemini => format!("Gemini {}", self.gemini_model),
            })
            .collect()
    }

    /// Promotes `winning_model` to primary and moves it to the front of `fallback_models`.
    pub fn promote_model(&mut self, winning_model: &str) -> bool {
        let winner = winning_model.trim();
        let is_gemini = winner.starts_with("gemini-")
            || self.fallback_models.iter().any(|m| m.trim() == winner);
        if winner.is_empty() || !is_gemini {
            return false;
        }

        let mut reordered = vec![winner.to_string()];
        let prev_primary = self.gemini_model.trim();
        if !prev_primary.is_empty() && prev_primary != winner {
            reordered.push(prev_primary.to_string());
        }
        for model in &self.fallback_models {
            let trimmed = model.trim();
            if !trimmed.is_empty() && !reordered.iter().any(|existing| existing == trimmed) {
                reordered.push(trimmed.to_string());
            }
        }

        if self.gemini_model == winner && self.fallback_models == reordered {
            return false;
        }

        self.gemini_model = winner.to_string();
        self.fallback_models = reordered;
        true
    }
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enable_ai: default_enable_ai(),
            primary_provider: AiProvider::default(),
            cloudflare_exhausted_utc_date: None,
            cloudflare_account_id: std::env::var("CLOUDFLARE_ACCOUNT_ID").ok(),
            cloudflare_api_token: std::env::var("CLOUDFLARE_API_TOKEN").ok(),
            cloudflare_model: default_cloudflare_model(),
            groq_api_key: std::env::var("GROQ_API_KEY").ok(),
            groq_model: default_groq_model(),
            gemini_api_key: std::env::var("GEMINI_API_KEY").ok(),
            gemini_model: default_gemini_model(),
            fallback_models: default_gemini_fallback_models(),
            ai_batch_size: default_ai_batch_size(),
            ai_cache_ttl_minutes: default_ai_cache_ttl_minutes(),
        }
    }
}
