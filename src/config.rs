use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod ai;
mod card_quality;

pub(crate) use ai::cli_in_path;
pub use ai::AiSettings;
pub use card_quality::{AudioEditorSettings, GrammarSettings, MiningSettings, NadeshikoSettings};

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
#[serde(default)]
pub struct PreparationSettings {
    parallelism: usize,
}

impl Default for PreparationSettings {
    fn default() -> Self {
        Self { parallelism: 2 }
    }
}

impl PreparationSettings {
    pub fn parallelism(&self) -> usize {
        self.parallelism.clamp(1, 4)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub preparation: PreparationSettings,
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
    #[serde(default)]
    pub mining: MiningSettings,
    #[serde(default)]
    pub nadeshiko: NadeshikoSettings,
    #[serde(default)]
    pub grammar: GrammarSettings,
    #[serde(default)]
    pub audio_editor: AudioEditorSettings,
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
            preparation: PreparationSettings::default(),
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
            mining: MiningSettings::default(),
            nadeshiko: NadeshikoSettings::default(),
            grammar: GrammarSettings::default(),
            audio_editor: AudioEditorSettings::default(),
        }
    }
}

impl AppConfig {
    pub fn inspect() -> Result<Self> {
        let dir = default_config_dir();
        let mut cfg = Self::load_disk_config_without_env_keys(&dir)?;
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        cfg.expand_paths(&home);
        let legacy = dir.join("kotonoha.db");
        let current = default_data_dir().join("kotonoha.db");
        if cfg.db_path == legacy && current.exists() {
            cfg.db_path = current;
        } else if cfg.db_path == current && !current.exists() && legacy.exists() {
            cfg.db_path = legacy;
        }
        cfg.use_env_key();
        Ok(cfg)
    }
    fn expand_paths(&mut self, home: &std::path::Path) {
        self.media_dir = expand_home_path(std::mem::take(&mut self.media_dir), home);
        self.db_path = expand_home_path(std::mem::take(&mut self.db_path), home);
        self.bundles_dir = expand_home_path(std::mem::take(&mut self.bundles_dir), home);
    }
    fn use_env_key(&mut self) {
        if self.ai.gemini_api_key.is_none() {
            self.ai.gemini_api_key = std::env::var("GEMINI_API_KEY").ok();
        }
    }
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
            let mut cfg: AppConfig = toml::from_str(&content).map_err(|err| {
                anyhow::anyhow!(
                    "Failed to parse config file {}: {err}",
                    config_file.display()
                )
            })?;
            cfg.expand_paths(&home);
            if cfg.db_path == legacy_db && new_db.exists() {
                cfg.db_path = new_db;
                let _ = cfg.save();
            }
            cfg.use_env_key();
            Ok(cfg)
        } else {
            let cfg = AppConfig::default();
            cfg.save()?;
            Ok(cfg)
        }
    }

    pub fn save_auto_audio(enabled: bool) -> Result<()> {
        let dir = default_config_dir();
        let mut cfg = Self::load_disk_config_without_env_keys(&dir)?;
        cfg.audio_editor.auto_audio = enabled;
        cfg.save_to_dir(&dir)
    }

    pub fn save(&self) -> Result<()> {
        self.save_to_dir(&default_config_dir())
    }

    fn save_to_dir(&self, config_dir: &std::path::Path) -> Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(config_dir)?;
        let config_file = config_dir.join("config.toml");
        let content = toml::to_string_pretty(self)?;
        let mut tmp = tempfile::NamedTempFile::new_in(config_dir)?;
        tmp.write_all(content.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(&config_file)?;
        Ok(())
    }

    /// Persists `winning_model` as the first Gemini model in `config.toml` without writing env API keys.
    pub fn persist_ai_model_order(winning_model: &str) -> Result<bool> {
        Self::persist_ai_model_order_in_dir(&default_config_dir(), winning_model)
    }

    fn load_disk_config_without_env_keys(config_dir: &std::path::Path) -> Result<AppConfig> {
        let config_file = config_dir.join("config.toml");
        if config_file.exists() {
            let content = std::fs::read_to_string(&config_file)?;
            toml::from_str::<AppConfig>(&content).map_err(|err| {
                anyhow::anyhow!(
                    "Failed to parse config file {}: {err}",
                    config_file.display()
                )
            })
        } else {
            Ok(AppConfig {
                ai: AiSettings {
                    gemini_api_key: None,
                    ..AiSettings::default()
                },
                ..AppConfig::default()
            })
        }
    }

    fn persist_ai_model_order_in_dir(
        config_dir: &std::path::Path,
        winning_model: &str,
    ) -> Result<bool> {
        let mut cfg = Self::load_disk_config_without_env_keys(config_dir)?;
        if !cfg.ai.promote_model(winning_model) {
            return Ok(false);
        }
        cfg.save_to_dir(config_dir)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
