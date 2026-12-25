use super::Report;
use crate::anki;
use crate::config::{cli_in_path, AiSettings, AnkiSettings, GrammarSettings, NadeshikoSettings};
use std::path::Path;
use std::time::Duration;

pub(super) fn tools(r: &mut Report) {
    if cli_in_path("ffmpeg") {
        r.ok("ffmpeg", "FFmpeg found");
    } else {
        r.error(
            "ffmpeg",
            "FFmpeg missing",
            "Install FFmpeg and put it on PATH for audio and screenshots.",
        );
    }
    if cli_in_path("ffprobe") {
        r.ok("ffprobe", "FFprobe found");
    } else {
        r.warn(
            "ffprobe",
            "FFprobe missing",
            "Install FFmpeg with ffprobe for frame rate detection.",
        );
    }
    if cli_in_path("mpv") {
        r.ok("player", "mpv found");
    } else if cli_in_path("ffplay") {
        r.ok("player", "ffplay available for playback");
    } else {
        r.warn(
            "player",
            "No audio player found",
            "Install mpv or ffplay for previews.",
        );
    }
    if crate::queue::companion_path().is_file() {
        r.ok("mpv_script", "mpv companion script installed");
    } else {
        r.warn(
            "mpv_script",
            "mpv companion script missing",
            "Launch Kotonoha normally once to install it, then restart mpv.",
        );
    }
    optional_tools(r);
}
fn optional_tools(r: &mut Report) {
    if cli_in_path("tesseract") {
        r.ok("ocr", "Tesseract found");
    } else {
        r.skip("ocr", "Tesseract unavailable for optional image subtitles.");
    }
    for (id, command, available, missing) in [
        (
            "codex_review",
            "codex",
            "Codex reviewer found",
            "Optional Codex reviewer missing",
        ),
        (
            "agy_review",
            "agy",
            "agy reviewer found",
            "Optional agy reviewer missing",
        ),
    ] {
        if cli_in_path(command) {
            r.ok(id, available);
        } else {
            r.skip(id, missing);
        }
    }
}

pub(super) fn ai(r: &mut Report, ai: &AiSettings) {
    if !ai.enable_ai {
        r.skip("ai", "Card analysis disabled");
        return;
    }
    for (id, enabled, available, label, fix) in [
        (
            "agy",
            ai.enable_agy && std::env::var_os("KOTONOHA_NO_AGY").is_none(),
            ai.has_agy_cli(),
            "agy card analysis",
            "Install agy and set its model in Settings.",
        ),
        (
            "opencode",
            ai.enable_opencode && std::env::var_os("KOTONOHA_NO_OPENCODE").is_none(),
            ai.has_opencode_cli(),
            "OpenCode card analysis",
            "Install OpenCode and set its model in Settings.",
        ),
        (
            "gemini",
            ai.gemini_api_key.is_some(),
            ai.has_valid_gemini_key() && !ai.gemini_model.trim().is_empty(),
            "Gemini configuration",
            "Check the Gemini key and model in Settings.",
        ),
    ] {
        if !enabled {
            r.skip(id, label);
        } else if available {
            r.ok(id, label);
        } else {
            r.warn(id, label, fix);
        }
    }
    if !(ai.has_agy_cli()
        || ai.has_opencode_cli()
        || ai.has_valid_gemini_key() && !ai.gemini_model.trim().is_empty())
    {
        r.warn(
            "ai",
            "No card analysis provider configured",
            "Configure a provider or disable AI in Settings.",
        );
    }
}

pub(super) async fn nadeshiko(r: &mut Report, cfg: &NadeshikoSettings, db_path: &Path) {
    if !cfg.enabled {
        r.skip("nadeshiko", "Nadeshiko online search disabled");
        return;
    }
    r.ok("nadeshiko", "Nadeshiko online search enabled");
    if cfg.has_api_key() {
        r.ok("nadeshiko_key", "Nadeshiko API key configured");
    } else {
        r.warn(
            "nadeshiko_key",
            "Nadeshiko API key not configured",
            "Set NADESHIKO_API_KEY in your environment for online sentence search.",
        );
    }
    if db_path.exists() {
        use sea_orm::sqlx::{self, sqlite::SqliteConnectOptions, ConnectOptions};
        let opts = SqliteConnectOptions::new()
            .filename(db_path)
            .read_only(true)
            .busy_timeout(Duration::from_secs(2));
        let ok = match opts.connect().await {
            Ok(mut conn) => {
                let res = sqlx::query("SELECT 1 FROM online_search_cache LIMIT 1")
                    .fetch_optional(&mut conn)
                    .await
                    .is_ok();
                let _ = sqlx::Connection::close(conn).await;
                res
            }
            Err(_) => false,
        };
        if ok {
            r.ok("online_cache", "Online search cache accessible");
        } else {
            r.skip(
                "online_cache",
                "Online search cache table initializes on first mining session.",
            );
        }
    } else {
        r.skip(
            "online_cache",
            "Online search cache will be created on first run.",
        );
    }
}

pub(super) fn grammar(r: &mut Report, cfg: &GrammarSettings, ai: &AiSettings) {
    if !cfg.enabled {
        r.skip("grammar", "On-demand grammar breakdown disabled");
        return;
    }
    if !ai.enable_ai {
        r.warn(
            "grammar",
            "Grammar enabled but AI is disabled",
            "Enable AI in Settings to generate new explanations (cached ones still work).",
        );
        return;
    }
    if ai.has_valid_api_key() {
        r.ok("grammar", "On-demand grammar breakdown ready");
    } else {
        r.warn(
            "grammar",
            "Grammar enabled without an available AI provider",
            "Install agy/opencode or set GEMINI_API_KEY for new grammar breakdowns.",
        );
    }
}

pub(super) async fn anki(r: &mut Report, cfg: &AnkiSettings) {
    if !cfg.enable_sync {
        r.skip("anki", "Anki sync disabled");
        return;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .redirect(reqwest::redirect::Policy::none())
        .build();
    let Ok(client) = client else {
        r.warn(
            "anki",
            "Anki check unavailable",
            "Check local HTTP client settings.",
        );
        return;
    };
    if !anki::anki_connected(&client, &cfg.connect_url).await {
        r.warn(
            "anki",
            "AnkiConnect unavailable",
            "Open Anki and check AnkiConnect and its URL.",
        );
        r.skip("anki_model", "Note type requires AnkiConnect.");
        return;
    }
    r.ok("anki", "AnkiConnect reachable");
    let fields = anki::anki_request(
        &client,
        &cfg.connect_url,
        "modelFieldNames",
        serde_json::json!({"modelName": cfg.model_name}),
    )
    .await;
    if fields
        .and_then(|v| anki::validate_model_fields(&v, &cfg.model_name))
        .is_ok()
    {
        r.ok("anki_model", "Anki note fields compatible");
    } else {
        r.warn(
            "anki_model",
            "Anki note type unavailable or incompatible",
            "Check the configured note type and Japanese sentences+ fields.",
        );
    }
}
