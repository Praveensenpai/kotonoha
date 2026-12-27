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

fn badge_item(label: &str, badge: impl Into<String>, color: ratatui::style::Color) -> SelectItem {
    SelectItem::simple(label).with_badge(badge, color)
}

fn push_general_entries(entries: &mut Vec<(ConfigField, SelectItem)>, cfg: &AppConfig) {
    let badge = short_key_preview(
        cfg.ai.has_valid_gemini_key(),
        cfg.ai.gemini_api_key.as_deref(),
        3,
    );
    let storage = storage_label(cfg.bundle_storage);
    let gemini = badge_item("Gemini API Key", badge, Theme::YELLOW)
        .with_detail("Masked input. Stored in ~/.config/kotonoha/config.toml.");
    entries.push((
        ConfigField::DefaultCardLimit,
        badge_item(
            "Default Card Limit",
            cfg.default_card_limit.to_string(),
            Theme::CYAN,
        ),
    ));
    entries.push((
        ConfigField::MaxCachedCards,
        badge_item(
            "Max Cached Cards",
            cfg.max_cached_cards.to_string(),
            Theme::CYAN,
        ),
    ));
    entries.push((ConfigField::GeminiApiKey, gemini));
    entries.push((
        ConfigField::GeminiModel,
        badge_item("Gemini Model", &cfg.ai.gemini_model, Theme::LAVENDER),
    ));
    entries.push((
        ConfigField::EnableAi,
        on_off_item("Enable AI Disambiguation", cfg.ai.enable_ai),
    ));
    entries.push((
        ConfigField::BundleStorage,
        badge_item("Bundle Storage Strategy", storage, Theme::LAVENDER),
    ));
}

fn push_dict_anki_entries(entries: &mut Vec<(ConfigField, SelectItem)>, cfg: &AppConfig) {
    let alt = cfg.mining.effective_max_alternatives().to_string();
    let ttl = format!("{}m", cfg.ai.ai_cache_ttl_minutes);
    entries.push((
        ConfigField::AnkiDeckName,
        badge_item("Anki Deck Name", &cfg.anki.deck_name, Theme::CYAN),
    ));
    entries.push((
        ConfigField::AnkiConnectUrl,
        badge_item("AnkiConnect URL", &cfg.anki.connect_url, Theme::SUBTEXT),
    ));
    entries.push((
        ConfigField::MaxDefinitionSenses,
        badge_item(
            "Max Definition Senses",
            cfg.dict.max_definition_senses.to_string(),
            Theme::CYAN,
        ),
    ));
    entries.push((
        ConfigField::MaxGlossesPerSense,
        badge_item(
            "Max Glosses per Sense",
            cfg.dict.max_glosses_per_sense.to_string(),
            Theme::CYAN,
        ),
    ));
    entries.push((
        ConfigField::AiBatchSize,
        badge_item(
            "AI Batch Size",
            cfg.ai.ai_batch_size.to_string(),
            Theme::CYAN,
        ),
    ));
    entries.push((
        ConfigField::AiCacheTtlMinutes,
        badge_item("AI Cache TTL (minutes)", ttl, Theme::CYAN),
    ));
    entries.push((
        ConfigField::MaxAlternatives,
        badge_item("Mining: Max Local Alternatives", alt, Theme::CYAN),
    ));
}

fn push_nadeshiko_entries(entries: &mut Vec<(ConfigField, SelectItem)>, cfg: &AppConfig) {
    let badge = short_key_preview(
        cfg.nadeshiko.has_api_key(),
        cfg.nadeshiko.resolved_api_key().as_deref(),
        4,
    );
    let key = badge_item("Nadeshiko: API Key", badge, Theme::YELLOW)
        .with_detail("Masked input. Stored in ~/.config/kotonoha/config.toml.");
    let page = cfg.nadeshiko.effective_page_size().to_string();
    let ttl = format!("{}h", cfg.nadeshiko.cache_ttl_hours);
    let timeout = format!("{}s", cfg.nadeshiko.effective_timeout_secs());
    entries.push((
        ConfigField::NadeshikoEnabled,
        on_off_item("Nadeshiko: Enabled", cfg.nadeshiko.enabled),
    ));
    entries.push((ConfigField::NadeshikoApiKey, key));
    entries.push((
        ConfigField::NadeshikoPageSize,
        badge_item("Nadeshiko: Page Size", page, Theme::CYAN),
    ));
    entries.push((
        ConfigField::NadeshikoCacheTtlHours,
        badge_item("Nadeshiko: Cache TTL (hours)", ttl, Theme::CYAN),
    ));
    entries.push((
        ConfigField::NadeshikoTimeoutSecs,
        badge_item("Nadeshiko: Timeout (seconds)", timeout, Theme::CYAN),
    ));
    entries.push((
        ConfigField::NadeshikoPreferI1,
        on_off_item("Nadeshiko: Prefer i+1", cfg.nadeshiko.prefer_i1),
    ));
}

fn push_grammar_audio_entries(entries: &mut Vec<(ConfigField, SelectItem)>, cfg: &AppConfig) {
    let step = format!("{}ms", cfg.audio_editor.effective_step_ms());
    let large = format!("{}ms", cfg.audio_editor.effective_large_step_ms());
    let min = format!("{}ms", cfg.audio_editor.effective_min_duration_ms());
    entries.push((
        ConfigField::GrammarEnabled,
        on_off_item("Grammar: Enabled", cfg.grammar.enabled),
    ));
    entries.push((
        ConfigField::GrammarLanguage,
        badge_item("Grammar: Language", &cfg.grammar.language, Theme::LAVENDER),
    ));
    entries.push((
        ConfigField::GrammarCacheEnabled,
        on_off_item("Grammar: Cache Enabled", cfg.grammar.cache_enabled),
    ));
    entries.push((
        ConfigField::AudioStepMs,
        badge_item("Audio Editor: Step (ms)", step, Theme::CYAN),
    ));
    entries.push((
        ConfigField::AudioLargeStepMs,
        badge_item("Audio Editor: Large Step (ms)", large, Theme::CYAN),
    ));
    entries.push((
        ConfigField::AudioMinDurationMs,
        badge_item("Audio Editor: Min Duration (ms)", min, Theme::CYAN),
    ));
    entries.push((
        ConfigField::ResetDefaults,
        badge_item("Reset to Defaults", "reset", Theme::RED),
    ));
    entries.push((
        ConfigField::SaveAndExit,
        badge_item("Save & Exit", "save", Theme::GREEN),
    ));
}

pub(super) fn build_config_entries(cfg: &AppConfig) -> Vec<(ConfigField, SelectItem)> {
    let mut entries = Vec::with_capacity(27);
    push_general_entries(&mut entries, cfg);
    push_dict_anki_entries(&mut entries, cfg);
    push_nadeshiko_entries(&mut entries, cfg);
    push_grammar_audio_entries(&mut entries, cfg);
    entries
}
