use anyhow::{Context, Result};
use std::path::Path;
use std::process::{Command, Stdio};

pub mod cache;
pub mod title;
pub mod trim;
pub mod waveform;
pub use title::extract_clean_show_context;
pub use trim::{
    clean_abandoned_temp_media, extract_audio_exact, inspect_media_duration_ms,
    normalize_audio_to_opus, normalize_image_to_jpeg,
};
pub use waveform::{compute_waveform_peaks, DEFAULT_WAVEFORM_BUCKETS};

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

    #[cfg(test)]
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

#[cfg(test)]
mod tests;
