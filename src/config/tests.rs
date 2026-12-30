use super::*;

#[test]
fn promote_model_moves_winner_to_front_without_dropping_fallbacks() {
    let mut ai = AiSettings {
        gemini_model: "gemini-3.5-flash-lite".to_string(),
        fallback_models: vec![
            "gemini-3.5-flash-lite".to_string(),
            "gemini-3.8-flash".to_string(),
            "gemini-3.6-flash".to_string(),
            "gemini-4-hydrogen".to_string(),
        ],
        ..AiSettings::default()
    };

    assert!(ai.promote_model("gemini-3.6-flash"));
    assert_eq!(ai.gemini_model, "gemini-3.6-flash");
    assert_eq!(
        ai.fallback_models,
        vec![
            "gemini-3.6-flash",
            "gemini-3.5-flash-lite",
            "gemini-3.8-flash",
            "gemini-4-hydrogen",
        ]
    );
    assert!(!ai.promote_model("gemini-3.6-flash"));
}

#[test]
fn persist_ai_model_order_updates_disk_config() {
    let temp_dir = std::env::temp_dir().join(format!("kotonoha_cfg_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);

    let changed = AppConfig::persist_ai_model_order_in_dir(&temp_dir, "gemini-3.6-flash")
        .expect("persist initial model order");
    assert!(changed);

    let saved: AppConfig = toml::from_str(
        &std::fs::read_to_string(temp_dir.join("config.toml")).expect("read saved config"),
    )
    .expect("parse saved config");
    assert_eq!(saved.ai.gemini_model, "gemini-3.6-flash");
    assert_eq!(saved.ai.fallback_models[0], "gemini-3.6-flash");

    let unchanged = AppConfig::persist_ai_model_order_in_dir(&temp_dir, "gemini-3.6-flash")
        .expect("idempotent second call");
    assert!(!unchanged);

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn legacy_config_with_groq_and_cloudflare_fields_still_loads_gemini() {
    let legacy_toml = r#"
media_dir = "/tmp/media"
db_path = "/tmp/kotonoha.db"

[ai]
enable_ai = true
primary_provider = "groq"
cloudflare_account_id = "acct"
cloudflare_api_token = "tok"
cloudflare_model = "@cf/qwen/qwen3.8-27b"
groq_api_key = "gsk_old"
groq_model = "qwen/qwen3.8-27b"
gemini_api_key = "AIza_test_key"
gemini_model = "gemini-3.5-flash-lite"
"#;

    let parsed: AppConfig = toml::from_str(legacy_toml).expect("legacy config must deserialize");
    assert!(parsed.ai.enable_ai);
    assert_eq!(parsed.ai.gemini_api_key.as_deref(), Some("AIza_test_key"));
    assert_eq!(parsed.ai.gemini_model, "gemini-3.5-flash-lite");
    assert!(parsed.ai.has_valid_api_key());
}

#[test]
fn preparation_defaults_to_two_and_bounds_parallelism() -> anyhow::Result<()> {
    for (input, expected) in [
        ("", 2),
        ("parallelism=0", 1),
        ("parallelism=1", 1),
        ("parallelism=3", 3),
        ("parallelism=90", 4),
    ] {
        let settings: PreparationSettings = toml::from_str(input)?;
        assert_eq!(settings.parallelism(), expected);
    }
    Ok(())
}

#[test]
fn auto_audio_is_opt_in_and_survives_restart() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("config.toml");
    std::fs::write(
        &file,
        "media_dir = 'media'\ndb_path = 'test.db'\n[audio_editor]\nstep_ms = 75",
    )?;
    let mut config = AppConfig::load_disk_config_without_env_keys(dir.path())?;
    assert!(!config.audio_editor.auto_audio);
    for enabled in [true, false] {
        config.audio_editor.auto_audio = enabled;
        config.save_to_dir(dir.path())?;
        config = AppConfig::load_disk_config_without_env_keys(dir.path())?;
        assert_eq!(config.audio_editor.auto_audio, enabled);
        assert_eq!(config.audio_editor.step_ms, 75);
    }
    Ok(())
}
