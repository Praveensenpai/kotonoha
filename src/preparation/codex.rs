use anyhow::{anyhow, ensure, Context, Result};
use serde_json::{json, Value};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::time::timeout;

#[derive(Debug, Clone, Copy)]
pub(crate) struct CodexQuotaStatus {
    pub remaining: f64,
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct CodexQuotaExhausted {
    pub remaining: f64,
    pub resets_at: Option<i64>,
    pub message: String,
}

impl std::fmt::Display for CodexQuotaExhausted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CodexQuotaExhausted {}

pub(super) fn parse_limits(data: &Value) -> Result<CodexQuotaStatus> {
    ensure!(
        data["ordinaryUsageAllowed"] != false,
        "Codex usage is blocked"
    );
    let quota = data
        .pointer("/rateLimitsByLimitId/codex")
        .filter(|v| v.is_object())
        .unwrap_or(&data["rateLimits"]);
    ensure!(
        quota["spendControlReached"] != true && quota["rateLimitReachedType"].is_null(),
        "Codex limit reached"
    );
    let mut best: Option<CodexQuotaStatus> = None;
    for key in ["primary", "secondary"] {
        if quota[key].is_null() {
            continue;
        }
        let used = quota[key]["usedPercent"]
            .as_f64()
            .context("Invalid Codex usage window")?;
        ensure!((0.0..=100.0).contains(&used), "Invalid Codex usage");
        let rem = 100.0 - used;
        let resets_at = quota[key]["resetsAt"].as_i64();
        if used >= 90.0 {
            return Err(anyhow::Error::new(CodexQuotaExhausted {
                remaining: rem,
                resets_at,
                message: format!("Codex {key} quota has {rem:.1}% remaining (10% hard stop)"),
            }));
        }
        if best.is_none_or(|b| rem < b.remaining) {
            best = Some(CodexQuotaStatus {
                remaining: rem,
                resets_at,
            });
        }
    }
    best.context("No Codex quota reported. Sign in to Codex with ChatGPT.")
}

#[cfg(test)]
pub(super) fn check_limits(data: &Value) -> Result<f64> {
    parse_limits(data).map(|s| s.remaining)
}

pub(super) async fn status() -> Result<CodexQuotaStatus> {
    timeout(Duration::from_secs(20), quota())
        .await
        .context("Codex quota check timed out")?
}

async fn quota() -> Result<CodexQuotaStatus> {
    let mut server = Command::new("codex")
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("Install the Codex CLI and sign in")?;
    let input = server.stdin.as_mut().context("Missing Codex input")?;
    let mut lines = BufReader::new(server.stdout.take().context("Missing Codex output")?).lines();
    let requests = [
        json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"kotonoha","version":env!("CARGO_PKG_VERSION")}}}),
        json!({"method":"initialized","params":{}}),
        json!({"id":2,"method":"account/rateLimits/read","params":{}}),
    ];
    for request in requests {
        input.write_all(format!("{request}\n").as_bytes()).await?;
    }
    while let Some(line) = lines.next_line().await? {
        let event: Value = serde_json::from_str(&line)?;
        if event["id"] == 2 {
            ensure!(
                event["error"].is_null(),
                "Could not check quota. Check Codex login and connectivity."
            );
            return parse_limits(&event["result"]);
        }
    }
    Err(anyhow!("Codex exited before reporting quota"))
}

pub(super) async fn review(prompt: String) -> Result<Vec<super::review::Decision>> {
    timeout(Duration::from_secs(300), execute(prompt))
        .await
        .context("Codex review timed out")
        .context(super::InvalidBatch)?
}

async fn execute(prompt: String) -> Result<Vec<super::review::Decision>> {
    let dir = tempfile::tempdir()?;
    let schema = dir.path().join("schema.json");
    let result = dir.path().join("result.json");
    std::fs::write(&schema, include_str!("review.schema.json"))?;
    let mut child = Command::new("codex")
        .current_dir(dir.path())
        .args([
            "exec",
            "--model",
            "gpt-6.3-astra",
            "--effort",
            "high",
            "--ephemeral",
            "--skip-git-repo-check",
            "--sandbox",
            "read-only",
            "--ignore-user-config",
            "--web-search",
            "disabled",
            "--no-subagents",
            "--disable",
            "apps",
            "--disable",
            "plugins",
            "--disable",
            "shell_tool",
            "--disable",
            "unified_exec",
            "--output-schema",
        ])
        .arg(schema)
        .arg("--output-last-message")
        .arg(&result)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let mut input = child.stdin.take().context("Missing Codex input")?;
    input.write_all(prompt.as_bytes()).await?;
    drop(input);
    ensure!(
        child.wait().await?.success(),
        "Codex review failed. Check the CLI version, login and connection."
    );
    let reply: super::review::Reply =
        serde_json::from_slice(&std::fs::read(result)?).context(super::InvalidBatch)?;
    Ok(reply.lines)
}
