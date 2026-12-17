use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnkiSettings {
    #[serde(default = "default_enable_anki_sync")]
    pub enable_sync: bool,
    #[serde(default = "default_anki_connect_url")]
    pub connect_url: String,
    #[serde(default = "default_anki_deck_name")]
    pub deck_name: String,
    #[serde(default = "default_anki_model_name")]
    pub model_name: String,
}

fn default_enable_anki_sync() -> bool {
    true
}
fn default_anki_connect_url() -> String {
    "http://127.0.0.1:8765".to_string()
}
fn default_anki_deck_name() -> String {
    "日本語::Mining".to_string()
}
fn default_anki_model_name() -> String {
    "Japanese sentences+".to_string()
}

impl Default for AnkiSettings {
    fn default() -> Self {
        Self {
            enable_sync: default_enable_anki_sync(),
            connect_url: default_anki_connect_url(),
            deck_name: default_anki_deck_name(),
            model_name: default_anki_model_name(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSettings {
    #[serde(default = "default_enable_ai")]
    pub enable_ai: bool,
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

fn default_enable_ai() -> bool {
    true
}
fn default_groq_model() -> String {
    std::env::var("GROQ_MODEL").unwrap_or_else(|_| "qwen/qwen3.8-27b".to_string())
}
fn default_gemini_model() -> String {
    std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-3.5-flash-lite".to_string())
}
pub fn default_gemini_fallback_models() -> Vec<String> {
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
        self.has_valid_groq_key() || self.has_valid_gemini_key()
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

    pub fn primary_provider_label(&self) -> String {
        if self.has_valid_groq_key() {
            format!("Groq ({})", self.groq_model)
        } else {
            format!("Gemini ({})", self.gemini_model)
        }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictionarySettings {
    #[serde(default = "default_max_definition_senses")]
    pub max_definition_senses: usize,
    #[serde(default = "default_max_glosses_per_sense")]
    pub max_glosses_per_sense: usize,
}

fn default_max_definition_senses() -> usize {
    3
}
fn default_max_glosses_per_sense() -> usize {
    4
}

impl Default for DictionarySettings {
    fn default() -> Self {
        Self {
            max_definition_senses: default_max_definition_senses(),
            max_glosses_per_sense: default_max_glosses_per_sense(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleStorageStrategy {
    Colocated,
    Central,
    Subfolder,
}

fn default_bundle_storage() -> BundleStorageStrategy {
    BundleStorageStrategy::Colocated
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_card_limit")]
    pub default_card_limit: usize,
    #[serde(default = "default_max_cached_cards")]
    pub max_cached_cards: usize,
    pub media_dir: PathBuf,
    pub db_path: PathBuf,
    #[serde(default = "default_bundle_storage")]
    pub bundle_storage: BundleStorageStrategy,
    #[serde(default = "default_bundles_dir")]
    pub bundles_dir: PathBuf,
    #[serde(default = "default_audio_padding_secs")]
    pub audio_padding_secs: f64,
    #[serde(default)]
    pub anki: AnkiSettings,
    #[serde(default)]
    pub ai: AiSettings,
    #[serde(default)]
    pub dict: DictionarySettings,
}

pub fn default_data_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    dirs::data_dir()
        .map(|p| p.join("kotonoha"))
        .unwrap_or_else(|| home.join(".local/share/kotonoha"))
}

pub fn default_config_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    dirs::config_dir()
        .map(|p| p.join("kotonoha"))
        .unwrap_or_else(|| home.join(".config/kotonoha"))
}

fn default_bundles_dir() -> PathBuf {
    default_data_dir().join("bundles")
}

fn default_card_limit() -> usize {
    25
}
fn default_max_cached_cards() -> usize {
    50
}
fn default_audio_padding_secs() -> f64 {
    0.25
}

/// Expands a leading `~/` using the home directory of the user running Kotonoha.
/// This keeps paths in `config.toml` portable across user accounts.
fn expand_home_path(path: PathBuf, home: &std::path::Path) -> PathBuf {
    match path.to_str() {
        Some("~") => home.to_path_buf(),
        Some(value) => value
            .strip_prefix("~/")
            .map(|suffix| home.join(suffix))
            .unwrap_or(path),
        None => path,
    }
}

fn migrate_legacy_db(config_dir: &std::path::Path, data_dir: &std::path::Path) {
    let legacy_db = config_dir.join("kotonoha.db");
    let new_db = data_dir.join("kotonoha.db");

    if legacy_db.exists() && !new_db.exists() {
        let _ = std::fs::create_dir_all(data_dir);
        if std::fs::rename(&legacy_db, &new_db).is_ok() {
            println!(
                " 📦 Auto-migrated database from {} to {}",
                legacy_db.display(),
                new_db.display()
            );
            let legacy_wal = config_dir.join("kotonoha.db-wal");
            let new_wal = data_dir.join("kotonoha.db-wal");
            if legacy_wal.exists() {
                let _ = std::fs::rename(legacy_wal, new_wal);
            }
            let legacy_shm = config_dir.join("kotonoha.db-shm");
            let new_shm = data_dir.join("kotonoha.db-shm");
            if legacy_shm.exists() {
                let _ = std::fs::rename(legacy_shm, new_shm);
            }
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        let data_dir = default_data_dir();
        let media_dir = data_dir.join("media");

        Self {
            default_card_limit: default_card_limit(),
            max_cached_cards: default_max_cached_cards(),
            media_dir,
            db_path: data_dir.join("kotonoha.db"),
            bundle_storage: default_bundle_storage(),
            bundles_dir: default_bundles_dir(),
            audio_padding_secs: default_audio_padding_secs(),
            anki: AnkiSettings::default(),
            ai: AiSettings::default(),
            dict: DictionarySettings::default(),
        }
    }
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let config_dir = default_config_dir();
        let data_dir = default_data_dir();

        std::fs::create_dir_all(&config_dir)?;
        std::fs::create_dir_all(&data_dir)?;
        migrate_legacy_db(&config_dir, &data_dir);

        let config_file = config_dir.join("config.toml");
        let legacy_db = config_dir.join("kotonoha.db");
        let new_db = data_dir.join("kotonoha.db");

        if config_file.exists() {
            let content = std::fs::read_to_string(&config_file)?;
            let mut cfg: AppConfig = toml::from_str(&content).unwrap_or_default();
            cfg.media_dir = expand_home_path(cfg.media_dir, &home);
            cfg.db_path = expand_home_path(cfg.db_path, &home);
            cfg.bundles_dir = expand_home_path(cfg.bundles_dir, &home);
            if cfg.db_path == legacy_db && new_db.exists() {
                cfg.db_path = new_db;
                let _ = cfg.save();
            }
            if cfg.ai.groq_api_key.is_none() {
                cfg.ai.groq_api_key = std::env::var("GROQ_API_KEY").ok();
            }
            if cfg.ai.gemini_api_key.is_none() {
                cfg.ai.gemini_api_key = std::env::var("GEMINI_API_KEY").ok();
            }
            Ok(cfg)
        } else {
            let cfg = AppConfig::default();
            cfg.save()?;
            Ok(cfg)
        }
    }

    pub fn save(&self) -> Result<()> {
        self.save_to_dir(&default_config_dir())
    }

    fn save_to_dir(&self, config_dir: &std::path::Path) -> Result<()> {
        std::fs::create_dir_all(config_dir)?;
        let config_file = config_dir.join("config.toml");

        let content = toml::to_string_pretty(self)?;
        std::fs::write(&config_file, content)?;
        Ok(())
    }

    /// Persists `winning_model` as the first Gemini model in `config.toml` without writing env API keys.
    pub fn persist_ai_model_order(winning_model: &str) -> Result<bool> {
        Self::persist_ai_model_order_in_dir(&default_config_dir(), winning_model)
    }

    fn persist_ai_model_order_in_dir(
        config_dir: &std::path::Path,
        winning_model: &str,
    ) -> Result<bool> {
        let config_file = config_dir.join("config.toml");
        let mut cfg = if config_file.exists() {
            let content = std::fs::read_to_string(&config_file)?;
            toml::from_str::<AppConfig>(&content).unwrap_or_default()
        } else {
            AppConfig {
                ai: AiSettings {
                    groq_api_key: None,
                    gemini_api_key: None,
                    ..AiSettings::default()
                },
                ..AppConfig::default()
            }
        };

        if !cfg.ai.promote_model(winning_model) {
            return Ok(false);
        }
        cfg.save_to_dir(config_dir)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
