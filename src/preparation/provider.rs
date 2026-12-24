use super::{
    codex,
    review::{Decision, Reply},
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{fmt, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Provider {
    #[serde(rename = "gpt-6.3-astra-high")]
    Codex,
    #[serde(rename = "gemini-helium-high")]
    Agy,
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Codex => "Codex (GPT-6.3 Astra, High)",
            Self::Agy => "agy (Gemini Helium, High)",
        })
    }
}

impl Provider {
    pub(super) async fn review(self, prompt: String) -> Result<Vec<Decision>> {
        match self {
            Self::Codex => codex::review(prompt).await,
            Self::Agy => timeout(Duration::from_secs(310), agy(prompt))
                .await
                .context("agy review timed out")
                .context(super::InvalidBatch)?,
        }
    }
}

async fn agy(prompt: String) -> Result<Vec<Decision>> {
    use tokio::io::AsyncWriteExt;
    let dir = tempfile::tempdir()?;
    let mut child = Command::new("agy")
        .current_dir(dir.path())
        .args([
            "-p",
            "",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--model",
            "gemini-helium-high",
            "--effort",
            "high",
            "--disable-slash-commands",
            "--print-timeout",
            "300s",
            "--json-schema",
            include_str!("review.schema.json"),
        ])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not launch agy")?;
    let request = serde_json::json!({"event":"user","message":{"role":"user","content":prompt}});
    let mut input = child.stdin.take().context("Missing agy input")?;
    let mut bytes = serde_json::to_vec(&request)?;
    bytes.push(b'\n');
    let write = async move { input.write_all(&bytes).await };
    let (sent, output) = tokio::join!(write, child.wait_with_output());
    let output = output?;
    ensure!(
        output.status.success(),
        "agy review failed. Check Gemini Helium access, quota and login"
    );
    sent?;
    parse_stream(&output.stdout)
}

pub(super) fn parse_stream(bytes: &[u8]) -> Result<Vec<Decision>> {
    let event = bytes
        .split(|&c| c == b'\n')
        .rev()
        .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
        .find(|v| v["event"] == "result")
        .context("Missing agy result")?;
    let result = &event["result"];
    ensure!(
        result["status"] == "SUCCESS" && result["error"].is_null(),
        "agy review failed. Check Gemini Helium access, quota and login"
    );
    let response = result
        .get("structured_output")
        .filter(|v| !v.is_null())
        .unwrap_or(&result["response"]);
    let parsed: Reply = match response.as_str() {
        Some(text) => serde_json::from_str(text),
        None => serde_json::from_value(response.clone()),
    }
    .context(super::InvalidBatch)?;
    Ok(parsed.lines)
}
