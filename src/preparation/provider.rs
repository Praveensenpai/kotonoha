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
                .context("agy review timed out")?,
        }
    }
}

async fn agy(prompt: String) -> Result<Vec<Decision>> {
    let dir = tempfile::tempdir()?;
    let output = Command::new("agy")
        .current_dir(dir.path())
        .args([
            "-p",
            &prompt,
            "--model",
            "gemini-helium-high",
            "--effort",
            "high",
            "--disable-slash-commands",
            "--mode",
            "plan",
            "--print-timeout",
            "300s",
            "--json-schema",
            include_str!("review.schema.json"),
            "--output-format",
            "json",
        ])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .output()
        .await
        .context("Install agy and sign in")?;
    ensure!(
        output.status.success(),
        "agy review failed. Check Gemini Helium access, quota and login."
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let response = value
        .get("structured_output")
        .or_else(|| value.get("response"))
        .unwrap_or(&value);
    let parsed: Reply = match response.as_str() {
        Some(text) => serde_json::from_str(text)?,
        None => serde_json::from_value(response.clone())?,
    };
    Ok(parsed.lines)
}
