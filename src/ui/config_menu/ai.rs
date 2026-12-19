use console::Style;

use crate::config::AppConfig;

pub(super) fn mask_key(key: Option<&str>) -> String {
    let Some(k) = key else {
        return "Not set".to_string();
    };
    let mask_len = k.len().saturating_sub(6);
    format!("{}{} (Set)", &k[..3.min(k.len())], "*".repeat(mask_len))
}

pub(super) fn short_key_preview(valid: bool, key: Option<&str>, prefix_len: usize) -> String {
    if !valid {
        return "Not Set".to_string();
    }
    let k = key.unwrap_or("");
    format!("{}...", &k[..prefix_len.min(k.len())])
}

pub(super) fn print_ai_config(cfg: &AppConfig, cyan: &Style, yellow: &Style, dim: &Style) {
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
