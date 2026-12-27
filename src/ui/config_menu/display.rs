use console::Style;

use super::ai::print_ai_config;
use crate::config::{AppConfig, BundleStorageStrategy};

fn green_label(text: &str) -> console::StyledObject<&str> {
    Style::new().green().bold().apply_to(text)
}

fn on_off_str(enabled: bool) -> &'static str {
    if enabled {
        "on"
    } else {
        "off"
    }
}

fn print_feature_limits(cfg: &AppConfig) {
    println!(
        "  • Nadeshiko Search:      {} (key: {}, page: {}, ttl: {}h, timeout: {}s, prefer i+1: {})",
        on_off_str(cfg.nadeshiko.enabled),
        cfg.nadeshiko.key_source_label(),
        cfg.nadeshiko.effective_page_size(),
        cfg.nadeshiko.cache_ttl_hours,
        cfg.nadeshiko.effective_timeout_secs(),
        on_off_str(cfg.nadeshiko.prefer_i1)
    );
    println!(
        "  • Grammar Breakdown:     {} ({}, cache: {})",
        on_off_str(cfg.grammar.enabled),
        cfg.grammar.language,
        on_off_str(cfg.grammar.cache_enabled)
    );
    println!(
        "  • Audio Trim Steps:      {}ms / {}ms (min {}ms)\n",
        cfg.audio_editor.effective_step_ms(),
        cfg.audio_editor.effective_large_step_ms(),
        cfg.audio_editor.effective_min_duration_ms()
    );
}

fn print_anki_and_limits(cfg: &AppConfig, cyan: &Style, yellow: &Style, dim: &Style) {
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
    print_feature_limits(cfg);
}

pub fn show_config(cfg: &AppConfig) {
    let (cyan, yellow, dim) = (
        Style::new().cyan().bold(),
        Style::new().yellow().bold(),
        Style::new().dim(),
    );
    let storage_label = match cfg.bundle_storage {
        BundleStorageStrategy::Colocated => "colocated (same folder)",
        BundleStorageStrategy::Central => "central (~/.local/share/kotonoha/bundles)",
        BundleStorageStrategy::Subfolder => "subfolder (.koto/)",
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
