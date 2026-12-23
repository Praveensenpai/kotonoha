use console::Style;

use crate::config::AppConfig;

pub(super) fn mask_key(key: Option<&str>) -> String {
    let Some(k) = key else {
        return "Not set".to_string();
    };
    let char_len = k.chars().count();
    let prefix: String = k.chars().take(3).collect();
    let mask_len = char_len.saturating_sub(6);
    format!("{}{} (Set)", prefix, "*".repeat(mask_len))
}

pub(super) fn short_key_preview(valid: bool, key: Option<&str>, prefix_len: usize) -> String {
    if !valid {
        return "Not Set".to_string();
    }
    let prefix: String = key.unwrap_or("").chars().take(prefix_len).collect();
    format!("{prefix}...")
}

fn cli_status_label(enabled: bool, env_disabled: bool, available: bool) -> &'static str {
    if !enabled || env_disabled {
        "disabled"
    } else if available {
        "ready"
    } else {
        "not found"
    }
}

pub(super) fn print_ai_config(cfg: &AppConfig, cyan: &Style, yellow: &Style, dim: &Style) {
    println!(
        "  • AGY Provider:          {} ({}, effort: {})",
        cyan.apply_to(&cfg.ai.agy_model),
        cli_status_label(
            cfg.ai.enable_agy,
            std::env::var_os("KOTONOHA_NO_AGY").is_some(),
            cfg.ai.has_agy_cli()
        ),
        cfg.ai.agy_effort
    );
    println!(
        "  • OpenCode Provider:     {} ({})",
        cyan.apply_to(&cfg.ai.opencode_model),
        cli_status_label(
            cfg.ai.enable_opencode,
            std::env::var_os("KOTONOHA_NO_OPENCODE").is_some(),
            cfg.ai.has_opencode_cli()
        )
    );
    println!(
        "  • Gemini Model:          {}",
        cyan.apply_to(&cfg.ai.gemini_model)
    );
    let fallback_display = if cfg.ai.fallback_models.is_empty() {
        "None".to_string()
    } else {
        cfg.ai.fallback_models.join(", ")
    };
    println!(
        "  • Fallback Models:       {}",
        dim.apply_to(fallback_display)
    );
    let gemini_status = if cfg.ai.has_valid_gemini_key() {
        mask_key(cfg.ai.gemini_api_key.as_deref())
    } else {
        "Not set".to_string()
    };
    println!(
        "  • Gemini Key:            {}",
        yellow.apply_to(gemini_status)
    );
}

#[cfg(test)]
mod tests {
    use super::{mask_key, short_key_preview};

    #[test]
    fn masks_non_ascii_keys_without_panicking() {
        assert_eq!(mask_key(Some("日本語キー文字列")), "日本語** (Set)");
        assert_eq!(
            short_key_preview(true, Some("日本語キー文字列"), 3),
            "日本語..."
        );
    }

    #[test]
    fn handles_missing_and_short_keys() {
        assert_eq!(mask_key(None), "Not set");
        assert_eq!(mask_key(Some("ab")), "ab (Set)");
        assert_eq!(short_key_preview(false, Some("abc"), 3), "Not Set");
    }
}
