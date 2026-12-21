use anyhow::{bail, Context, Result};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

use super::prompt::build_batch_prompt;
use super::{format_timeout, parse_analysis_results, BatchAnalysisOutcome, CardBatchInput};

pub struct AgyAiService;

impl AgyAiService {
    pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

    pub async fn analyze_batch(
        model: &str,
        effort: &str,
        cards: &[CardBatchInput<'_>],
        warnings: Vec<String>,
    ) -> Result<BatchAnalysisOutcome> {
        let prompt = format!("Do not use any tools. {}", build_batch_prompt(cards));
        let timeout_arg = format_timeout(Self::DEFAULT_TIMEOUT);
        let mut cmd = Command::new("agy");
        cmd.args([
            "-p",
            &prompt,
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

        let output = tokio::time::timeout(Self::DEFAULT_TIMEOUT, cmd.output())
            .await
            .map_err(|_| anyhow::anyhow!("AGY request timed out after {timeout_arg}"))?
            .context("Failed to execute `agy` CLI")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let text = extract_agy_text(&stdout)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!(
                "AGY exited with status {}: {}",
                output.status,
                stderr.trim()
            );
        }

        let results = parse_analysis_results(&text)
            .with_context(|| format!("AGY returned invalid JSON for model {model}"))?;
        Ok(BatchAnalysisOutcome {
            results,
            model_used: format!("AGY ({model})"),
            warnings,
        })
    }
}

pub(super) fn extract_agy_text(stdout: &str) -> Result<String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        bail!("AGY returned empty output");
    }
    let value: serde_json::Value =
        serde_json::from_str(trimmed).context("AGY output was not valid JSON")?;
    if let Some(resp) = value.get("response").and_then(|v| v.as_str()) {
        if !resp.trim().is_empty() {
            return Ok(resp.to_string());
        }
    }
    if let Some(err) = value.get("error").and_then(|v| v.as_str()) {
        if !err.trim().is_empty() {
            bail!("{err}");
        }
    }
    bail!("AGY returned no response text")
}

#[cfg(test)]
mod tests {
    use super::extract_agy_text;

    #[test]
    fn extracts_response_field() {
        let raw = r#"{"conversation_id":"abc","status":"ok","response":"{\"results\":[]}"}"#;
        let out = extract_agy_text(raw).expect("should extract response");
        assert_eq!(out, r#"{"results":[]}"#);
    }

    #[test]
    fn surfaces_error_field_when_response_empty() {
        let raw = r#"{"status":"error","response":"","error":"quota exceeded"}"#;
        let err = extract_agy_text(raw).expect_err("should fail on error field");
        assert!(err.to_string().contains("quota exceeded"));
    }

    #[test]
    fn fails_on_empty_stdout() {
        let err = extract_agy_text("   ").expect_err("should fail on empty output");
        assert!(err.to_string().contains("empty output"));
    }
}
