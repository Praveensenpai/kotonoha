use anyhow::Result;
use console::Style;
use inquire::{Select, Text};

pub fn show_config(cfg: &crate::config::AppConfig) {
    let cyan = Style::new().cyan().bold();
    let yellow = Style::new().yellow().bold();
    let green = Style::new().green().bold();
    let dim = Style::new().dim();

    println!("\n📋  K O T O N O H A   C O N F I G U R A T I O N\n");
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
    let storage_label = match cfg.bundle_storage {
        crate::config::BundleStorageStrategy::Colocated => "colocated (same folder)",
        crate::config::BundleStorageStrategy::Central => {
            "central (~/.local/share/kotonoha/bundles)"
        }
        crate::config::BundleStorageStrategy::Subfolder => "subfolder (.koto/)",
    };
    println!(
        "  • Bundle Storage:        {}",
        cyan.apply_to(storage_label)
    );
    println!(
        "  • Bundles Directory:     {}",
        dim.apply_to(cfg.bundles_dir.display())
    );
    let ai_status = if cfg.ai.enable_ai {
        green.apply_to("true")
    } else {
        yellow.apply_to("false")
    };
    println!("  • Enable AI:             {ai_status}");
    println!(
        "  • Groq Model (Primary):  {}",
        cyan.apply_to(&cfg.ai.groq_model)
    );
    let groq_key_status = if cfg.ai.has_valid_groq_key() {
        mask_key(cfg.ai.groq_api_key.as_deref())
    } else {
        "Not set".to_string()
    };
    println!(
        "  • Groq Key:              {}",
        yellow.apply_to(groq_key_status)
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
    let key_status = if cfg.ai.has_valid_gemini_key() {
        mask_key(cfg.ai.gemini_api_key.as_deref())
    } else {
        "Not set".to_string()
    };
    println!("  • Gemini Key:            {}", yellow.apply_to(key_status));
    let anki_status = if cfg.anki.enable_sync {
        green.apply_to("true")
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
    println!();
}

pub fn configure_interactive(cfg: &mut crate::config::AppConfig) -> Result<()> {
    let cyan = Style::new().cyan().bold();
    let green = Style::new().green().bold();

    loop {
        let groq_key_display = if cfg.ai.has_valid_groq_key() {
            let k = cfg.ai.groq_api_key.as_deref().unwrap_or("");
            format!("{}...", &k[..4.min(k.len())])
        } else {
            "Not Set".to_string()
        };
        let key_display = if cfg.ai.has_valid_gemini_key() {
            let k = cfg.ai.gemini_api_key.as_deref().unwrap_or("");
            format!("{}...", &k[..3.min(k.len())])
        } else {
            "Not Set".to_string()
        };

        let storage_name = match cfg.bundle_storage {
            crate::config::BundleStorageStrategy::Colocated => "colocated",
            crate::config::BundleStorageStrategy::Central => "central",
            crate::config::BundleStorageStrategy::Subfolder => "subfolder",
        };

        let options = vec![
            format!(
                "🎴  Default Card Limit         [Current: {}]",
                cfg.default_card_limit
            ),
            format!(
                "💾  Max Cached Cards           [Current: {}]",
                cfg.max_cached_cards
            ),
            format!(
                "🔑  Groq API Key (Primary)   [Current: {}]",
                groq_key_display
            ),
            format!(
                "🚀  Groq Model               [Current: {}]",
                cfg.ai.groq_model
            ),
            format!("🔑  Gemini API Key           [Current: {}]", key_display),
            format!(
                "🤖  Gemini Model               [Current: {}]",
                cfg.ai.gemini_model
            ),
            format!(
                "⚡  Enable AI Disambiguation   [Current: {}]",
                cfg.ai.enable_ai
            ),
            format!(
                "📦  Bundle Storage Strategy     [Current: {}]",
                storage_name
            ),
            format!(
                "📦  Anki Deck Name             [Current: {}]",
                cfg.anki.deck_name
            ),
            format!(
                "🔌  AnkiConnect URL            [Current: {}]",
                cfg.anki.connect_url
            ),
            format!(
                "📖  Max Definition Senses      [Current: {}]",
                cfg.dict.max_definition_senses
            ),
            format!(
                "📝  Max Glosses per Sense      [Current: {}]",
                cfg.dict.max_glosses_per_sense
            ),
            format!(
                "🔢  AI Batch Size              [Current: {}]",
                cfg.ai.ai_batch_size
            ),
            format!(
                "⌛  AI Cache TTL (minutes)     [Current: {} min]",
                cfg.ai.ai_cache_ttl_minutes
            ),
            "🔄  Reset to Default Values".to_string(),
            "💾  Save & Exit".to_string(),
        ];

        let choice = Select::new("Select configuration option to edit:", options)
            .with_page_size(12)
            .prompt()?;

        if choice.contains("Default Card Limit") {
            let input = Text::new("Enter default card limit per session:")
                .with_default(&cfg.default_card_limit.to_string())
                .prompt()?;
            if let Ok(num) = input.trim().parse::<usize>() {
                cfg.default_card_limit = num;
                println!(" ✔ Card limit set to {}", cyan.apply_to(num));
            }
        } else if choice.contains("Max Cached Cards") {
            let input = Text::new(
                "Enter maximum cached cards to keep in media dir (0 to disable cleanup):",
            )
            .with_default(&cfg.max_cached_cards.to_string())
            .prompt()?;
            if let Ok(num) = input.trim().parse::<usize>() {
                cfg.max_cached_cards = num;
                println!(" ✔ Max cached cards set to {}", cyan.apply_to(num));
            }
        } else if choice.contains("Groq API Key") {
            let current_key = cfg.ai.groq_api_key.clone().unwrap_or_default();
            let input = Text::new("Enter Groq API key:")
                .with_default(&current_key)
                .prompt()?;
            let trimmed = input.trim();
            if !trimmed.is_empty() {
                cfg.ai.groq_api_key = Some(trimmed.to_string());
                println!(" ✔ Groq API key updated.");
            }
        } else if choice.contains("Groq Model") {
            edit_groq_model(cfg, &cyan)?;
        } else if choice.contains("Gemini API Key") {
            let current_key = cfg.ai.gemini_api_key.clone().unwrap_or_default();
            let input = Text::new("Enter Gemini API key:")
                .with_default(&current_key)
                .prompt()?;
            let trimmed = input.trim();
            if !trimmed.is_empty() {
                cfg.ai.gemini_api_key = Some(trimmed.to_string());
                println!(" ✔ Gemini API key updated.");
            }
        } else if choice.contains("Gemini Model") {
            let models = vec![
                "gemini-3.5-flash-lite",
                "gemini-3.8-flash",
                "gemini-3.6-flash",
                "gemini-4-hydrogen",
                "gemini-3.1-flash-lite",
                "✍ Enter custom model",
            ];
            let selected_model = Select::new("Select Gemini model:", models).prompt()?;
            if selected_model.contains("custom model") {
                let custom = Text::new("Enter custom model name:").prompt()?;
                if !custom.trim().is_empty() {
                    cfg.ai.gemini_model = custom.trim().to_string();
                }
            } else {
                cfg.ai.gemini_model = selected_model.to_string();
            }
            println!(" ✔ Model set to {}", cyan.apply_to(&cfg.ai.gemini_model));
        } else if choice.contains("Enable AI Disambiguation") {
            cfg.ai.enable_ai = !cfg.ai.enable_ai;
            println!(
                " ✔ AI Disambiguation {}",
                if cfg.ai.enable_ai {
                    green.apply_to("Enabled")
                } else {
                    cyan.apply_to("Disabled")
                }
            );
        } else if choice.contains("Anki Deck Name") {
            let input = Text::new("Enter Anki deck name:")
                .with_default(&cfg.anki.deck_name)
                .prompt()?;
            if !input.trim().is_empty() {
                cfg.anki.deck_name = input.trim().to_string();
                println!(" ✔ Anki deck set to {}", cyan.apply_to(&cfg.anki.deck_name));
            }
        } else if choice.contains("AnkiConnect URL") {
            let input = Text::new("Enter AnkiConnect URL:")
                .with_default(&cfg.anki.connect_url)
                .prompt()?;
            if !input.trim().is_empty() {
                cfg.anki.connect_url = input.trim().to_string();
            }
        } else if choice.contains("Max Definition Senses") {
            let input = Text::new("Enter max definition senses:")
                .with_default(&cfg.dict.max_definition_senses.to_string())
                .prompt()?;
            if let Ok(num) = input.trim().parse::<usize>() {
                cfg.dict.max_definition_senses = num;
            }
        } else if choice.contains("Max Glosses per Sense") {
            let input = Text::new("Enter max glosses per sense:")
                .with_default(&cfg.dict.max_glosses_per_sense.to_string())
                .prompt()?;
            if let Ok(num) = input.trim().parse::<usize>() {
                cfg.dict.max_glosses_per_sense = num;
            }
        } else if choice.contains("AI Batch Size") {
            let input = Text::new("Enter AI batch size (cards per Gemini request):")
                .with_default(&cfg.ai.ai_batch_size.to_string())
                .prompt()?;
            if let Ok(num) = input.trim().parse::<usize>() {
                cfg.ai.ai_batch_size = num.max(1);
                println!(
                    " ✔ AI batch size set to {}",
                    cyan.apply_to(cfg.ai.ai_batch_size)
                );
            }
        } else if choice.contains("AI Cache TTL") {
            let input = Text::new("Enter AI analysis cache TTL in minutes (0 to disable cache):")
                .with_default(&cfg.ai.ai_cache_ttl_minutes.to_string())
                .prompt()?;
            if let Ok(num) = input.trim().parse::<usize>() {
                cfg.ai.ai_cache_ttl_minutes = num;
                println!(" ✔ AI Cache TTL set to {} minutes", cyan.apply_to(num));
            }
        } else if choice.contains("Bundle Storage Strategy") {
            edit_bundle_storage(cfg, &cyan)?;
        } else if choice.contains("Reset to Default Values") {
            *cfg = crate::config::AppConfig::default();
            println!(" 🔄 Config reset to default values.");
        } else if choice.contains("Save & Exit") {
            cfg.save()?;
            println!(" ✨ Configuration saved to ~/.config/kotonoha/config.toml!");
            break;
        }
    }
    Ok(())
}

fn edit_bundle_storage(cfg: &mut crate::config::AppConfig, cyan: &Style) -> Result<()> {
    let storage_options = vec![
        "colocated - Save .koto alongside original source file",
        "central - Save to central bundles directory (~/.local/share/kotonoha/bundles)",
        "subfolder - Save to .koto/ subfolder inside source folder",
    ];
    if let Ok(picked) = Select::new("Choose bundle storage strategy:", storage_options).prompt() {
        if picked.starts_with("colocated") {
            cfg.bundle_storage = crate::config::BundleStorageStrategy::Colocated;
        } else if picked.starts_with("central") {
            cfg.bundle_storage = crate::config::BundleStorageStrategy::Central;
        } else if picked.starts_with("subfolder") {
            cfg.bundle_storage = crate::config::BundleStorageStrategy::Subfolder;
        }
        let label = picked.split_whitespace().next().unwrap_or("");
        println!(" ✔ Bundle storage strategy set to {}", cyan.apply_to(label));
    }
    Ok(())
}

fn mask_key(key: Option<&str>) -> String {
    let Some(k) = key else {
        return "Not set".to_string();
    };
    let mask_len = k.len().saturating_sub(6);
    format!("{}{} (Set)", &k[..3.min(k.len())], "*".repeat(mask_len))
}

fn edit_groq_model(cfg: &mut crate::config::AppConfig, cyan: &Style) -> Result<()> {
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
