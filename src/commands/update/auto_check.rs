use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckCache {
    pub last_checked_unix: u64,
    pub latest_version: String,
}

pub fn update_check_cache_path() -> PathBuf {
    crate::config::default_data_dir().join("update_check.json")
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
pub fn should_skip_auto_update_check(first_arg: Option<&str>) -> bool {
    if std::env::var_os("KOTONOHA_NO_UPDATE_CHECK").is_some() {
        return true;
    }
    matches!(
        first_arg,
        Some(
            "update"
                | "--update"
                | "-u"
                | "--version"
                | "-v"
                | "-V"
                | "--help"
                | "-h"
                | "--h"
                | "--completions"
                | "completions"
        )
    )
}

#[cfg(test)]
pub fn is_check_due(cache_path: &Path, now_unix: u64) -> bool {
    let Ok(content) = std::fs::read_to_string(cache_path) else {
        return true;
    };
    let Ok(cache) = serde_json::from_str::<UpdateCheckCache>(&content) else {
        return true;
    };
    now_unix.saturating_sub(cache.last_checked_unix) >= UPDATE_CHECK_INTERVAL_SECS
}

pub fn save_check_cache(cache_path: &Path, now_unix: u64, latest_version: &str) {
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let cache = UpdateCheckCache {
        last_checked_unix: now_unix,
        latest_version: latest_version.to_string(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&cache) {
        let _ = std::fs::write(cache_path, json);
    }
}
