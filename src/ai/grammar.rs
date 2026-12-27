pub mod prompt;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

use crate::config::AppConfig;
use crate::db::{Database, GrammarCacheWrite};

use super::agy::{extract_agy_text, format_agy_failure_detail};
use super::opencode::{extract_opencode_text, format_opencode_failure_detail};
use super::prompt::clean_json_text;
use super::{build_model_rotation, format_timeout, GeminiAiService};
pub use prompt::{build_grammar_prompt, GrammarPromptInput, GRAMMAR_PROMPT_VERSION};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GrammarToken {
    pub surface: String,
    #[serde(default)]
    pub reading: String,
    pub meaning: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GrammarPattern {
    pub pattern: String,
    pub meaning: String,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub jlpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GrammarConjugation {
    pub surface: String,
    #[serde(default)]
    pub base_form: String,
    #[serde(default)]
    pub form: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GrammarBreakdown {
    pub natural_translation: String,
    #[serde(default)]
    pub literal_translation: String,
    #[serde(default)]
    pub breakdown: Vec<GrammarToken>,
    #[serde(default)]
    pub patterns: Vec<GrammarPattern>,
    #[serde(default)]
    pub conjugations: Vec<GrammarConjugation>,
    #[serde(default)]
    pub nuance: String,
    #[serde(default)]
    pub register: String,
    #[serde(default)]
    pub uncertainties: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct GrammarExplanationOutcome {
    pub explanation: GrammarBreakdown,
    pub model_used: String,
    pub from_cache: bool,
}

pub fn grammar_cache_key(
    sentence: &str,
    target_word: &str,
    before_context: &[String],
    after_context: &[String],
    language: &str,
    prompt_version: &str,
) -> String {
    let payload = format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
        sentence.trim(),
        target_word.trim(),
        before_context.join("\u{1e}"),
        after_context.join("\u{1e}"),
        language.trim().to_lowercase(),
        prompt_version.trim()
    );
    let digest = md5::compute(payload.as_bytes());
    format!("grammar:{prompt_version}:{digest:x}")
}

pub fn parse_grammar_response(raw: &str) -> Result<GrammarBreakdown> {
    let cleaned = clean_json_text(raw);
    let parsed: GrammarBreakdown =
        serde_json::from_str(&cleaned).context("Grammar response was not valid JSON")?;
    if parsed.natural_translation.trim().is_empty() {
        bail!("Grammar response missing natural_translation");
    }
    if parsed.breakdown.is_empty() && parsed.patterns.is_empty() {
        bail!("Grammar response contained no breakdown or grammar patterns");
    }
    Ok(parsed)
}

pub struct GrammarRequest<'a> {
    pub sentence: &'a str,
    pub target_word: &'a str,
    pub target_reading: &'a str,
    pub before_context: &'a [String],
    pub after_context: &'a [String],
    pub force_refresh: bool,
}

async fn try_cached_grammar(
    db: &Database,
    key: &str,
    enabled: bool,
) -> Option<GrammarExplanationOutcome> {
    if !enabled {
        return None;
    }
    let cached = db.get_grammar_cache(key).await.ok()??;
    let explanation = parse_grammar_response(&cached.explanation_json).ok()?;
    Some(GrammarExplanationOutcome {
        explanation,
        model_used: cached.model_used,
        from_cache: true,
    })
}

async fn store_cached_grammar(
    db: &Database,
    key: &str,
    req: &GrammarRequest<'_>,
    language: &str,
    explanation: &GrammarBreakdown,
    model_used: &str,
) {
    let Ok(json_str) = serde_json::to_string(explanation) else {
        return;
    };
    let _ = db
        .put_grammar_cache(
            key,
            GrammarCacheWrite {
                sentence: req.sentence,
                target_word: req.target_word,
                language,
                prompt_version: GRAMMAR_PROMPT_VERSION,
                explanation_json: &json_str,
                model_used,
            },
        )
        .await;
}

pub async fn explain_grammar(
    client: &reqwest::Client,
    cfg: &AppConfig,
    db: &Database,
    req: &GrammarRequest<'_>,
) -> Result<GrammarExplanationOutcome> {
    let language = match cfg.grammar.language.trim() {
        "" => "English",
        s => s,
    };
    let key = grammar_cache_key(
        req.sentence,
        req.target_word,
        req.before_context,
        req.after_context,
        language,
        GRAMMAR_PROMPT_VERSION,
    );
    if !req.force_refresh {
        if let Some(hit) = try_cached_grammar(db, &key, cfg.grammar.cache_enabled).await {
            return Ok(hit);
        }
    }
    if !cfg.grammar.enabled {
        bail!("Grammar explanations are disabled in config.");
    }
    if !cfg.ai.enable_ai {
        bail!("AI is disabled in config and no cached explanation is available.");
    }
    let prompt_text = build_grammar_prompt(&GrammarPromptInput {
        sentence: req.sentence,
        target_word: req.target_word,
        target_reading: req.target_reading,
        before_context: req.before_context,
        after_context: req.after_context,
        language,
    });
    let (explanation, model_used) = run_grammar_providers(client, cfg, &prompt_text).await?;
    if cfg.grammar.cache_enabled {
        store_cached_grammar(db, &key, req, language, &explanation, &model_used).await;
    }
    Ok(GrammarExplanationOutcome {
        explanation,
        model_used,
        from_cache: false,
    })
}

async fn run_grammar_providers(
    client: &reqwest::Client,
    cfg: &AppConfig,
    prompt_text: &str,
) -> Result<(GrammarBreakdown, String)> {
    let mut errors = Vec::new();
    if cfg.ai.has_agy_cli() {
        match run_agy_grammar(&cfg.ai.agy_model, &cfg.ai.agy_effort, prompt_text).await {
            Ok(res) => return Ok(res),
            Err(err) => errors.push(format!("AGY: {err}")),
        }
    }
    if cfg.ai.has_opencode_cli() {
        match run_opencode_grammar(&cfg.ai.opencode_model, prompt_text).await {
            Ok(res) => return Ok(res),
            Err(err) => errors.push(format!("OpenCode: {err}")),
        }
    }
    if cfg.ai.has_valid_gemini_key() {
        if let Some(ref key) = cfg.ai.gemini_api_key {
            match run_gemini_grammar(client, cfg, key, prompt_text).await {
                Ok(res) => return Ok(res),
                Err(err) => errors.push(format!("Gemini: {err}")),
            }
        }
    }
    if errors.is_empty() {
        bail!("No AI provider available for grammar breakdown (install agy/opencode or set GEMINI_API_KEY).");
    }
    bail!("Grammar explanation failed ({})", errors.join("; "))
}

async fn run_agy_grammar(
    model: &str,
    effort: &str,
    prompt_text: &str,
) -> Result<(GrammarBreakdown, String)> {
    let timeout = Duration::from_secs(60);
    let timeout_arg = format_timeout(timeout);
    let mut cmd = Command::new("agy");
    cmd.args([
        "-p",
        prompt_text,
        "--model",
        model,
        "--effort",
        effort,
        "--output-format",
        "json",
        "--disable-slash-commands",
        "--print-timeout",
        &timeout_arg,
    ])
    .current_dir(std::env::temp_dir())
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("AGY grammar request timed out"))?
        .context("Failed to execute `agy`")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        bail!("{}", format_agy_failure_detail(&stdout, &stderr));
    }
    let text = extract_agy_text(&stdout)?;
    Ok((parse_grammar_response(&text)?, format!("AGY ({model})")))
}

async fn run_opencode_grammar(
    model: &str,
    prompt_text: &str,
) -> Result<(GrammarBreakdown, String)> {
    let timeout = Duration::from_secs(60);
    let mut cmd = Command::new("opencode");
    cmd.args(["run", "-m", model, "--format", "json", prompt_text])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("OpenCode grammar request timed out"))?
        .context("Failed to execute `opencode`")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        bail!("{}", format_opencode_failure_detail(&stdout, &stderr));
    }
    let text = extract_opencode_text(&stdout)?;
    Ok((
        parse_grammar_response(&text)?,
        format!("OpenCode ({model})"),
    ))
}

async fn run_gemini_grammar(
    client: &reqwest::Client,
    cfg: &AppConfig,
    api_key: &str,
    prompt_text: &str,
) -> Result<(GrammarBreakdown, String)> {
    let models = build_model_rotation(&cfg.ai.gemini_model, &cfg.ai.fallback_models);
    let payload = serde_json::json!({
        "contents": [{ "parts": [{ "text": prompt_text }] }],
        "generationConfig": { "temperature": 0.2, "responseMimeType": "application/json" }
    });
    let mut last_err = String::new();
    for model in &models {
        let url = format!(
            "{}/v1beta/models/{}:generateContent?key={}",
            GeminiAiService::DEFAULT_BASE_URL,
            urlencoding::encode(model),
            urlencoding::encode(api_key)
        );
        let resp = match tokio::time::timeout(
            Duration::from_secs(25),
            client.post(&url).json(&payload).send(),
        )
        .await
        {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                last_err = e.without_url().to_string();
                continue;
            }
            Err(_) => {
                last_err = "timed out".to_string();
                continue;
            }
        };
        if !resp.status().is_success() {
            last_err = format!("HTTP {}", resp.status().as_u16());
            continue;
        }
        let body: serde_json::Value = resp.json().await?;
        let text = body["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid Gemini grammar response structure"))?;
        return Ok((parse_grammar_response(text)?, model.clone()));
    }
    bail!("{last_err}")
}

#[cfg(test)]
mod tests;
