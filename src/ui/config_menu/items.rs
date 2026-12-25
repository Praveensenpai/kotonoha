use super::ai::short_key_preview;
use crate::config::{AppConfig, BundleStorageStrategy};
use crate::ui::kit::SelectItem;
use crate::ui::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConfigField {
    DefaultCardLimit,
    MaxCachedCards,
    GeminiApiKey,
    GeminiModel,
    EnableAi,
    BundleStorage,
    AnkiDeckName,
    AnkiConnectUrl,
    MaxDefinitionSenses,
    MaxGlossesPerSense,
    AiBatchSize,
    AiCacheTtlMinutes,
    MaxAlternatives,
    NadeshikoEnabled,
    NadeshikoApiKey,
    NadeshikoPageSize,
    NadeshikoCacheTtlHours,
    NadeshikoTimeoutSecs,
    NadeshikoPreferI1,
    GrammarEnabled,
    GrammarLanguage,
    GrammarCacheEnabled,
    AudioStepMs,
    AudioLargeStepMs,
    AudioMinDurationMs,
    ResetDefaults,
    SaveAndExit,
}

fn on_off_item(label: &str, enabled: bool) -> SelectItem {
    SelectItem::simple(label).with_badge(
        if enabled { "on" } else { "off" },
        if enabled { Theme::GREEN } else { Theme::MUTED },
    )
}

fn storage_label(strategy: BundleStorageStrategy) -> &'static str {
    match strategy {
        BundleStorageStrategy::Colocated => "colocated",
        BundleStorageStrategy::Central => "central",
        BundleStorageStrategy::Subfolder => "subfolder",
    }
}

pub(super) fn build_config_entries(cfg: &AppConfig) -> Vec<(ConfigField, SelectItem)> {
    let gemini_badge = short_key_preview(
        cfg.ai.has_valid_gemini_key(),
        cfg.ai.gemini_api_key.as_deref(),
        3,
    );
    let nadeshiko_badge = short_key_preview(
        cfg.nadeshiko.has_api_key(),
        cfg.nadeshiko.resolved_api_key().as_deref(),
        4,
    );
    vec![
        (
            ConfigField::DefaultCardLimit,
            SelectItem::simple("Default Card Limit")
                .with_badge(cfg.default_card_limit.to_string(), Theme::CYAN),
        ),
        (
            ConfigField::MaxCachedCards,
            SelectItem::simple("Max Cached Cards")
                .with_badge(cfg.max_cached_cards.to_string(), Theme::CYAN),
        ),
        (
            ConfigField::GeminiApiKey,
            SelectItem::simple("Gemini API Key")
                .with_badge(gemini_badge, Theme::YELLOW)
                .with_detail("Masked input. Stored in ~/.config/kotonoha/config.toml."),
        ),
        (
            ConfigField::GeminiModel,
            SelectItem::simple("Gemini Model")
                .with_badge(cfg.ai.gemini_model.clone(), Theme::LAVENDER),
        ),
        (
            ConfigField::EnableAi,
            on_off_item("Enable AI Disambiguation", cfg.ai.enable_ai),
        ),
        (
            ConfigField::BundleStorage,
            SelectItem::simple("Bundle Storage Strategy")
                .with_badge(storage_label(cfg.bundle_storage), Theme::LAVENDER),
        ),
        (
            ConfigField::AnkiDeckName,
            SelectItem::simple("Anki Deck Name")
                .with_badge(cfg.anki.deck_name.clone(), Theme::CYAN),
        ),
        (
            ConfigField::AnkiConnectUrl,
            SelectItem::simple("AnkiConnect URL")
                .with_badge(cfg.anki.connect_url.clone(), Theme::SUBTEXT),
        ),
        (
            ConfigField::MaxDefinitionSenses,
            SelectItem::simple("Max Definition Senses")
                .with_badge(cfg.dict.max_definition_senses.to_string(), Theme::CYAN),
        ),
        (
            ConfigField::MaxGlossesPerSense,
            SelectItem::simple("Max Glosses per Sense")
                .with_badge(cfg.dict.max_glosses_per_sense.to_string(), Theme::CYAN),
        ),
        (
            ConfigField::AiBatchSize,
            SelectItem::simple("AI Batch Size")
                .with_badge(cfg.ai.ai_batch_size.to_string(), Theme::CYAN),
        ),
        (
            ConfigField::AiCacheTtlMinutes,
            SelectItem::simple("AI Cache TTL (minutes)")
                .with_badge(format!("{}m", cfg.ai.ai_cache_ttl_minutes), Theme::CYAN),
        ),
        (
            ConfigField::MaxAlternatives,
            SelectItem::simple("Mining: Max Local Alternatives").with_badge(
                cfg.mining.effective_max_alternatives().to_string(),
                Theme::CYAN,
            ),
        ),
        (
            ConfigField::NadeshikoEnabled,
            on_off_item("Nadeshiko: Enabled", cfg.nadeshiko.enabled),
        ),
        (
            ConfigField::NadeshikoApiKey,
            SelectItem::simple("Nadeshiko: API Key")
                .with_badge(nadeshiko_badge, Theme::YELLOW)
                .with_detail("Masked input. Stored in ~/.config/kotonoha/config.toml."),
        ),
        (
            ConfigField::NadeshikoPageSize,
            SelectItem::simple("Nadeshiko: Page Size")
                .with_badge(cfg.nadeshiko.effective_page_size().to_string(), Theme::CYAN),
        ),
        (
            ConfigField::NadeshikoCacheTtlHours,
            SelectItem::simple("Nadeshiko: Cache TTL (hours)")
                .with_badge(format!("{}h", cfg.nadeshiko.cache_ttl_hours), Theme::CYAN),
        ),
        (
            ConfigField::NadeshikoTimeoutSecs,
            SelectItem::simple("Nadeshiko: Timeout (seconds)").with_badge(
                format!("{}s", cfg.nadeshiko.effective_timeout_secs()),
                Theme::CYAN,
            ),
        ),
        (
            ConfigField::NadeshikoPreferI1,
            on_off_item("Nadeshiko: Prefer i+1", cfg.nadeshiko.prefer_i1),
        ),
        (
            ConfigField::GrammarEnabled,
            on_off_item("Grammar: Enabled", cfg.grammar.enabled),
        ),
        (
            ConfigField::GrammarLanguage,
            SelectItem::simple("Grammar: Language")
                .with_badge(cfg.grammar.language.clone(), Theme::LAVENDER),
        ),
        (
            ConfigField::GrammarCacheEnabled,
            on_off_item("Grammar: Cache Enabled", cfg.grammar.cache_enabled),
        ),
        (
            ConfigField::AudioStepMs,
            SelectItem::simple("Audio Editor: Step (ms)").with_badge(
                format!("{}ms", cfg.audio_editor.effective_step_ms()),
                Theme::CYAN,
            ),
        ),
        (
            ConfigField::AudioLargeStepMs,
            SelectItem::simple("Audio Editor: Large Step (ms)").with_badge(
                format!("{}ms", cfg.audio_editor.effective_large_step_ms()),
                Theme::CYAN,
            ),
        ),
        (
            ConfigField::AudioMinDurationMs,
            SelectItem::simple("Audio Editor: Min Duration (ms)").with_badge(
                format!("{}ms", cfg.audio_editor.effective_min_duration_ms()),
                Theme::CYAN,
            ),
        ),
        (
            ConfigField::ResetDefaults,
            SelectItem::simple("Reset to Defaults").with_badge("reset", Theme::RED),
        ),
        (
            ConfigField::SaveAndExit,
            SelectItem::simple("Save & Exit").with_badge("save", Theme::GREEN),
        ),
    ]
}
