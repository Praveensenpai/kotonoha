use anyhow::Result;
use console::Style;
use inquire::{Select, Text};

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
        "  • Primary AI Provider:   {}",
        cyan.apply_to(cfg.ai.primary_provider.as_str())
    );
    println!(
        "  • Cloudflare Model:      {}",
        cyan.apply_to(&cfg.ai.cloudflare_model)
    );
    let cf_status = if cfg.ai.has_valid_cloudflare_key() {
        let masked = mask_key(cfg.ai.cloudflare_api_token.as_deref());
        if cfg.ai.is_cloudflare_exhausted_today() {
            format!("{masked} [exhausted until 00:00 UTC]")
        } else {
            masked
        }
    } else {
        "Not set".to_string()
    };
    println!("  • Cloudflare Auth:       {}", yellow.apply_to(cf_status));
    println!(
        "  • Groq Model:            {}",
        cyan.apply_to(&cfg.ai.groq_model)
    );
    let groq_status = if cfg.ai.has_valid_groq_key() {
        mask_key(cfg.ai.groq_api_key.as_deref())
    } else {
        "Not set".to_string()
    };
    println!(
        "  • Groq Key:              {}",
        yellow.apply_to(groq_status)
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

pub(super) fn edit_primary_provider(cfg: &mut AppConfig, cyan: &Style) -> Result<()> {
    let options = vec![
        "cloudflare - Cloudflare Workers AI -> Groq -> Gemini",
        "groq       - Groq -> Cloudflare Workers AI -> Gemini",
        "gemini     - Gemini -> Cloudflare Workers AI -> Groq",
    ];
    let picked = Select::new("Select primary AI provider:", options).prompt()?;
    cfg.ai.primary_provider = if picked.starts_with("groq") {
        crate::config::AiProvider::Groq
    } else if picked.starts_with("gemini") {
        crate::config::AiProvider::Gemini
    } else {
        crate::config::AiProvider::Cloudflare
    };
    println!(
        " ✔ Primary AI provider set to {}",
        cyan.apply_to(cfg.ai.primary_provider.as_str())
    );
    Ok(())
}

pub(super) fn edit_cloudflare_credentials(cfg: &mut AppConfig) -> Result<()> {
    let acct = cfg.ai.cloudflare_account_id.clone().unwrap_or_default();
    let acct_in = Text::new("Enter Cloudflare Account ID:")
        .with_default(&acct)
        .prompt()?;
    if !acct_in.trim().is_empty() {
        cfg.ai.cloudflare_account_id = Some(acct_in.trim().to_string());
    }

    let token = cfg.ai.cloudflare_api_token.clone().unwrap_or_default();
    let token_in = Text::new("Enter Cloudflare Workers AI API Token:")
        .with_default(&token)
        .prompt()?;
    if !token_in.trim().is_empty() {
        cfg.ai.cloudflare_api_token = Some(token_in.trim().to_string());
    }
    println!(" ✔ Cloudflare Workers AI credentials updated.");
    Ok(())
}

pub(super) fn edit_cloudflare_model(cfg: &mut AppConfig, cyan: &Style) -> Result<()> {
    let models = vec![
        "@cf/qwen/qwen3.8-27b",
        "@cf/qwen/qwen3-30b-a3b-fp8",
        "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
        "✍ Enter custom model",
    ];
    let selected = Select::new("Select Cloudflare Workers AI model:", models).prompt()?;
    if selected.contains("custom model") {
        let custom = Text::new("Enter custom Cloudflare model slug:").prompt()?;
        if !custom.trim().is_empty() {
            cfg.ai.cloudflare_model = custom.trim().to_string();
        }
    } else {
        cfg.ai.cloudflare_model = selected.to_string();
    }
    println!(
        " ✔ Cloudflare model set to {}",
        cyan.apply_to(&cfg.ai.cloudflare_model)
    );
    Ok(())
}

pub(super) fn edit_groq_model(cfg: &mut AppConfig, cyan: &Style) -> Result<()> {
    let models = vec![
        "qwen/qwen3.8-27b",
        "qwen/qwen3-32b",
        "llama-3.3-70b-versatile",
        "✍ Enter custom model",
    ];
    let selected = Select::new("Select Groq model:", models).prompt()?;
    if selected.contains("custom model") {
        let custom = Text::new("Enter custom Groq model name:").prompt()?;
        if !custom.trim().is_empty() {
            cfg.ai.groq_model = custom.trim().to_string();
        }
    } else {
        cfg.ai.groq_model = selected.to_string();
    }
    println!(" ✔ Groq model set to {}", cyan.apply_to(&cfg.ai.groq_model));
    Ok(())
}
