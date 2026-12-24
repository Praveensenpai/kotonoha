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
        "  • AI Cache TTL:          {} min\n",
        cyan.apply_to(cfg.ai.ai_cache_ttl_minutes)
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

fn apply_config_index(idx: usize, cfg: &mut crate::config::AppConfig) -> Result<bool> {
    match idx {
        0 => {
            if let Some(n) = prompt_usize(
                "Card Limit",
                "Default cards per session:",
                cfg.default_card_limit,
            )? {
                cfg.default_card_limit = n;
            }
        }
        1 => {
            if let Some(n) = prompt_usize(
                "Max Cached Cards",
                "Keep in media dir (0 disables):",
                cfg.max_cached_cards,
            )? {
                cfg.max_cached_cards = n;
            }
        }
        2 => {
            let current = cfg.ai.gemini_api_key.clone().unwrap_or_default();
            if let Some(v) = run_text_input(&TextSpec {
                title: "Gemini API Key",
                prompt: "Paste your API key:",
                default_value: &current,
                masked: true,
            })? {
                if !v.trim().is_empty() {
                    cfg.ai.gemini_api_key = Some(v.trim().to_string());
                }
            }
        }
        3 => select_gemini_model(cfg)?,
        4 => cfg.ai.enable_ai = !cfg.ai.enable_ai,
        5 => edit_bundle_storage(cfg)?,
        6 => {
            if let Some(v) = run_text_input(&TextSpec {
                title: "Anki Deck Name",
                prompt: "Target deck in Anki:",
                default_value: &cfg.anki.deck_name,
                masked: false,
            })? {
                if !v.trim().is_empty() {
                    cfg.anki.deck_name = v.trim().to_string();
                }
            }
        }
        7 => {
            if let Some(v) = run_text_input(&TextSpec {
                title: "AnkiConnect URL",
                prompt: "Local AnkiConnect endpoint:",
                default_value: &cfg.anki.connect_url,
                masked: false,
            })? {
                if !v.trim().is_empty() {
                    cfg.anki.connect_url = v.trim().to_string();
                }
            }
        }
        8 => {
            if let Some(n) = prompt_usize(
                "Definition Senses",
                "Max senses per card:",
                cfg.dict.max_definition_senses,
            )? {
                cfg.dict.max_definition_senses = n;
            }
        }
        9 => {
            if let Some(n) = prompt_usize(
                "Glosses per Sense",
                "Max glosses shown:",
                cfg.dict.max_glosses_per_sense,
            )? {
                cfg.dict.max_glosses_per_sense = n;
            }
        }
        10 => {
            if let Some(n) = prompt_usize(
                "AI Batch Size",
                "Cards per AI request:",
                cfg.ai.ai_batch_size,
            )? {
                cfg.ai.ai_batch_size = n.max(1);
            }
        }
        11 => {
            if let Some(n) = prompt_usize(
                "AI Cache TTL",
                "Minutes to cache AI results (0 disables):",
                cfg.ai.ai_cache_ttl_minutes,
            )? {
                cfg.ai.ai_cache_ttl_minutes = n;
            }
        }
        12 => *cfg = crate::config::AppConfig::default(),
        13 => {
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
