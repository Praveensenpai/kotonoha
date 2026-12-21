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
        let text = extract_opencode_text(&stdout)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!(
                "OpenCode exited with status {}: {}",
                output.status,
                stderr.trim()
            );
        }

        let results = parse_analysis_results(&text)
            .with_context(|| format!("OpenCode returned invalid JSON for model {model}"))?;
        Ok(BatchAnalysisOutcome {
            results,
            model_used: format!("OpenCode ({model})"),
            warnings,
        })
    }
}

pub(super) fn extract_opencode_text(stdout: &str) -> Result<String> {
    let mut combined = String::new();
    let mut last_error: Option<String> = None;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        match value.get("type").and_then(|v| v.as_str()) {
            Some("text") => {
                if let Some(text) = value
                    .get("part")
                    .and_then(|p| p.get("text"))
                    .and_then(|t| t.as_str())
                {
                    combined.push_str(text);
                }
            }
            Some("error") => {
                let msg = value
                    .get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(|m| m.as_str())
                    .unwrap_or("unknown OpenCode error");
                last_error = Some(msg.to_string());
            }
            _ => {}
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
}
