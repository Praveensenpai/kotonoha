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
