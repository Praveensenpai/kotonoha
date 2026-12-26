use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSettings {
    #[serde(default = "default_enable_ai")]
    pub enable_ai: bool,
    #[serde(default = "default_enable_agy")]
    pub enable_agy: bool,
    #[serde(default = "default_agy_model")]
    pub agy_model: String,
    #[serde(default = "default_agy_effort")]
    pub agy_effort: String,
    #[serde(default = "default_enable_opencode")]
    pub enable_opencode: bool,
    #[serde(default = "default_opencode_model")]
    pub opencode_model: String,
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
fn default_enable_agy() -> bool {
    true
}
fn default_agy_model() -> String {
    std::env::var("AGY_MODEL").unwrap_or_else(|_| "gemini-helium-medium".to_string())
}
fn default_agy_effort() -> String {
    std::env::var("AGY_EFFORT").unwrap_or_else(|_| "medium".to_string())
}
fn default_enable_opencode() -> bool {
    true
}
fn default_opencode_model() -> String {
    std::env::var("OPENCODE_MODEL")
        .unwrap_or_else(|_| "opencode/deepseek-v4.1-flash-free".to_string())
}
fn is_executable_file(path: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub(crate) fn cli_in_path(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| is_executable_file(&dir.join(bin)))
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
        self.has_agy_cli() || self.has_opencode_cli() || self.has_valid_gemini_key()
    }

    pub fn has_agy_cli(&self) -> bool {
        self.enable_agy
            && std::env::var_os("KOTONOHA_NO_AGY").is_none()
            && !self.agy_model.trim().is_empty()
            && cli_in_path("agy")
    }

    pub fn has_opencode_cli(&self) -> bool {
        self.enable_opencode
            && std::env::var_os("KOTONOHA_NO_OPENCODE").is_none()
            && !self.opencode_model.trim().is_empty()
            && cli_in_path("opencode")
    }

    pub fn has_valid_gemini_key(&self) -> bool {
        is_valid_key(
            self.gemini_api_key.as_deref(),
            &["YOUR_GEMINI_API_KEY_HERE", "your_api_key_here"],
        )
    }

    pub fn primary_provider_label(&self) -> String {
        if self.has_agy_cli() {
            format!("AGY ({})", self.agy_model)
        } else if self.has_opencode_cli() && self.has_valid_gemini_key() {
            "OpenCode+Gemini".to_string()
        } else if self.has_opencode_cli() {
            format!("OpenCode ({})", self.opencode_model)
        } else {
            format!("Gemini ({})", self.gemini_model)
        }
    }

    pub fn provider_chain_labels(&self) -> Vec<String> {
        let mut labels = Vec::new();
        if self.has_agy_cli() {
            labels.push(format!("AGY {}", self.agy_model));
        }
        match (self.has_opencode_cli(), self.has_valid_gemini_key()) {
            (true, true) => labels.push(format!(
                "race: OpenCode {} + Gemini {}",
                self.opencode_model, self.gemini_model
            )),
            (true, false) => labels.push(format!("OpenCode {}", self.opencode_model)),
            (false, true) => labels.push(format!("Gemini {}", self.gemini_model)),
            (false, false) => {}
        }
        labels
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
            enable_agy: default_enable_agy(),
            agy_model: default_agy_model(),
            agy_effort: default_agy_effort(),
            enable_opencode: default_enable_opencode(),
            opencode_model: default_opencode_model(),
            gemini_api_key: std::env::var("GEMINI_API_KEY").ok(),
            gemini_model: default_gemini_model(),
            fallback_models: default_gemini_fallback_models(),
            ai_batch_size: default_ai_batch_size(),
            ai_cache_ttl_minutes: default_ai_cache_ttl_minutes(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_executable_file;

    #[test]
    fn rejects_non_executable_files_on_unix() {
        let path = std::env::temp_dir().join(format!("kotonoha_exec_test_{}", std::process::id()));
        std::fs::write(&path, "#!/bin/sh\n").expect("write temp file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&path).expect("metadata").permissions();
            perms.set_mode(0o644);
            std::fs::set_permissions(&path, perms).expect("chmod 644");
            assert!(!is_executable_file(&path));

            let mut perms = std::fs::metadata(&path).expect("metadata").permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms).expect("chmod 755");
            assert!(is_executable_file(&path));
        }
        #[cfg(not(unix))]
        assert!(is_executable_file(&path));
        let _ = std::fs::remove_file(&path);
    }
}
