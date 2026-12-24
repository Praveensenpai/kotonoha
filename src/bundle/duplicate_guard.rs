use anyhow::{Context, Result};
use console::style;
use std::path::PathBuf;

use super::unpack::read_bundle_manifest;
use crate::db::Database;

#[derive(Debug, Clone)]
pub struct DuplicateSubtitleMatch {
    pub existing_bundle: String,
    pub existing_video: String,
    pub existing_sub: String,
}

fn is_different_video(
    video_name: &str,
    video_fp: &str,
    other_name: &str,
    other_fp: Option<&str>,
) -> bool {
    let fp_diff = !video_fp.is_empty() && other_fp != Some(video_fp);
    let name_diff = !video_name.is_empty() && other_name != video_name;
    fp_diff || name_diff
}

fn match_bundle_file(
    path: &std::path::Path,
    video_name: &str,
    video_fp: &str,
    sub_fp: &str,
) -> Option<DuplicateSubtitleMatch> {
    if !crate::bundle::is_bundle_file(path) {
        return None;
    }
    let manifest = read_bundle_manifest(path).ok()?;
    if manifest.subtitle_fingerprint.as_deref() != Some(sub_fp) {
        return None;
    }
    if !is_different_video(
        video_name,
        video_fp,
        &manifest.source_video,
        manifest.video_fingerprint.as_deref(),
    ) {
        return None;
    }
    Some(DuplicateSubtitleMatch {
        existing_bundle: path.to_string_lossy().to_string(),
        existing_video: manifest.source_video,
        existing_sub: manifest.source_subtitle,
    })
}

async fn find_duplicate_in_db(
    db: Option<&Database>,
    video_name: &str,
    video_fp: &str,
    sub_fp: &str,
) -> Option<DuplicateSubtitleMatch> {
    let record = db?
        .find_bundle_by_subtitle_fingerprint(sub_fp)
        .await
        .ok()??;
    if !is_different_video(
        video_name,
        video_fp,
        &record.source_video,
        Some(record.video_fingerprint.as_str()),
    ) {
        return None;
    }
    Some(DuplicateSubtitleMatch {
        existing_bundle: record.bundle_path,
        existing_video: record.source_video,
        existing_sub: record.source_subtitle,
    })
}

/// Checks if a subtitle fingerprint was already bundled for a different video/episode.
pub async fn check_duplicate_subtitle(
    video_name: &str,
    video_fp: &str,
    sub_fp: &str,
    db: Option<&Database>,
    search_dirs: &[PathBuf],
) -> Option<DuplicateSubtitleMatch> {
    if sub_fp.is_empty() {
        return None;
    }
    if let Some(hit) = find_duplicate_in_db(db, video_name, video_fp, sub_fp).await {
        return Some(hit);
    }
    for dir in search_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        if let Some(hit) = entries
            .flatten()
            .find_map(|entry| match_bundle_file(&entry.path(), video_name, video_fp, sub_fp))
        {
            return Some(hit);
        }
    }
    None
}

/// Warn the user about a duplicate subtitle and prompt for confirmation unless forced.
pub fn prompt_duplicate_subtitle_warning(
    dup: &DuplicateSubtitleMatch,
    current_video_name: &str,
    sub_fp: &str,
    force: bool,
) -> Result<bool> {
    let hash_short = if sub_fp.len() >= 8 {
        &sub_fp[..8]
    } else {
        sub_fp
    };

    println!(
        "\n {} {}",
        style("⚠ Warning: Duplicate Subtitle Detected!")
            .yellow()
            .bold(),
        style(format!("(Hash: {})", hash_short)).dim()
    );
    println!(
        "   This subtitle file has identical content to one previously bundled for a different episode:"
    );
    println!(
        "     • Previously Used In: {}",
        style(&dup.existing_bundle).cyan().bold()
    );
    println!(
        "     • Previous Video:     {}",
        style(&dup.existing_video).dim()
    );
    if !dup.existing_sub.is_empty() {
        println!(
            "     • Previous Subtitle:  {}",
            style(&dup.existing_sub).dim()
        );
    }
    println!(
        "     • Current Target:     {}",
        style(current_video_name).yellow().bold()
    );
    println!(
        "   {}",
        style("Bundling the same subtitle to a different episode usually causes severe audio/subtitle desync!").red()
    );

    if force {
        println!(
            "   {} Continuing anyway (--force active).\n",
            style("→").yellow()
        );
        return Ok(true);
    }

    let proceed = crate::ui::kit::run_confirm(&crate::ui::kit::ConfirmSpec {
        title: "Duplicate Subtitle",
        message: "Proceed with this duplicate subtitle anyway?",
        default_yes: false,
    })
    .with_context(|| "Failed to read confirmation prompt")?;

    Ok(proceed)
}
