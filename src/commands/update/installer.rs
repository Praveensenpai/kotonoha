use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;
use indicatif::{ProgressBar, ProgressStyle};
use std::io::{Cursor, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tar::Archive;

pub struct ExtractedArchive {
    pub binary: Vec<u8>,
    pub bash_completion: Option<Vec<u8>>,
    pub mpv_script: Option<Vec<u8>>,
    pub desktop_entry: Option<Vec<u8>>,
    pub icon_svg: Option<Vec<u8>>,
}

pub async fn download_archive_bytes(
    client: &reqwest::Client,
    url: &str,
    user_agent: &str,
    expected_size: u64,
    quiet: bool,
) -> Result<Vec<u8>> {
    let mut resp = client
        .get(url)
        .header(reqwest::header::USER_AGENT, user_agent)
        .send()
        .await
        .with_context(|| format!("Failed to download release archive from {}", url))?;

    if !resp.status().is_success() {
        bail!(
            "Failed to download release archive ({}): HTTP {}",
            url,
            resp.status()
        );
    }

    let total_size = resp.content_length().unwrap_or(expected_size);
    let pb = if quiet {
        ProgressBar::hidden()
    } else {
        let bar = ProgressBar::new(total_size);
        let tpl = ProgressStyle::default_bar()
            .template(" {spinner:.green} [{bar:36.cyan/blue}] {bytes}/{total_bytes} ({eta})")?;
        bar.set_style(tpl.progress_chars("#>-"));
        bar
    };

    let mut buffer = Vec::with_capacity(usize::try_from(total_size).unwrap_or(0));
    while let Some(chunk) = resp.chunk().await? {
        buffer.extend_from_slice(&chunk);
        pb.set_position(buffer.len() as u64);
    }
    pb.finish_and_clear();
    Ok(buffer)
}

fn normalize_archive_path(raw: &Path) -> String {
    raw.to_string_lossy().trim_start_matches("./").to_string()
}

pub fn extract_release_archive(archive_bytes: &[u8]) -> Result<ExtractedArchive> {
    let decoder = GzDecoder::new(Cursor::new(archive_bytes));
    let mut archive = Archive::new(decoder);

    let mut binary: Option<Vec<u8>> = None;
    let mut bash_completion: Option<Vec<u8>> = None;
    let mut mpv_script: Option<Vec<u8>> = None;
    let mut desktop_entry: Option<Vec<u8>> = None;
    let mut icon_svg: Option<Vec<u8>> = None;

    for entry_res in archive
        .entries()
        .context("Failed to read release tarball")?
    {
        let mut entry = entry_res.context("Failed to read tarball entry")?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let rel = normalize_archive_path(&entry.path()?);
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;

        match rel.as_str() {
            "kotonoha" => binary = Some(content),
            "completions/kotonoha.bash" => bash_completion = Some(content),
            "scripts/kotonoha-queue.lua" => mpv_script = Some(content),
            "assets/kotonoha.desktop" => desktop_entry = Some(content),
            "assets/logo.svg" => icon_svg = Some(content),
            _ => {}
        }
    }

    let binary = binary.context("Release archive did not contain a 'kotonoha' binary")?;
    Ok(ExtractedArchive {
        binary,
        bash_completion,
        mpv_script,
        desktop_entry,
        icon_svg,
    })
}

/// Stages the new binary alongside `target_exe` and swaps it via atomic `rename`.
pub fn install_binary_atomically(target_exe: &Path, binary_bytes: &[u8]) -> Result<()> {
    let parent = target_exe
        .parent()
        .context("Target executable path has no parent directory")?;
    std::fs::create_dir_all(parent)?;

    let tmp_name = format!(".kotonoha.update.{}.tmp", std::process::id());
    let tmp_path = parent.join(tmp_name);

    let write_res = (|| -> Result<()> {
        let mut file = std::fs::File::create(&tmp_path)
            .with_context(|| format!("Failed to stage update at {}", tmp_path.display()))?;
        file.write_all(binary_bytes)?;
        file.sync_all()?;
        std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp_path, target_exe).with_context(|| {
            format!(
                "Failed to replace binary at {} (check write permissions)",
                target_exe.display()
            )
        })?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    write_res
}

fn write_companion_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))?;
    Ok(())
}

pub fn install_companion_files(extracted: &ExtractedArchive, target_exe: &Path) -> Vec<String> {
    let mut installed = Vec::new();
    if let Some(bytes) = &extracted.bash_completion {
        if let Some(data_dir) = dirs::data_dir() {
            let dest = data_dir.join("bash-completion/completions/kotonoha");
            if write_companion_file(&dest, bytes).is_ok() {
                installed.push(dest.display().to_string());
            }
        }
    }
    if let Some(bytes) = &extracted.mpv_script {
        if let Some(config_dir) = dirs::config_dir() {
            let dest = config_dir.join("mpv/scripts/kotonoha-queue.lua");
            if write_companion_file(&dest, bytes).is_ok() {
                installed.push(dest.display().to_string());
            }
        }
    }
    install_desktop_assets(extracted, target_exe, &mut installed);
    installed
}

pub(super) fn patch_desktop_exec(bytes: &[u8], target_exe: &Path) -> String {
    let cleaned = target_exe.display().to_string();
    let cleaned = cleaned.strip_suffix(" (deleted)").unwrap_or(&cleaned);
    let exec_line = format!("Exec=\"{}\" %F", cleaned);
    String::from_utf8_lossy(bytes).replace("Exec=kotonoha %F", &exec_line)
}

fn install_desktop_assets(
    extracted: &ExtractedArchive,
    target_exe: &Path,
    installed: &mut Vec<String>,
) {
    let Some(data_dir) = dirs::data_dir() else {
        return;
    };
    if let Some(bytes) = &extracted.icon_svg {
        let icon_dest = data_dir.join("icons/hicolor/scalable/apps/kotonoha.svg");
        if write_companion_file(&icon_dest, bytes).is_ok() {
            installed.push(icon_dest.display().to_string());
        }
    }
    let Some(bytes) = &extracted.desktop_entry else {
        return;
    };
    let apps_dir = data_dir.join("applications");
    let desktop_dest = apps_dir.join("kotonoha.desktop");
    let patched = patch_desktop_exec(bytes, target_exe);
    if write_companion_file(&desktop_dest, patched.as_bytes()).is_ok() {
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps_dir)
            .output();
        installed.push(desktop_dest.display().to_string());
    }
}
