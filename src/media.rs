use anyhow::{Context, Result};
use std::path::Path;
use std::process::{Command, Stdio};

pub mod cache;
pub mod title;
pub mod trim;
pub use title::extract_clean_show_context;
pub use trim::{
    clean_abandoned_temp_media, extract_audio_exact, inspect_media_duration_ms,
    normalize_audio_to_opus, normalize_image_to_jpeg,
};

pub struct MediaExtractor;

fn strip_cache_hash_suffix(name: &str) -> &str {
    if name.len() <= 9 {
        return name;
    }
    let split = name.len() - 9;
    let Some(rest) = name.get(split..) else {
        return name;
    };
    if rest.starts_with('_') && rest[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        &name[..split]
    } else {
        name
    }
}

fn run_ffmpeg_audio_extract(
    video_path: &Path,
    start_sec: f64,
    duration_sec: f64,
    output_path: &Path,
    copy_codec: bool,
) -> Result<std::process::ExitStatus> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-y",
        "-ss",
        &format!("{start_sec:.3}"),
        "-i",
        &video_path.to_string_lossy(),
        "-t",
        &format!("{duration_sec:.3}"),
        "-vn",
    ]);
    if copy_codec {
        cmd.args(["-c:a", "copy"]);
    } else {
        cmd.args(["-c:a", "libopus", "-b:a", "64k", "-ar", "48000"]);
    }
    cmd.arg(output_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("Failed to spawn ffmpeg for audio extraction")
}

impl MediaExtractor {
    pub fn media_source_stem(video_path: &Path) -> String {
        let cache_dir = crate::bundle::get_bundles_cache_dir();
        if video_path.starts_with(&cache_dir) {
            if let Some(parent) = video_path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
            {
                return strip_cache_hash_suffix(parent).to_string();
            }
        }
        video_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("media")
            .to_string()
    }

    pub fn card_media_stem(
        target_word: &str,
        video_path: &Path,
        start_ms: u64,
        index: usize,
    ) -> String {
        let source = Self::media_source_stem(video_path);
        let clean_source: String = source
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let trimmed_source: String = clean_source.chars().take(30).collect();
        format!("{}_{}_{}_{}", target_word, trimmed_source, index, start_ms)
    }

    pub fn ensure_preview_audio(
        video_path: &Path,
        start_ms: u64,
        end_ms: u64,
        output_path: &Path,
    ) -> Result<()> {
        if video_path.as_os_str().is_empty() {
            return Ok(());
        }
        if !cache::preview_needs_refresh(output_path, start_ms, end_ms) {
            return Ok(());
        }
        Self::extract_preview_audio(video_path, start_ms, end_ms, output_path)
    }

    pub fn extract_preview_audio(
        video_path: &Path,
        start_ms: u64,
        end_ms: u64,
        output_path: &Path,
    ) -> Result<()> {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let start_sec = (start_ms as f64 / 1000.0 - 0.25).max(0.0);
        let duration_sec = ((end_ms.saturating_sub(start_ms)) as f64 / 1000.0 + 0.5).max(0.5);
        let is_opus = video_path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("opus"));

        let status =
            run_ffmpeg_audio_extract(video_path, start_sec, duration_sec, output_path, is_opus)?;
        if status.success() {
            return Ok(());
        }
        if !is_opus {
            anyhow::bail!("ffmpeg failed to extract preview audio");
        }
        let retry =
            run_ffmpeg_audio_extract(video_path, start_sec, duration_sec, output_path, false)?;
        if !retry.success() {
            anyhow::bail!("ffmpeg failed to extract preview audio from opus source");
        }
        Ok(())
    }

    pub fn extract_screenshot_with_index(
        video_path: &Path,
        timestamp_ms: u64,
        sentence_index: Option<usize>,
        output_path: &Path,
    ) -> Result<()> {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Check if pre-extracted screenshot exists in bundle
        if let Some(idx) = sentence_index {
            let direct_shot = video_path.join(format!("screenshots/{}.jpg", idx));
            if direct_shot.exists() && std::fs::copy(&direct_shot, output_path).is_ok() {
                return Ok(());
            }
            if let Some(parent) = video_path.parent() {
                let adj_shot = parent.join(format!("screenshots/{}.jpg", idx));
                if adj_shot.exists() && std::fs::copy(&adj_shot, output_path).is_ok() {
                    return Ok(());
                }
            }
        }

        let sec = timestamp_ms as f64 / 1000.0;

        let status = Command::new("ffmpeg")
            .args([
                "-y",
                "-nostdin",
                "-noautorotate",
                "-skip_frame",
                "nokey",
                "-ss",
                &format!("{:.3}", sec),
                "-an",
                "-sn",
                "-i",
                &video_path.to_string_lossy(),
                "-vf",
                "scale=-1:360:flags=fast_bilinear",
                "-vframes",
                "1",
                "-q:v",
                "4",
                "-threads",
                "1",
                &output_path.to_string_lossy(),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .context("Failed to spawn ffmpeg for screenshot extraction")?;

        if !status.success() {
            anyhow::bail!("ffmpeg failed to extract screenshot");
        }

        Ok(())
    }

    pub fn extract_screenshot(
        video_path: &Path,
        timestamp_ms: u64,
        output_path: &Path,
    ) -> Result<()> {
        Self::extract_screenshot_with_index(video_path, timestamp_ms, None, output_path)
    }

    pub fn play_preview_audio(audio_path: &Path) -> Option<std::process::Child> {
        let player = if which_exists("mpv") {
            vec![
                "mpv",
                "--no-config",
                "--no-video",
                "--really-quiet",
                "--no-terminal",
            ]
        } else if which_exists("pw-play") {
            vec!["pw-play"]
        } else if which_exists("paplay") {
            vec!["paplay"]
        } else {
            vec!["ffplay", "-nodisp", "-autoexit", "-loglevel", "quiet"]
        };

        let bin = player[0];
        let mut cmd = Command::new(bin);
        for arg in &player[1..] {
            cmd.arg(arg);
        }
        cmd.arg(audio_path);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::null());

        cmd.spawn().ok()
    }

    /// Play just one subtitle interval directly from the source video.  This avoids
    /// creating a cache file for the lightweight `--inspect` workflow.
    pub fn play_subtitle_segment(
        video_path: &Path,
        start_ms: u64,
        end_ms: u64,
    ) -> Option<std::process::Child> {
        let start_sec = (start_ms as f64 / 1000.0 - 0.25).max(0.0);
        let duration_sec = ((end_ms.saturating_sub(start_ms)) as f64 / 1000.0 + 0.5).max(0.5);

        let mut cmd = if which_exists("mpv") {
            let mut cmd = Command::new("mpv");
            cmd.args([
                "--no-config",
                "--no-video",
                "--really-quiet",
                "--no-terminal",
                &format!("--start={start_sec:.3}"),
                &format!("--length={duration_sec:.3}"),
            ]);
            cmd
        } else {
            let mut cmd = Command::new("ffplay");
            cmd.args([
                "-nodisp",
                "-autoexit",
                "-loglevel",
                "quiet",
                "-ss",
                &format!("{start_sec:.3}"),
                "-t",
                &format!("{duration_sec:.3}"),
            ]);
            cmd
        };

        cmd.arg(video_path);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::null());
        cmd.spawn().ok()
    }

    /// Prune old cached media files from `media_dir` down to `max_cards`.
    /// Preserves any files present in `protected_paths` (e.g. unsynced mined cards).
    /// Returns the number of files successfully deleted.
    pub fn clean_old_media(
        media_dir: &Path,
        max_cards: usize,
        protected_paths: &std::collections::HashSet<std::path::PathBuf>,
    ) -> Result<usize> {
        cache::clean_old_media(media_dir, max_cards, protected_paths)
    }
}

fn which_exists(bin: &'static str) -> bool {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static CACHE: LazyLock<Mutex<HashMap<&'static str, bool>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Ok(cache) = CACHE.lock() {
        if let Some(&found) = cache.get(bin) {
            return found;
        }
    }
    let found = std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|path| path.join(bin).is_file()));
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(bin, found);
    }
    found
}

#[cfg(test)]
mod tests;
