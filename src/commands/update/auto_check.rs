use console::style;
use serde::{Deserialize, Serialize};
use std::io::IsTerminal;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{
    fetch_latest_release, install_release_into_target, is_outdated, resolve_target_binary_path,
    CURRENT_VERSION, LATEST_RELEASE_API,
};

pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
const UPDATE_CHECK_TIMEOUT_SECS: u64 = 2;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckCache {
    pub last_checked_unix: u64,
    pub latest_version: String,
}

pub fn update_check_cache_path() -> PathBuf {
    crate::config::default_data_dir().join("update_check.json")
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn should_skip_auto_update_check(first_arg: Option<&str>) -> bool {
    if std::env::var_os("KOTONOHA_NO_UPDATE_CHECK").is_some() {
        return true;
    }
    matches!(
        first_arg,
        Some(
            "update"
                | "--update"
                | "-u"
                | "--version"
                | "-v"
                | "-V"
                | "--help"
                | "-h"
                | "--h"
                | "--completions"
                | "completions"
        )
    )
}

pub fn is_check_due(cache_path: &Path, now_unix: u64) -> bool {
    let Ok(content) = std::fs::read_to_string(cache_path) else {
        return true;
    };
    let Ok(cache) = serde_json::from_str::<UpdateCheckCache>(&content) else {
        return true;
    };
    now_unix.saturating_sub(cache.last_checked_unix) >= UPDATE_CHECK_INTERVAL_SECS
}

pub fn save_check_cache(cache_path: &Path, now_unix: u64, latest_version: &str) {
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let cache = UpdateCheckCache {
        last_checked_unix: now_unix,
        latest_version: latest_version.to_string(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&cache) {
        let _ = std::fs::write(cache_path, json);
    }
}

fn reexec_updated_binary(target_exe: &Path) {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let err = std::process::Command::new(target_exe)
        .args(args)
        .env("KOTONOHA_NO_UPDATE_CHECK", "1")
        .exec();
    eprintln!(
        " ⚠️ Could not restart updated binary automatically ({err}). Please re-run your command."
    );
}

async fn prompt_and_install_update(release: &super::GitHubRelease, latest_version: &str) {
    println!(
        " {} Update available: {} → {}",
        style("⬆").yellow().bold(),
        style(CURRENT_VERSION).yellow(),
        style(latest_version).green().bold()
    );

    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        println!(
            "   Run {} to upgrade.",
            style("kotonoha update").cyan().bold()
        );
        return;
    }

    let confirm = crate::ui::kit::run_confirm(&crate::ui::kit::ConfirmSpec {
        title: "Update Available",
        message: "Install this kotonoha update now?",
        default_yes: true,
    });
    if !matches!(confirm, Ok(true)) {
        return;
    }

    let Ok(target_exe) = resolve_target_binary_path() else {
        return;
    };
    let download_client = reqwest::Client::new();
    match install_release_into_target(&download_client, release, &target_exe, false).await {
        Ok(companions) => {
            println!(
                " {} Updated kotonoha {} → {}! Restarting...",
                style("✔").green().bold(),
                style(CURRENT_VERSION).dim(),
                style(latest_version).green().bold()
            );
            for path in companions {
                println!("   Synced: {}", style(path).dim());
            }
            reexec_updated_binary(&target_exe);
        }
        Err(e) => {
            eprintln!(" ⚠️ Auto-update failed: {e}\n   Continuing with current version.");
        }
    }
}

/// Checks GitHub Releases at most once every 24 hours and interactively prompts to update.
pub async fn maybe_auto_check_for_updates(first_arg: Option<&str>) {
    if should_skip_auto_update_check(first_arg) {
        return;
    }

    let cache_path = update_check_cache_path();
    let now_unix = current_unix_secs();
    if !is_check_due(&cache_path, now_unix) {
        return;
    }

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(UPDATE_CHECK_TIMEOUT_SECS))
        .build()
    else {
        return;
    };

    let Ok(release) = fetch_latest_release(&client, LATEST_RELEASE_API).await else {
        return;
    };

    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    save_check_cache(&cache_path, now_unix, &latest_version);

    if is_outdated(CURRENT_VERSION, &release.tag_name).unwrap_or(false) {
        prompt_and_install_update(&release, &latest_version).await;
    }
}
