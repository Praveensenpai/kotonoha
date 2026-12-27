use anyhow::Result;

use super::kit::{run_select, run_text_input, SelectItem, SelectSpec, TextSpec};
use super::theme::Theme;
use crate::config::{AppConfig, BundleStorageStrategy};

mod ai;
mod display;
mod items;

pub use display::show_config;
use items::{build_config_entries, ConfigField};

fn edit_number_bounded(
    value: &mut usize,
    title: &str,
    prompt: &str,
    (min, max): (usize, usize),
) -> Result<()> {
    let default = value.to_string();
    let val = run_text_input(&TextSpec {
        title,
        prompt,
        default_value: &default,
        masked: false,
    })?;
    if let Some(n) = val.and_then(|s| s.trim().parse::<usize>().ok()) {
        *value = n.clamp(min, max);
    }
    Ok(())
}

fn edit_u64_bounded(
    value: &mut u64,
    title: &str,
    prompt: &str,
    (min, max): (u64, u64),
) -> Result<()> {
    let mut n = *value as usize;
    edit_number_bounded(&mut n, title, prompt, (min as usize, max as usize))?;
    *value = n as u64;
    Ok(())
}

fn edit_string(
    title: &str,
    prompt: &str,
    default_value: &str,
    masked: bool,
) -> Result<Option<String>> {
    Ok(run_text_input(&TextSpec {
        title,
        prompt,
        default_value,
        masked,
    })?
    .map(|v| v.trim().to_string())
    .filter(|v| !v.is_empty()))
}

fn edit_string_into(target: &mut String, title: &str, prompt: &str, masked: bool) -> Result<()> {
    if let Some(v) = edit_string(title, prompt, target, masked)? {
        *target = v;
    }
    Ok(())
}

fn edit_opt_string_into(
    target: &mut Option<String>,
    title: &str,
    prompt: &str,
    masked: bool,
) -> Result<()> {
    let current = target.as_deref().unwrap_or_default();
    if let Some(v) = edit_string(title, prompt, current, masked)? {
        *target = Some(v);
    }
    Ok(())
}

fn select_gemini_model(cfg: &mut AppConfig) -> Result<()> {
    let models = [
        "gemini-3.5-flash-lite",
        "gemini-3.8-flash",
        "gemini-3.6-flash",
        "gemini-4-hydrogen",
        "gemini-3.1-flash-lite",
    ];
    let mut items: Vec<SelectItem> = models.iter().map(|m| SelectItem::simple(*m)).collect();
    items.push(SelectItem::simple("Custom model name…").with_badge("custom", Theme::CYAN));
    let spec = SelectSpec {
        title: "Gemini Model",
        subtitle: "Pick the fallback Gemini model",
        help: "Esc cancels.",
        items: &items,
        default_idx: 0,
    };
    let Some(idx) = run_select(&spec)? else {
        return Ok(());
    };
    if let Some(model) = models.get(idx) {
        cfg.ai.gemini_model = (*model).to_string();
    } else {
        edit_string_into(
            &mut cfg.ai.gemini_model,
            "Custom Model",
            "Enter Gemini model identifier:",
            false,
        )?;
    }
    Ok(())
}

fn edit_bundle_storage(cfg: &mut AppConfig) -> Result<()> {
    let items = vec![
        SelectItem::simple("colocated").with_detail("Save .koto alongside original source file."),
        SelectItem::simple("central").with_detail("Save to ~/.local/share/kotonoha/bundles."),
        SelectItem::simple("subfolder")
            .with_detail("Save to .koto/ subfolder inside the media directory."),
    ];
    let spec = SelectSpec {
        title: "Bundle Storage Strategy",
        subtitle: "Where new .koto archives should be stored",
        help: "Esc cancels.",
        items: &items,
        default_idx: 0,
    };
    match run_select(&spec)? {
        Some(0) => cfg.bundle_storage = BundleStorageStrategy::Colocated,
        Some(1) => cfg.bundle_storage = BundleStorageStrategy::Central,
        Some(2) => cfg.bundle_storage = BundleStorageStrategy::Subfolder,
        _ => {}
    }
    Ok(())
}

fn apply_general_field(field: ConfigField, cfg: &mut AppConfig) -> Result<()> {
    match field {
        ConfigField::DefaultCardLimit => edit_number_bounded(
            &mut cfg.default_card_limit,
            "Card Limit",
            "Default cards per session:",
            (0, 500),
        ),
        ConfigField::MaxCachedCards => edit_number_bounded(
            &mut cfg.max_cached_cards,
            "Max Cached Cards",
            "Keep in media dir (0 disables):",
            (0, 10_000),
        ),
        ConfigField::GeminiApiKey => edit_opt_string_into(
            &mut cfg.ai.gemini_api_key,
            "Gemini API Key",
            "Paste your API key:",
            true,
        ),
        ConfigField::GeminiModel => select_gemini_model(cfg),
        ConfigField::EnableAi => {
            cfg.ai.enable_ai = !cfg.ai.enable_ai;
            Ok(())
        }
        ConfigField::BundleStorage => edit_bundle_storage(cfg),
        _ => Ok(()),
    }
}

fn apply_dict_anki_field(field: ConfigField, cfg: &mut AppConfig) -> Result<()> {
    match field {
        ConfigField::AnkiDeckName => edit_string_into(
            &mut cfg.anki.deck_name,
            "Anki Deck Name",
            "Target deck in Anki:",
            false,
        ),
        ConfigField::AnkiConnectUrl => edit_string_into(
            &mut cfg.anki.connect_url,
            "AnkiConnect URL",
            "Local AnkiConnect endpoint:",
            false,
        ),
        ConfigField::MaxDefinitionSenses => edit_number_bounded(
            &mut cfg.dict.max_definition_senses,
            "Definition Senses",
            "Max senses per card:",
            (0, 20),
        ),
        ConfigField::MaxGlossesPerSense => edit_number_bounded(
            &mut cfg.dict.max_glosses_per_sense,
            "Glosses per Sense",
            "Max glosses shown:",
            (0, 20),
        ),
        ConfigField::AiBatchSize => edit_number_bounded(
            &mut cfg.ai.ai_batch_size,
            "AI Batch Size",
            "Cards per AI request:",
            (1, 100),
        ),
        ConfigField::AiCacheTtlMinutes => edit_number_bounded(
            &mut cfg.ai.ai_cache_ttl_minutes,
            "AI Cache TTL",
            "Minutes to cache AI results (0 disables):",
            (0, 10_080),
        ),
        ConfigField::MaxAlternatives => edit_number_bounded(
            &mut cfg.mining.max_alternatives,
            "Max Local Alternatives",
            "Local examples kept per word (1-20):",
            (1, 20),
        ),
        _ => Ok(()),
    }
}

fn apply_nadeshiko_field(field: ConfigField, cfg: &mut AppConfig) -> Result<()> {
    match field {
        ConfigField::NadeshikoEnabled => {
            cfg.nadeshiko.enabled = !cfg.nadeshiko.enabled;
            Ok(())
        }
        ConfigField::NadeshikoApiKey => edit_opt_string_into(
            &mut cfg.nadeshiko.api_key,
            "Nadeshiko API Key",
            "Paste your Nadeshiko API key:",
            true,
        ),
        ConfigField::NadeshikoPageSize => edit_number_bounded(
            &mut cfg.nadeshiko.page_size,
            "Nadeshiko Page Size",
            "Results per page (1-50):",
            (1, 50),
        ),
        ConfigField::NadeshikoCacheTtlHours => edit_u64_bounded(
            &mut cfg.nadeshiko.cache_ttl_hours,
            "Nadeshiko Cache TTL",
            "Hours to cache search results (0 disables):",
            (0, 720),
        ),
        ConfigField::NadeshikoTimeoutSecs => edit_u64_bounded(
            &mut cfg.nadeshiko.request_timeout_seconds,
            "Nadeshiko Timeout",
            "HTTP timeout in seconds (1-60):",
            (1, 60),
        ),
        ConfigField::NadeshikoPreferI1 => {
            cfg.nadeshiko.prefer_i1 = !cfg.nadeshiko.prefer_i1;
            Ok(())
        }
        _ => Ok(()),
    }
}

fn apply_grammar_audio_field(field: ConfigField, cfg: &mut AppConfig) -> Result<()> {
    match field {
        ConfigField::GrammarEnabled => {
            cfg.grammar.enabled = !cfg.grammar.enabled;
            Ok(())
        }
        ConfigField::GrammarLanguage => edit_string_into(
            &mut cfg.grammar.language,
            "Grammar Language",
            "Explanation language (e.g. English, Kannada):",
            false,
        ),
        ConfigField::GrammarCacheEnabled => {
            cfg.grammar.cache_enabled = !cfg.grammar.cache_enabled;
            Ok(())
        }
        ConfigField::AudioStepMs => edit_u64_bounded(
            &mut cfg.audio_editor.step_ms,
            "Audio Trim Step",
            "Fine step in ms (10-5000):",
            (10, 5_000),
        ),
        ConfigField::AudioLargeStepMs => edit_u64_bounded(
            &mut cfg.audio_editor.large_step_ms,
            "Audio Large Step",
            "Shift+Arrow step in ms (10-10000):",
            (10, 10_000),
        ),
        ConfigField::AudioMinDurationMs => edit_u64_bounded(
            &mut cfg.audio_editor.minimum_duration_ms,
            "Audio Min Duration",
            "Minimum clip duration in ms (100-10000):",
            (100, 10_000),
        ),
        _ => Ok(()),
    }
}

fn apply_field(field: ConfigField, cfg: &mut AppConfig) -> Result<bool> {
    match field {
        ConfigField::ResetDefaults => *cfg = AppConfig::default(),
        ConfigField::SaveAndExit => {
            cfg.save()?;
            return Ok(true);
        }
        _ => {
            apply_general_field(field, cfg)?;
            apply_dict_anki_field(field, cfg)?;
            apply_nadeshiko_field(field, cfg)?;
            apply_grammar_audio_field(field, cfg)?;
        }
    }
    Ok(false)
}

pub fn configure_interactive(cfg: &mut AppConfig) -> Result<()> {
    let mut cursor = 0usize;
    loop {
        let entries = build_config_entries(cfg);
        let items: Vec<SelectItem> = entries.iter().map(|(_, item)| item.clone()).collect();
        let spec = SelectSpec {
            title: "Settings",
            subtitle: "All settings saved in ~/.config/kotonoha/config.toml",
            help: "Press Enter to edit. Esc exits without saving.",
            items: &items,
            default_idx: cursor.min(items.len().saturating_sub(1)),
        };
        let Some(idx) = run_select(&spec)? else {
            return Ok(());
        };
        cursor = idx;
        if apply_field(entries[idx].0, cfg)? {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_menu_exposes_all_quality_settings_and_masks_keys() {
        let mut cfg = AppConfig::default();
        cfg.nadeshiko.api_key = Some("nade_example_1234567890".to_string());
        let entries = build_config_entries(&cfg);
        for expected in [
            ConfigField::MaxAlternatives,
            ConfigField::NadeshikoEnabled,
            ConfigField::NadeshikoApiKey,
            ConfigField::NadeshikoPageSize,
            ConfigField::NadeshikoCacheTtlHours,
            ConfigField::NadeshikoTimeoutSecs,
            ConfigField::NadeshikoPreferI1,
            ConfigField::GrammarEnabled,
            ConfigField::GrammarLanguage,
            ConfigField::GrammarCacheEnabled,
            ConfigField::AudioStepMs,
            ConfigField::AudioLargeStepMs,
            ConfigField::AudioMinDurationMs,
            ConfigField::SaveAndExit,
        ] {
            assert!(
                entries.iter().any(|(f, _)| *f == expected),
                "missing config field: {expected:?}"
            );
        }
        let (_, key_item) = entries
            .iter()
            .find(|(f, _)| *f == ConfigField::NadeshikoApiKey)
            .expect("nadeshiko key item");
        assert!(!key_item.badge.contains("1234567890"));
    }
}
