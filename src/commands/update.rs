pub mod auto_check;
mod installer;
#[cfg(test)]
mod tests;

pub use auto_check::maybe_auto_check_for_updates;

use anyhow::{bail, Context, Result};
use console::style;
use installer::{
    download_archive_bytes, extract_release_archive, install_binary_atomically,
    install_companion_files,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const REPO_SLUG: &str = "Praveensenpai/kotonoha";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Praveensenpai/kotonoha/releases/latest";
const TARGET_ASSET_NAME: &str = "kotonoha-x86_64-unknown-linux-gnu.tar.gz";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Default, PartialEq, Eq)]
pub struct UpdateOptions {
    pub check_only: bool,
    pub force: bool,
    pub json: bool,
    pub show_help: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

#[derive(Debug, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Debug, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub html_url: Option<String>,
    pub assets: Vec<GitHubAsset>,
}

#[derive(Debug, Serialize)]
pub struct UpdateReport {
    pub current_version: String,
    pub latest_version: String,
    pub outdated: bool,
    pub updated: bool,
    pub check_only: bool,
    pub binary_path: String,
    pub asset_url: Option<String>,
    pub release_url: Option<String>,
}

/// Parses CLI arguments passed after `kotonoha update`.
pub fn parse_update_args(args: &[String]) -> Result<UpdateOptions> {
    let mut opts = UpdateOptions::default();
    for arg in args {
        match arg.as_str() {
            "--check" | "--dry-run" => opts.check_only = true,
            "--force" | "-f" => opts.force = true,
            "--json" => opts.json = true,
            "--help" | "-h" => opts.show_help = true,
            other => {
                bail!(
                    "Unknown option '{}' for 'kotonoha update'. Run 'kotonoha update --help' for usage.",
                    other
                );
            }
        }
    }
    Ok(opts)
}

fn print_update_help() {
    println!(
        "🌸 kotonoha update — Check for and install the latest release from {}",
        REPO_SLUG
    );
    println!("\nUSAGE:");
    println!("  kotonoha update [OPTIONS]");
    println!("  kotonoha --update [OPTIONS]");
    println!("\nOPTIONS:");
    println!("  --check, --dry-run    Check latest version without downloading or modifying files");
    println!("  -f, --force           Reinstall even if local version is already up to date");
    println!("  --json                Emit structured JSON output");
    println!("  -h, --help            Show help for the update subcommand");
    println!("\nEXAMPLES:");
    println!("  kotonoha update --check");
    println!("  kotonoha update --check --json");
    println!("  kotonoha update");
    println!("  kotonoha update --force");
}

/// Parses a `major.minor.patch` version string (ignoring leading `v` and pre-release/build tags).
pub fn parse_semver(raw: &str) -> Result<SemVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next().unwrap_or("").trim();
    let mut parts = core.split('.');
    let major = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .with_context(|| format!("Invalid major version in '{}'", raw))?;
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .with_context(|| format!("Invalid minor version in '{}'", raw))?;
    let patch = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .with_context(|| format!("Invalid patch version in '{}'", raw))?;

    if parts.next().is_some() {
        bail!("Unexpected extra version components in '{}'", raw);
    }

    Ok(SemVer {
        major,
        minor,
        patch,
    })
}

/// Returns true when `latest` is strictly newer than `current`.
pub fn is_outdated(current: &str, latest: &str) -> Result<bool> {
    let cur = parse_semver(current)?;
    let rem = parse_semver(latest)?;
    Ok(rem > cur)
}

pub fn select_release_asset(release: &GitHubRelease) -> Result<&GitHubAsset> {
    release
        .assets
        .iter()
        .find(|asset| asset.name == TARGET_ASSET_NAME)
        .with_context(|| {
            let names: Vec<&str> = release.assets.iter().map(|a| a.name.as_str()).collect();
            format!(
                "Release {} does not contain expected asset '{}' (found: {})",
                release.tag_name,
                TARGET_ASSET_NAME,
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            )
        })
}

fn ensure_supported_platform() -> Result<()> {
    if std::env::consts::OS != "linux" || std::env::consts::ARCH != "x86_64" {
        bail!(
            "Self-update binary packages are currently published for Linux x86_64 only (detected {}/{}).",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    }
    Ok(())
}

pub(super) fn resolve_target_binary_path() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("Failed to locate current kotonoha executable")?;
    let exe_str = exe.to_string_lossy();
    if exe_str.ends_with(" (deleted)") {
        let stripped = exe_str.trim_end_matches(" (deleted)");
        return Ok(PathBuf::from(stripped));
    }
    Ok(exe)
}

fn user_agent() -> String {
    format!("kotonoha/{}", CURRENT_VERSION)
}

pub(super) async fn fetch_latest_release(
    client: &reqwest::Client,
    api_url: &str,
) -> Result<GitHubRelease> {
    let resp = client
        .get(api_url)
        .header(reqwest::header::USER_AGENT, user_agent())
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .context("Failed to query GitHub Releases API")?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        bail!(
            "GitHub Releases API returned HTTP {}: {}",
            status,
            body.lines().next().unwrap_or("unknown error")
        );
    }

    resp.json::<GitHubRelease>()
        .await
        .context("Failed to parse GitHub Releases API response")
}

fn print_human_status(report: &UpdateReport, release: &GitHubRelease, companions: &[String]) {
    if report.updated {
        let title = release.name.as_deref().unwrap_or(&release.tag_name);
        println!(
            " {} Updated kotonoha {} → {} ({})",
            style("✔").green().bold(),
            style(&report.current_version).dim(),
            style(&report.latest_version).green().bold(),
            title
        );
        println!("   Binary: {}", style(&report.binary_path).cyan());
        for path in companions {
            println!("   Synced: {}", style(path).dim());
        }
        return;
    }

    if report.outdated {
        println!(
            " {} Update available: {} → {}",
            style("⬆").yellow().bold(),
            style(&report.current_version).yellow(),
            style(&report.latest_version).green().bold()
        );
        println!("   Target binary: {}", style(&report.binary_path).cyan());
        if let Some(url) = &report.release_url {
            println!("   Release notes: {}", style(url).dim());
        }
        println!(
            "   Run {} to install.",
            style("kotonoha update").cyan().bold()
        );
        return;
    }

    println!(
        " {} kotonoha {} is already up to date (latest: {}).",
        style("✔").green().bold(),
        style(&report.current_version).cyan().bold(),
        style(&report.latest_version).green()
    );
}

fn emit_report(
    report: &UpdateReport,
    release: &GitHubRelease,
    companions: &[String],
    as_json: bool,
) -> Result<()> {
    if as_json {
        println!("{}", serde_json::to_string_pretty(report)?);
    } else {
        print_human_status(report, release, companions);
    }
    Ok(())
}

fn build_update_report(
    release: &GitHubRelease,
    target_exe: &std::path::Path,
    check_only: bool,
) -> Result<UpdateReport> {
    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let outdated = is_outdated(CURRENT_VERSION, &release.tag_name)?;
    let asset = select_release_asset(release).ok();

    Ok(UpdateReport {
        current_version: CURRENT_VERSION.to_string(),
        latest_version,
        outdated,
        updated: false,
        check_only,
        binary_path: target_exe.display().to_string(),
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        release_url: release.html_url.clone(),
    })
}

pub(super) async fn install_release_into_target(
    client: &reqwest::Client,
    release: &GitHubRelease,
    target_exe: &std::path::Path,
    quiet: bool,
) -> Result<Vec<String>> {
    ensure_supported_platform()?;
    let asset = select_release_asset(release)?;
    if !quiet {
        println!(
            " 📥 Downloading {} ({})...",
            style(&release.tag_name).green().bold(),
            TARGET_ASSET_NAME
        );
    }

    let archive_bytes = download_archive_bytes(
        client,
        &asset.browser_download_url,
        &user_agent(),
        asset.size,
        quiet,
    )
    .await?;
    let extracted = extract_release_archive(&archive_bytes)?;
    install_binary_atomically(target_exe, &extracted.binary)?;
    Ok(install_companion_files(&extracted))
}

async fn run_update_with_api(
    client: &reqwest::Client,
    api_url: &str,
    opts: &UpdateOptions,
) -> Result<()> {
    let target_exe = resolve_target_binary_path()?;
    if !opts.json {
        println!(
            " 🔍 Checking for updates (current: {})...",
            style(CURRENT_VERSION).cyan()
        );
    }

    let release = fetch_latest_release(client, api_url).await?;
    let mut report = build_update_report(&release, &target_exe, opts.check_only)?;
    auto_check::save_check_cache(
        &auto_check::update_check_cache_path(),
        auto_check::current_unix_secs(),
        &report.latest_version,
    );

    if opts.check_only || (!report.outdated && !opts.force) {
        emit_report(&report, &release, &[], opts.json)?;
        return Ok(());
    }

    let companions = install_release_into_target(client, &release, &target_exe, opts.json).await?;
    report.updated = true;

    emit_report(&report, &release, &companions, opts.json)
}

/// Runs `kotonoha update` against GitHub Releases.
pub async fn run_update_command(args: &[String]) -> Result<()> {
    let opts = parse_update_args(args)?;
    if opts.show_help {
        print_update_help();
        return Ok(());
    }

    let client = reqwest::Client::new();
    run_update_with_api(&client, LATEST_RELEASE_API, &opts).await
}
