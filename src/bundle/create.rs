use anyhow::{Context, Result};
use console::style;
use indicatif::{ProgressBar, ProgressStyle};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::format::format_duration;
use crate::srt::{parse_subtitle, SubtitleSentence};

use super::archive::{
    find_matching_bundle, package_bundle_archive, print_bundle_summary, BundleDurations,
};
use super::destination::resolve_bundle_destination;
use super::fingerprint::{compute_subtitle_fingerprint, compute_video_fingerprint};
use super::{BundleManifest, CreateBundleOptions};

fn compress_bundle_audio(video_path: &Path, audio_dest: &Path) -> Result<Duration> {
    let start = Instant::now();
    let pb = ProgressBar::new_spinner();
    if let Ok(style) = ProgressStyle::default_spinner()
        .template(" {spinner:.green} [1/3] Compressing audio track (.opus @ 64kbps)...")
    {
        pb.set_style(style);
    }
    pb.enable_steady_tick(Duration::from_millis(80));

    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            &video_path.to_string_lossy(),
            "-vn",
            "-c:a",
            "libopus",
            "-b:a",
            "64k",
            "-ar",
            "48000",
            "-ac",
            "2",
            &audio_dest.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("Failed to spawn ffmpeg for full audio extraction")?;

    if !status.success() {
        anyhow::bail!("ffmpeg failed to compress full audio track to Opus 64kbps");
    }
    let dur = start.elapsed();
    pb.finish_and_clear();
    println!(
        " {} [1/3] Audio compressed (.opus @ 64kbps): {}",
        style("✔").green().bold(),
        style(format_duration(dur)).cyan().bold()
    );
    Ok(dur)
}

fn extract_bundle_screenshots_step(
    video_path: &Path,
    sentences: &[SubtitleSentence],
    dest_dir: &Path,
) -> Result<Duration> {
    let start = Instant::now();
    let pb = ProgressBar::new(sentences.len() as u64);
    let bar_style = ProgressStyle::default_bar()
        .template(
            " ℹ [2/3] Extracting 360p screenshots [{bar:35.yellow/blue}] {pos}/{len} ({percent}%)",
        )
        .unwrap_or_else(|_| ProgressStyle::default_bar())
        .progress_chars("█▓▒░");
    pb.set_style(bar_style);

    super::screenshots::extract_bundle_screenshots(video_path, sentences, dest_dir, &pb)?;
    let dur = start.elapsed();
    pb.finish_and_clear();
    println!(
        " {} [2/3] Extracted {} screenshots: {}",
        style("✔").green().bold(),
        sentences.len(),
        style(format_duration(dur)).cyan().bold()
    );
    Ok(dur)
}

fn clean_subtitle_stem(subtitle_path: &Path) -> &str {
    subtitle_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("presaved")
        .trim_end_matches(".ja")
        .trim_end_matches(".jp")
        .trim_end_matches(".ja-JP")
        .trim_end_matches(".japanese")
}

async fn ensure_no_unconfirmed_duplicate(
    video_path: &Path,
    video_fp: &str,
    sub_fp: &str,
    options: &CreateBundleOptions<'_>,
) -> Result<()> {
    let video_name = video_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let mut search_dirs = vec![options.bundles_dir.to_path_buf()];
    if let Some(parent) = video_path.parent() {
        if !search_dirs.contains(&parent.to_path_buf()) {
            search_dirs.push(parent.to_path_buf());
        }
    }
    let Some(dup) = super::duplicate_guard::check_duplicate_subtitle(
        video_name,
        video_fp,
        sub_fp,
        options.db,
        &search_dirs,
    )
    .await
    else {
        return Ok(());
    };
    let proceed = super::duplicate_guard::prompt_duplicate_subtitle_warning(
        &dup,
        video_name,
        sub_fp,
        options.force,
    )?;
    if !proceed {
        anyhow::bail!("Bundle creation canceled due to duplicate subtitle warning.");
    }
    Ok(())
}

fn write_bundle_subtitle_and_manifest(
    temp_dir: &Path,
    video_path: &Path,
    subtitle_path: &Path,
    sentences: &[SubtitleSentence],
    fps: (&str, &str),
) -> Result<()> {
    let raw_ext = subtitle_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("srt");
    let is_sup = raw_ext.eq_ignore_ascii_case("sup");
    let sub_filename = if is_sup {
        "subtitles.srt".to_string()
    } else {
        format!("subtitles.{raw_ext}")
    };
    let sub_dest = temp_dir.join(&sub_filename);
    if is_sup {
        std::fs::write(&sub_dest, crate::srt::format_sentences_as_srt(sentences))
            .with_context(|| "Failed to write OCR subtitle into bundle")?;
    } else {
        std::fs::copy(subtitle_path, &sub_dest)
            .with_context(|| "Failed to copy subtitle into bundle")?;
    }
    let manifest = BundleManifest {
        version: 1,
        source_video: video_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        source_subtitle: subtitle_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
        audio_file: "audio.opus".to_string(),
        subtitle_file: sub_filename,
        sentence_count: sentences.len(),
        has_screenshots: true,
        video_fingerprint: Some(fps.0.to_string()),
        subtitle_fingerprint: Some(fps.1.to_string()),
    };
    std::fs::write(
        temp_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(())
}

fn build_bundle_contents(
    temp_dir: &Path,
    video_path: &Path,
    subtitle_path: &Path,
    sentences: &[SubtitleSentence],
    fps: (&str, &str),
) -> Result<(Duration, Duration)> {
    let audio_dur = compress_bundle_audio(video_path, &temp_dir.join("audio.opus"))?;
    let screenshots_dir = temp_dir.join("screenshots");
    std::fs::create_dir_all(&screenshots_dir)?;
    let shots_dur = extract_bundle_screenshots_step(video_path, sentences, &screenshots_dir)?;
    write_bundle_subtitle_and_manifest(temp_dir, video_path, subtitle_path, sentences, fps)?;
    Ok((audio_dur, shots_dur))
}

async fn record_bundle_in_db(
    db: Option<&crate::db::Database>,
    output: &Path,
    video: &Path,
    subtitle: &Path,
    fps: (&str, &str),
) {
    let Some(database) = db else {
        return;
    };
    let abs_video = video.canonicalize().unwrap_or_else(|_| video.to_path_buf());
    let abs_sub = subtitle
        .canonicalize()
        .unwrap_or_else(|_| subtitle.to_path_buf());
    let abs_out = output
        .canonicalize()
        .unwrap_or_else(|_| output.to_path_buf());
    let _ = database
        .record_bundle(
            &abs_out,
            &abs_video.to_string_lossy(),
            &abs_sub.to_string_lossy(),
            fps.0,
            fps.1,
        )
        .await;
}

fn stage_and_package_bundle(
    clean_stem: &str,
    video_path: &Path,
    subtitle_path: &Path,
    final_output: &Path,
    fps: (&str, &str),
) -> Result<(Duration, Duration, Duration)> {
    let sentences = parse_subtitle(subtitle_path).with_context(|| {
        format!(
            "Failed to parse subtitle for bundling: {}",
            subtitle_path.display()
        )
    })?;
    let temp_dir = std::env::temp_dir().join(format!(
        "kotonoha_bundle_{clean_stem}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir)?;
    let name = final_output
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    println!(
        "\n 📦 {} {}\n ℹ Subtitle Lines: {}",
        style("Pre-saving Kotonoha Bundle:").cyan().bold(),
        style(name).bold(),
        style(sentences.len()).yellow().bold()
    );
    let built = build_bundle_contents(&temp_dir, video_path, subtitle_path, &sentences, fps)
        .and_then(|(a, s)| Ok((a, s, package_bundle_archive(&temp_dir, final_output)?)));
    let _ = std::fs::remove_dir_all(&temp_dir);
    built
}

/// Compress video audio, extract screenshots, and create a standalone .koto archive.
pub async fn create_bundle(
    video_path: &Path,
    subtitle_path: &Path,
    options: CreateBundleOptions<'_>,
) -> Result<PathBuf> {
    let total_start = Instant::now();
    let clean_stem = clean_subtitle_stem(subtitle_path);
    let final_output = match options.output_path {
        Some(p) => p.to_path_buf(),
        None => resolve_bundle_destination(
            subtitle_path,
            clean_stem,
            options.storage_strategy,
            options.bundles_dir,
        )?,
    };
    let video_fp = compute_video_fingerprint(video_path).unwrap_or_default();
    let sub_fp = compute_subtitle_fingerprint(subtitle_path).unwrap_or_default();
    let fps = (video_fp.as_str(), sub_fp.as_str());
    if let Some(existing) = find_matching_bundle(&final_output, fps.0, fps.1, &options).await {
        println!(
            "\n ℹ {} {}\n   {} (Use {} to force rebuild)",
            style("Bundle already exists and is up to date:")
                .green()
                .bold(),
            style(existing.display()).cyan().bold(),
            style("Skipping redundant re-encoding.").dim(),
            style("--force").yellow().bold()
        );
        return Ok(existing);
    }
    ensure_no_unconfirmed_duplicate(video_path, fps.0, fps.1, &options).await?;
    let (audio, screenshots, packaging) =
        stage_and_package_bundle(clean_stem, video_path, subtitle_path, &final_output, fps)?;
    record_bundle_in_db(options.db, &final_output, video_path, subtitle_path, fps).await;
    let total = total_start.elapsed();
    print_bundle_summary(
        &final_output,
        video_path,
        BundleDurations {
            total,
            audio,
            screenshots,
            packaging,
        },
    );
    Ok(final_output)
}
