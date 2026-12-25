use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::{Command, Stdio};

use super::cache;

/// Inspect the total duration of a media file in milliseconds.
/// Uses `ffprobe` first, falling back to Ogg Opus header parsing for `.opus` files.
pub fn inspect_media_duration_ms(path: &Path) -> Option<u64> {
    if !path.is_file() {
        return None;
    }
    if let Some(ms) = probe_duration_with_ffprobe(path) {
        return Some(ms);
    }
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("opus"))
    {
        return cache::ogg_opus_duration_ms(path);
    }
    None
}

fn probe_duration_with_ffprobe(path: &Path) -> Option<u64> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let secs: f64 = text.trim().parse().ok()?;
    if !secs.is_finite() || secs <= 0.0 {
        return None;
    }
    Some((secs * 1000.0).round() as u64)
}

/// Extract an exact `[start_ms, end_ms]` audio window without adding extra padding.
/// Writes to a temporary file in the destination directory and atomically replaces `output_path`.
pub fn extract_audio_exact(
    source_path: &Path,
    start_ms: u64,
    end_ms: u64,
    output_path: &Path,
) -> Result<()> {
    if !source_path.is_file() {
        bail!("Source media not found: {}", source_path.display());
    }
    if end_ms <= start_ms {
        bail!("Invalid audio trim range: end ({end_ms}ms) must be after start ({start_ms}ms)");
    }
    let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    let start_sec = start_ms as f64 / 1000.0;
    let duration_sec = (end_ms - start_ms) as f64 / 1000.0;

    let tmp = tempfile::Builder::new()
        .prefix(".koto_trim_")
        .suffix(".opus")
        .tempfile_in(parent)
        .context("Failed to create temporary file for audio trim")?;

    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-nostdin",
            "-ss",
            &format!("{start_sec:.3}"),
            "-i",
            &source_path.to_string_lossy(),
            "-t",
            &format!("{duration_sec:.3}"),
            "-vn",
            "-c:a",
            "libopus",
            "-b:a",
            "64k",
            "-ar",
            "48000",
        ])
        .arg(tmp.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("Failed to spawn ffmpeg for audio trimming")?;

    if !status.success() {
        bail!("ffmpeg failed to trim audio ({start_ms}ms..{end_ms}ms)");
    }
    let meta = std::fs::metadata(tmp.path())?;
    if meta.len() == 0 {
        bail!("Trimmed audio output is empty");
    }
    tmp.persist(output_path)
        .map_err(|e| anyhow::anyhow!("Failed to finalize trimmed audio: {}", e.error))?;
    Ok(())
}

/// Convert arbitrary audio bytes/file into a valid Opus clip at `output_path` without
/// re-encoding if it is already valid Ogg Opus.
pub fn normalize_audio_to_opus(input_path: &Path, output_path: &Path) -> Result<()> {
    let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    if cache::ogg_opus_duration_ms(input_path).is_some() {
        let tmp = tempfile::Builder::new()
            .prefix(".koto_aud_")
            .suffix(".opus")
            .tempfile_in(parent)?;
        std::fs::copy(input_path, tmp.path())?;
        tmp.persist(output_path)
            .map_err(|e| anyhow::anyhow!("Failed to persist opus audio: {}", e.error))?;
        return Ok(());
    }

    let tmp = tempfile::Builder::new()
        .prefix(".koto_aud_")
        .suffix(".opus")
        .tempfile_in(parent)?;
    let status = Command::new("ffmpeg")
        .args(["-y", "-nostdin", "-i"])
        .arg(input_path)
        .args(["-vn", "-c:a", "libopus", "-b:a", "64k", "-ar", "48000"])
        .arg(tmp.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("Failed to spawn ffmpeg to normalize audio to opus")?;
    if !status.success() {
        bail!("ffmpeg failed to convert downloaded audio to opus");
    }
    if cache::ogg_opus_duration_ms(tmp.path()).is_none() {
        bail!("Converted audio is not a valid Ogg Opus stream");
    }
    tmp.persist(output_path)
        .map_err(|e| anyhow::anyhow!("Failed to persist normalized opus audio: {}", e.error))?;
    Ok(())
}

/// Check if bytes start with JPEG magic bytes.
pub fn is_jpeg_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF
}

/// Convert arbitrary image file into a valid JPEG at `output_path` without re-encoding
/// if it is already valid JPEG.
pub fn normalize_image_to_jpeg(input_path: &Path, output_path: &Path) -> Result<()> {
    let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    let bytes = std::fs::read(input_path)?;
    if is_jpeg_bytes(&bytes) {
        let tmp = tempfile::Builder::new()
            .prefix(".koto_img_")
            .suffix(".jpg")
            .tempfile_in(parent)?;
        std::fs::write(tmp.path(), &bytes)?;
        tmp.persist(output_path)
            .map_err(|e| anyhow::anyhow!("Failed to persist jpeg image: {}", e.error))?;
        return Ok(());
    }

    let tmp = tempfile::Builder::new()
        .prefix(".koto_img_")
        .suffix(".jpg")
        .tempfile_in(parent)?;
    let status = Command::new("ffmpeg")
        .args(["-y", "-nostdin", "-i"])
        .arg(input_path)
        .args(["-vframes", "1", "-q:v", "4"])
        .arg(tmp.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("Failed to spawn ffmpeg to convert image to JPEG")?;
    if !status.success() {
        bail!("ffmpeg failed to convert downloaded image to JPEG");
    }
    let out_bytes = std::fs::read(tmp.path())?;
    if !is_jpeg_bytes(&out_bytes) {
        bail!("Converted image is not a valid JPEG");
    }
    tmp.persist(output_path)
        .map_err(|e| anyhow::anyhow!("Failed to persist converted JPEG: {}", e.error))?;
    Ok(())
}

/// Remove leftover temporary `.koto_trim_*` preview files older than `max_age_secs`.
pub fn clean_abandoned_temp_media(media_dir: &Path, max_age_secs: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(media_dir) else {
        return 0;
    };
    let now = std::time::SystemTime::now();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(".koto_trim_")
            && !name_str.starts_with(".koto_aud_")
            && !name_str.starts_with(".koto_img_")
        {
            continue;
        }
        let is_old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|mt| now.duration_since(mt).ok())
            .is_some_and(|age| age.as_secs() >= max_age_secs);
        if is_old && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}
