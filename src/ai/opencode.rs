use anyhow::{bail, Context, Result};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

use super::prompt::build_batch_prompt;
use super::{format_timeout, parse_analysis_results, BatchAnalysisOutcome, CardBatchInput};

pub struct OpenCodeAiService;

impl OpenCodeAiService {
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

    pub async fn analyze_batch(
        model: &str,
        cards: &[CardBatchInput<'_>],
        warnings: Vec<String>,
    ) -> Result<BatchAnalysisOutcome> {
        let prompt = format!("Do not use any tools. {}", build_batch_prompt(cards));
        let mut cmd = Command::new("opencode");
        cmd.args(["run", "-m", model, "--format", "json", &prompt])
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let output = tokio::time::timeout(Self::DEFAULT_TIMEOUT, cmd.output())
            .await
            .map_err(|_| {
                anyhow::anyhow!(
                    "OpenCode request timed out after {}",
                    format_timeout(Self::DEFAULT_TIMEOUT)
                )
            })?
            .context("Failed to execute `opencode` CLI")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            let detail = format_opencode_failure_detail(&stdout, &stderr);
            bail!("OpenCode exited with status {}: {}", output.status, detail);
        }
        let text = extract_opencode_text(&stdout)?;

        let results = parse_analysis_results(&text)
            .with_context(|| format!("OpenCode returned invalid JSON for model {model}"))?;
        Ok(BatchAnalysisOutcome {
            results,
            model_used: format!("OpenCode ({model})"),
            warnings,
        })
    }
}

enum OpenCodeEvent {
    Text(String),
    Error(String),
    Ignore,
}

fn parse_opencode_event(line: &str) -> OpenCodeEvent {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return OpenCodeEvent::Ignore;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return OpenCodeEvent::Ignore;
    };
    match value.get("type").and_then(|v| v.as_str()) {
        Some("text") => value
            .get("part")
            .and_then(|p| p.get("text"))
            .and_then(|t| t.as_str())
            .map(|text| OpenCodeEvent::Text(text.to_string()))
            .unwrap_or(OpenCodeEvent::Ignore),
        Some("error") => {
            let msg = value
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("unknown OpenCode error");
            OpenCodeEvent::Error(msg.to_string())
        }
        _ => OpenCodeEvent::Ignore,
    }
}

pub(super) fn format_opencode_failure_detail(stdout: &str, stderr: &str) -> String {
    let trimmed_err = stderr.trim();
    if !trimmed_err.is_empty() {
        return trimmed_err.to_string();
    }
    extract_opencode_text(stdout)
        .err()
        .map(|err| err.to_string())
        .unwrap_or_else(|| "unknown error".to_string())
}

pub(super) fn extract_opencode_text(stdout: &str) -> Result<String> {
    let mut combined = String::new();
    let mut last_error: Option<String> = None;

    for line in stdout.lines() {
        match parse_opencode_event(line) {
            OpenCodeEvent::Text(text) => combined.push_str(&text),
            OpenCodeEvent::Error(msg) => last_error = Some(msg),
            OpenCodeEvent::Ignore => {}
        }
    }

    if let Some(err) = last_error {
        if combined.trim().is_empty() {
            bail!("{err}");
        }
    }
    if combined.trim().is_empty() {
        bail!("OpenCode returned no text output");
    }
    Ok(combined)
}

#[cfg(test)]
mod tests {
    use super::extract_opencode_text;

    #[test]
    fn extracts_and_joins_text_events() {
        let raw = r#"{"type":"step_start","part":{}}
{"type":"text","part":{"text":"{\"results\":["}}
{"type":"text","part":{"text":"{\"card_index\":0}]}"}}"#;
        let out = extract_opencode_text(raw).expect("should parse text events");
        assert_eq!(out, r#"{"results":[{"card_index":0}]}"#);
    }

    #[test]
    fn surfaces_error_event_when_no_text() {
        let raw = r#"{"type":"error","error":{"message":"model unavailable"}}"#;
        let err = extract_opencode_text(raw).expect_err("should fail on error event");
        assert!(err.to_string().contains("model unavailable"));
    }

    #[test]
    fn fails_when_stdout_has_no_text_events() {
        let err = extract_opencode_text("{\"type\":\"step_start\"}\n")
            .expect_err("should fail with empty text");
        assert!(err.to_string().contains("no text output"));
    }

    #[test]
    fn failure_detail_prefers_stderr_over_empty_stdout() {
        let detail = super::format_opencode_failure_detail("", "model not found\n");
        assert_eq!(detail, "model not found");
    }

    #[test]
    fn failure_detail_falls_back_to_stdout_error_event() {
        let raw = r#"{"type":"error","error":{"message":"quota reached"}}"#;
        let detail = super::format_opencode_failure_detail(raw, "");
        assert!(detail.contains("quota reached"));
    }
}
