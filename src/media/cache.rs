use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MEDIA_EXTENSIONS: &[&str] = &["opus", "jpg", "jpeg", "png", "mp3", "wav", "webm"];
#[cfg(test)]
const STALE_AUDIO_TOLERANCE_MS: u64 = 350;
const OPUS_SAMPLE_RATE_HZ: u64 = 48_000;

#[cfg(test)]
pub fn expected_preview_duration_ms(start_ms: u64, end_ms: u64) -> u64 {
    let pre_roll_ms = start_ms.min(250);
    (end_ms.saturating_sub(start_ms) + pre_roll_ms + 250).max(500)
}

#[cfg(test)]
pub fn preview_needs_refresh(audio_path: &Path, start_ms: u64, end_ms: u64) -> bool {
    if !audio_path.exists() {
        return true;
    }
    let expected_ms = expected_preview_duration_ms(start_ms, end_ms);
    match ogg_opus_duration_ms(audio_path) {
        Some(actual_ms) => actual_ms.saturating_add(STALE_AUDIO_TOLERANCE_MS) < expected_ms,
        None => false,
    }
}

pub fn ogg_opus_duration_ms(path: &Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    const HEAD_LEN: usize = 512;
    const TAIL_LEN: usize = 65_536;

    let mut file = std::fs::File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    let head_size = (file_len as usize).min(HEAD_LEN);
    let mut head = vec![0u8; head_size];
    file.read_exact(&mut head).ok()?;
    let head_idx = head.windows(8).position(|w| w == b"OpusHead")?;
    let pre_skip_bytes = head.get(head_idx + 10..head_idx + 12)?;
    let pre_skip = u16::from_le_bytes([pre_skip_bytes[0], pre_skip_bytes[1]]);

    let tail_start = file_len.saturating_sub(TAIL_LEN as u64);
    let tail_size = (file_len - tail_start) as usize;
    let mut tail = vec![0u8; tail_size];
    file.seek(SeekFrom::Start(tail_start)).ok()?;
    file.read_exact(&mut tail).ok()?;

    let last_page_idx = tail.windows(4).rposition(|w| w == b"OggS")?;
    let granule_bytes = tail.get(last_page_idx + 6..last_page_idx + 14)?;
    let granule = u64::from_le_bytes(granule_bytes.try_into().ok()?);
    if granule == u64::MAX {
        return None;
    }

    let samples = granule.saturating_sub(u64::from(pre_skip));
    Some((samples.saturating_mul(1000)) / OPUS_SAMPLE_RATE_HZ)
}

pub fn clean_old_media(
    media_dir: &Path,
    max_cards: usize,
    protected_paths: &HashSet<PathBuf>,
) -> Result<usize> {
    if max_cards == 0 || !media_dir.exists() || !media_dir.is_dir() {
        return Ok(0);
    }

    let card_files = group_media_by_stem(media_dir);
    let mut cleanable = filter_cleanable_cards(card_files, protected_paths);
    if cleanable.len() <= max_cards {
        return Ok(0);
    }

    cleanable.sort_by_key(|(_, mtime, _)| *mtime);
    let excess_count = cleanable.len() - max_cards;
    let mut deleted_files = 0;

    for (_, _, files) in cleanable.into_iter().take(excess_count) {
        for file_path in files {
            if std::fs::remove_file(&file_path).is_ok() {
                deleted_files += 1;
            }
        }
    }

    Ok(deleted_files)
}

fn group_media_by_stem(media_dir: &Path) -> HashMap<String, Vec<(PathBuf, SystemTime)>> {
    let mut card_files: HashMap<String, Vec<(PathBuf, SystemTime)>> = HashMap::new();
    let Ok(entries) = std::fs::read_dir(media_dir) else {
        return card_files;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_media_file(&path) {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        card_files.entry(stem).or_default().push((path, mtime));
    }

    card_files
}

fn is_media_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|ext| MEDIA_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn filter_cleanable_cards(
    card_files: HashMap<String, Vec<(PathBuf, SystemTime)>>,
    protected_paths: &HashSet<PathBuf>,
) -> Vec<(String, SystemTime, Vec<PathBuf>)> {
    let protected_names: HashSet<&std::ffi::OsStr> = protected_paths
        .iter()
        .filter_map(|p| p.file_name())
        .collect();
    let mut cleanable = Vec::new();

    for (stem, files) in card_files {
        let is_protected = files.iter().any(|(p, _)| {
            protected_paths.contains(p)
                || p.file_name().is_some_and(|n| protected_names.contains(n))
        });
        if is_protected {
            continue;
        }
        let newest_mtime = files
            .iter()
            .map(|(_, m)| *m)
            .max()
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let paths = files.into_iter().map(|(p, _)| p).collect();
        cleanable.push((stem, newest_mtime, paths));
    }

    cleanable
}
