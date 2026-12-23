use anyhow::Result;
use console::Style;
use inquire::{Select, Text};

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

fn config_menu_options(cfg: &crate::config::AppConfig) -> Vec<String> {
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
        format!(
            "🎴  Default Card Limit         [Current: {}]",
            cfg.default_card_limit
        ),
        format!(
            "💾  Max Cached Cards           [Current: {}]",
            cfg.max_cached_cards
        ),
        format!("🔑  Gemini API Key           [Current: {key_display}]"),
        format!(
            "🤖  Gemini Model               [Current: {}]",
            cfg.ai.gemini_model
        ),
        format!(
            "⚡  Enable AI Disambiguation   [Current: {}]",
            cfg.ai.enable_ai
        ),
        format!("📦  Bundle Storage Strategy     [Current: {storage_name}]"),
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
    ]
}

fn prompt_usize(prompt: &str, current: usize) -> Result<Option<usize>> {
    let input = Text::new(prompt)
        .with_default(&current.to_string())
        .prompt()?;
    Ok(input.trim().parse::<usize>().ok())
}

fn select_gemini_model(cfg: &mut crate::config::AppConfig, cyan: &Style) -> Result<()> {
    let models = vec![
        "gemini-3.5-flash-lite",
        "gemini-3.8-flash",
        "gemini-3.6-flash",
        "gemini-4-hydrogen",
        "gemini-3.1-flash-lite",
        "✍ Enter custom model",
    ];
    let selected = Select::new("Select Gemini model:", models).prompt()?;
    if selected.contains("custom model") {
        let custom = Text::new("Enter custom model name:").prompt()?;
        if !custom.trim().is_empty() {
            cfg.ai.gemini_model = custom.trim().to_string();
        }
    } else {
        cfg.ai.gemini_model = selected.to_string();
    }
    println!(" ✔ Model set to {}", cyan.apply_to(&cfg.ai.gemini_model));
    Ok(())
}

fn handle_config_choice(
    choice: &str,
    cfg: &mut crate::config::AppConfig,
    cyan: &Style,
) -> Result<bool> {
    if choice.contains("Default Card Limit") {
        if let Some(num) = prompt_usize(
            "Enter default card limit per session:",
            cfg.default_card_limit,
        )? {
            cfg.default_card_limit = num;
            println!(" ✔ Card limit set to {}", cyan.apply_to(num));
        }
    } else if choice.contains("Max Cached Cards") {
        if let Some(num) = prompt_usize(
            "Enter maximum cached cards to keep in media dir (0 to disable cleanup):",
            cfg.max_cached_cards,
        )? {
            cfg.max_cached_cards = num;
            println!(" ✔ Max cached cards set to {}", cyan.apply_to(num));
        }
    } else if choice.contains("Gemini API Key") {
        let current = cfg.ai.gemini_api_key.clone().unwrap_or_default();
        let input = Text::new("Enter Gemini API key:")
            .with_default(&current)
            .prompt()?;
        if !input.trim().is_empty() {
            cfg.ai.gemini_api_key = Some(input.trim().to_string());
            println!(" ✔ Gemini API key updated.");
        }
    } else if choice.contains("Gemini Model") {
        select_gemini_model(cfg, cyan)?;
    } else if choice.contains("Enable AI Disambiguation") {
        cfg.ai.enable_ai = !cfg.ai.enable_ai;
        let state = if cfg.ai.enable_ai {
            green_label("Enabled")
        } else {
            cyan.apply_to("Disabled")
        };
        println!(" ✔ AI Disambiguation {state}");
    } else if choice.contains("Bundle Storage Strategy") {
        edit_bundle_storage(cfg, cyan)?;
    } else if choice.contains("Reset to Default Values") {
        *cfg = crate::config::AppConfig::default();
        println!(" 🔄 Config reset to default values.");
    } else if choice.contains("Save & Exit") {
        cfg.save()?;
        println!(" ✨ Configuration saved to ~/.config/kotonoha/config.toml!");
        return Ok(true);
    } else {
        handle_secondary_config_choice(choice, cfg, cyan)?;
    }
    Ok(false)
}

fn handle_secondary_config_choice(
    choice: &str,
    cfg: &mut crate::config::AppConfig,
    cyan: &Style,
) -> Result<()> {
    if choice.contains("Anki Deck Name") {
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
        if let Some(num) = prompt_usize(
            "Enter max definition senses:",
            cfg.dict.max_definition_senses,
        )? {
            cfg.dict.max_definition_senses = num;
        }
    } else if choice.contains("Max Glosses per Sense") {
        if let Some(num) = prompt_usize(
            "Enter max glosses per sense:",
            cfg.dict.max_glosses_per_sense,
        )? {
            cfg.dict.max_glosses_per_sense = num;
        }
    } else if choice.contains("AI Batch Size") {
        if let Some(num) = prompt_usize(
            "Enter AI batch size (cards per Gemini request):",
            cfg.ai.ai_batch_size,
        )? {
            cfg.ai.ai_batch_size = num.max(1);
            println!(
                " ✔ AI batch size set to {}",
                cyan.apply_to(cfg.ai.ai_batch_size)
            );
        }
    } else if choice.contains("AI Cache TTL") {
        if let Some(num) = prompt_usize(
            "Enter AI analysis cache TTL in minutes (0 to disable cache):",
            cfg.ai.ai_cache_ttl_minutes,
        )? {
            cfg.ai.ai_cache_ttl_minutes = num;
            println!(" ✔ AI Cache TTL set to {} minutes", cyan.apply_to(num));
        }
    }
    Ok(())
}

pub fn configure_interactive(cfg: &mut crate::config::AppConfig) -> Result<()> {
    let cyan = Style::new().cyan().bold();
    loop {
        let choice = Select::new(
            "Select configuration option to edit:",
            config_menu_options(cfg),
        )
        .with_page_size(12)
        .prompt()?;
        if handle_config_choice(&choice, cfg, &cyan)? {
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
