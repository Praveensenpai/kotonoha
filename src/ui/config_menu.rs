use anyhow::Result;
use console::Style;

use super::kit::{run_select, run_text_input, SelectItem, SelectSpec, TextSpec};
use super::theme::Theme;

mod ai;

use ai::{print_ai_config, short_key_preview};

fn print_anki_and_limits(
    cfg: &crate::config::AppConfig,
    cyan: &Style,
    yellow: &Style,
    dim: &Style,
) {
    let anki_status = if cfg.anki.enable_sync {
        green_label("true")
    } else {
        yellow.apply_to("false")
    };
    println!("  • Anki Sync Enabled:     {anki_status}");
    println!(
        "  • AnkiConnect URL:       {}",
        dim.apply_to(&cfg.anki.connect_url)
    );
    println!(
        "  • Anki Deck Name:        {}",
        cyan.apply_to(&cfg.anki.deck_name)
    );
    println!(
        "  • Anki Model Name:       {}",
        dim.apply_to(&cfg.anki.model_name)
    );
    println!(
        "  • Max Definition Senses: {}",
        cyan.apply_to(cfg.dict.max_definition_senses)
    );
    println!(
        "  • Max Glosses / Sense:   {}",
        cyan.apply_to(cfg.dict.max_glosses_per_sense)
    );
    println!(
        "  • AI Batch Size:         {}",
        cyan.apply_to(cfg.ai.ai_batch_size)
    );
    println!(
        "  • AI Cache TTL:          {} min",
        cyan.apply_to(cfg.ai.ai_cache_ttl_minutes)
    );
    println!(
        "  • Max Alternatives:      {}",
        cyan.apply_to(cfg.mining.effective_max_alternatives())
    );
    println!(
        "  • Nadeshiko Search:      {} (key: {}, page: {}, ttl: {}h)",
        if cfg.nadeshiko.enabled { "on" } else { "off" },
        cfg.nadeshiko.key_source_label(),
        cfg.nadeshiko.effective_page_size(),
        cfg.nadeshiko.cache_ttl_hours
    );
    println!(
        "  • Grammar Breakdown:     {} ({}, cache: {})",
        if cfg.grammar.enabled { "on" } else { "off" },
        cfg.grammar.language,
        if cfg.grammar.cache_enabled {
            "on"
        } else {
            "off"
        }
    );
    println!(
        "  • Audio Trim Steps:      {}ms / {}ms (min {}ms)\n",
        cfg.audio_editor.effective_step_ms(),
        cfg.audio_editor.effective_large_step_ms(),
        cfg.audio_editor.effective_min_duration_ms()
    );
}

fn green_label(text: &str) -> console::StyledObject<&str> {
    Style::new().green().bold().apply_to(text)
}

pub fn show_config(cfg: &crate::config::AppConfig) {
    let cyan = Style::new().cyan().bold();
    let yellow = Style::new().yellow().bold();
    let dim = Style::new().dim();
    let storage_label = match cfg.bundle_storage {
        crate::config::BundleStorageStrategy::Colocated => "colocated (same folder)",
        crate::config::BundleStorageStrategy::Central => {
            "central (~/.local/share/kotonoha/bundles)"
        }
        crate::config::BundleStorageStrategy::Subfolder => "subfolder (.koto/)",
    };
    println!("\nKOTONOHA CONFIGURATION\n");
    println!(
        "  • Card Limit:            {}",
        cyan.apply_to(cfg.default_card_limit)
    );
    println!(
        "  • Max Cached Cards:      {}",
        cyan.apply_to(cfg.max_cached_cards)
    );
    println!(
        "  • Media Directory:       {}",
        dim.apply_to(cfg.media_dir.display())
    );
    println!(
        "  • Database Path:         {}",
        dim.apply_to(cfg.db_path.display())
    );
    println!(
        "  • Bundle Storage:        {}",
        cyan.apply_to(storage_label)
    );
    println!(
        "  • Bundles Directory:     {}",
        dim.apply_to(cfg.bundles_dir.display())
    );
    let ai_status = if cfg.ai.enable_ai {
        green_label("true")
    } else {
        yellow.apply_to("false")
    };
    println!("  • Enable AI:             {ai_status}");
    print_ai_config(cfg, &cyan, &yellow, &dim);
    print_anki_and_limits(cfg, &cyan, &yellow, &dim);
}

fn build_config_items(cfg: &crate::config::AppConfig) -> Vec<SelectItem> {
    let key_display = short_key_preview(
        cfg.ai.has_valid_gemini_key(),
        cfg.ai.gemini_api_key.as_deref(),
        3,
    );
    let nadeshiko_key_display = short_key_preview(
        cfg.nadeshiko.has_api_key(),
        cfg.nadeshiko.resolved_api_key().as_deref(),
        4,
    );
    let storage_name = match cfg.bundle_storage {
        crate::config::BundleStorageStrategy::Colocated => "colocated",
        crate::config::BundleStorageStrategy::Central => "central",
        crate::config::BundleStorageStrategy::Subfolder => "subfolder",
    };
    vec![
        SelectItem::simple("Default Card Limit")
            .with_badge(cfg.default_card_limit.to_string(), Theme::CYAN),
        SelectItem::simple("Max Cached Cards")
            .with_badge(cfg.max_cached_cards.to_string(), Theme::CYAN),
        SelectItem::simple("Gemini API Key")
            .with_badge(key_display, Theme::YELLOW)
            .with_detail("Masked input. Stored in ~/.config/kotonoha/config.toml."),
        SelectItem::simple("Gemini Model").with_badge(cfg.ai.gemini_model.clone(), Theme::LAVENDER),
        SelectItem::simple("Enable AI Disambiguation").with_badge(
            if cfg.ai.enable_ai { "on" } else { "off" },
            if cfg.ai.enable_ai {
                Theme::GREEN
            } else {
                Theme::MUTED
            },
        ),
        SelectItem::simple("Bundle Storage Strategy").with_badge(storage_name, Theme::LAVENDER),
        SelectItem::simple("Anki Deck Name").with_badge(cfg.anki.deck_name.clone(), Theme::CYAN),
        SelectItem::simple("AnkiConnect URL")
            .with_badge(cfg.anki.connect_url.clone(), Theme::SUBTEXT),
        SelectItem::simple("Max Definition Senses")
            .with_badge(cfg.dict.max_definition_senses.to_string(), Theme::CYAN),
        SelectItem::simple("Max Glosses per Sense")
            .with_badge(cfg.dict.max_glosses_per_sense.to_string(), Theme::CYAN),
        SelectItem::simple("AI Batch Size")
            .with_badge(cfg.ai.ai_batch_size.to_string(), Theme::CYAN),
        SelectItem::simple("AI Cache TTL (minutes)")
            .with_badge(format!("{}m", cfg.ai.ai_cache_ttl_minutes), Theme::CYAN),
        SelectItem::simple("Max Local Alternatives").with_badge(
            cfg.mining.effective_max_alternatives().to_string(),
            Theme::CYAN,
        ),
        SelectItem::simple("Nadeshiko Online Search").with_badge(
            if cfg.nadeshiko.enabled { "on" } else { "off" },
            if cfg.nadeshiko.enabled {
                Theme::GREEN
            } else {
                Theme::MUTED
            },
        ),
        SelectItem::simple("Nadeshiko API Key")
            .with_badge(nadeshiko_key_display, Theme::YELLOW)
            .with_detail("Masked input. Stored in ~/.config/kotonoha/config.toml."),
        SelectItem::simple("Nadeshiko Prefer i+1").with_badge(
            if cfg.nadeshiko.prefer_i1 { "on" } else { "off" },
            if cfg.nadeshiko.prefer_i1 {
                Theme::GREEN
            } else {
                Theme::MUTED
            },
        ),
        SelectItem::simple("Grammar Breakdown").with_badge(
            if cfg.grammar.enabled { "on" } else { "off" },
            if cfg.grammar.enabled {
                Theme::GREEN
            } else {
                Theme::MUTED
            },
        ),
        SelectItem::simple("Audio Trim Step (ms)").with_badge(
            format!("{}ms", cfg.audio_editor.effective_step_ms()),
            Theme::CYAN,
        ),
        SelectItem::simple("Reset to Defaults").with_badge("reset", Theme::RED),
        SelectItem::simple("Save & Exit").with_badge("save", Theme::GREEN),
    ]
}

fn prompt_usize(title: &str, prompt: &str, current: usize) -> Result<Option<usize>> {
    let default = current.to_string();
    let val = run_text_input(&TextSpec {
        title,
        prompt,
        default_value: &default,
        masked: false,
    })?;
    Ok(val.and_then(|s| s.trim().parse::<usize>().ok()))
}

fn select_gemini_model(cfg: &mut crate::config::AppConfig) -> Result<()> {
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
    } else if let Some(custom) = run_text_input(&TextSpec {
        title: "Custom Model",
        prompt: "Enter Gemini model identifier:",
        default_value: &cfg.ai.gemini_model,
        masked: false,
    })? {
        if !custom.trim().is_empty() {
            cfg.ai.gemini_model = custom.trim().to_string();
        }
    }
    Ok(())
}

fn edit_bundle_storage(cfg: &mut crate::config::AppConfig) -> Result<()> {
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
        Some(0) => cfg.bundle_storage = crate::config::BundleStorageStrategy::Colocated,
        Some(1) => cfg.bundle_storage = crate::config::BundleStorageStrategy::Central,
        Some(2) => cfg.bundle_storage = crate::config::BundleStorageStrategy::Subfolder,
        _ => {}
    }
    Ok(())
}

fn edit_number(value: &mut usize, title: &str, prompt: &str, min: usize) -> Result<()> {
    if let Some(n) = prompt_usize(title, prompt, *value)? {
        *value = n.max(min);
    }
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
fn apply_config_index(idx: usize, cfg: &mut crate::config::AppConfig) -> Result<bool> {
    match idx {
        0 => edit_number(
            &mut cfg.default_card_limit,
            "Card Limit",
            "Default cards per session:",
            0,
        )?,
        1 => edit_number(
            &mut cfg.max_cached_cards,
            "Max Cached Cards",
            "Keep in media dir (0 disables):",
            0,
        )?,
        2 => {
            if let Some(value) = edit_string(
                "Gemini API Key",
                "Paste your API key:",
                cfg.ai.gemini_api_key.as_deref().unwrap_or_default(),
                true,
            )? {
                cfg.ai.gemini_api_key = Some(value);
            }
        }
        3 => select_gemini_model(cfg)?,
        4 => cfg.ai.enable_ai = !cfg.ai.enable_ai,
        5 => edit_bundle_storage(cfg)?,
        6 => {
            let field = &mut cfg.anki.deck_name;
            if let Some(value) =
                edit_string("Anki Deck Name", "Target deck in Anki:", field, false)?
            {
                *field = value;
            }
        }
        7 => {
            let field = &mut cfg.anki.connect_url;
            if let Some(value) = edit_string(
                "AnkiConnect URL",
                "Local AnkiConnect endpoint:",
                field,
                false,
            )? {
                *field = value;
            }
        }
        8..=11 => edit_limits(idx, cfg)?,
        12 => {
            let mut n = cfg.mining.effective_max_alternatives();
            edit_number(
                &mut n,
                "Max Alternatives",
                "Local examples kept per word (1-20):",
                1,
            )?;
            cfg.mining.max_alternatives = n.min(20);
        }
        13 => cfg.nadeshiko.enabled = !cfg.nadeshiko.enabled,
        14 => {
            if let Some(value) = edit_string(
                "Nadeshiko API Key",
                "Paste your Nadeshiko API key:",
                cfg.nadeshiko.api_key.as_deref().unwrap_or_default(),
                true,
            )? {
                cfg.nadeshiko.api_key = Some(value);
            }
        }
        15 => cfg.nadeshiko.prefer_i1 = !cfg.nadeshiko.prefer_i1,
        16 => cfg.grammar.enabled = !cfg.grammar.enabled,
        17 => {
            let mut n = cfg.audio_editor.effective_step_ms() as usize;
            edit_number(&mut n, "Audio Trim Step", "Fine step in milliseconds:", 10)?;
            cfg.audio_editor.step_ms = (n as u64).min(5_000);
        }
        18 => *cfg = crate::config::AppConfig::default(),
        19 => {
            cfg.save()?;
            return Ok(true);
        }
        _ => {}
    }
    Ok(false)
}

pub fn configure_interactive(cfg: &mut crate::config::AppConfig) -> Result<()> {
    loop {
        let items = build_config_items(cfg);
        let spec = SelectSpec {
            title: "Settings",
            subtitle: "Edit kotonoha configuration (~/.config/kotonoha/config.toml)",
            help: "Press Enter to edit an option. Esc exits without saving.",
            items: &items,
            default_idx: 0,
        };
        let Some(idx) = run_select(&spec)? else {
            return Ok(());
        };
        if apply_config_index(idx, cfg)? {
            return Ok(());
        }
    }
}

fn edit_limits(idx: usize, cfg: &mut crate::config::AppConfig) -> Result<()> {
    match idx {
        8 => edit_number(
            &mut cfg.dict.max_definition_senses,
            "Definition Senses",
            "Max senses per card:",
            0,
        )?,
        9 => edit_number(
            &mut cfg.dict.max_glosses_per_sense,
            "Glosses per Sense",
            "Max glosses shown:",
            0,
        )?,
        10 => edit_number(
            &mut cfg.ai.ai_batch_size,
            "AI Batch Size",
            "Cards per AI request:",
            1,
        )?,
        11 => edit_number(
            &mut cfg.ai.ai_cache_ttl_minutes,
            "AI Cache TTL",
            "Minutes to cache AI results (0 disables):",
            0,
        )?,
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_menu_includes_nadeshiko_api_key_masked() {
        let mut cfg = crate::config::AppConfig::default();
        cfg.nadeshiko.api_key = Some("nade_example_1234567890".to_string());
        let items = build_config_items(&cfg);
        let item = items
            .iter()
            .find(|i| i.label == "Nadeshiko API Key")
            .expect("Nadeshiko API Key menu item missing");
        assert!(!item.badge.contains("1234567890"), "key must stay masked");
        assert!(items.iter().any(|i| i.label == "Save & Exit"));
    }
}
