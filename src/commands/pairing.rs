use anyhow::Result;
use std::path::{Path, PathBuf};

use crate::nlp::JapaneseTokenizer;

/// Extract word-reading pairs for words using the given tokenizer.
pub fn words_with_readings(
    tokenizer: &JapaneseTokenizer,
    words: Vec<String>,
) -> Vec<(String, String)> {
    words
        .into_iter()
        .map(|word| {
            let reading = tokenizer
                .tokenize(&word)
                .ok()
                .and_then(|tokens| {
                    tokens
                        .iter()
                        .find(|token| token.dictionary_form == word)
                        .or_else(|| (tokens.len() == 1).then(|| &tokens[0]))
                        .map(|token| token.reading.clone())
                })
                .unwrap_or_else(|| word.clone());
            (word, reading)
        })
        .collect()
}

pub(crate) fn strip_lang_suffix(stem: &str) -> &str {
    stem.trim_end_matches(".ja")
        .trim_end_matches(".jp")
        .trim_end_matches(".ja-JP")
        .trim_end_matches(".japanese")
}

fn bounded_prefix_match(longer: &str, shorter: &str) -> bool {
    if shorter.is_empty() {
        return false;
    }
    let Some(rest) = longer.strip_prefix(shorter) else {
        return false;
    };
    !rest.chars().next().is_some_and(|c| c.is_ascii_digit())
}

pub(crate) fn stems_match(
    candidate_stem: &str,
    candidate_clean: &str,
    target_stem: &str,
    target_clean: &str,
) -> bool {
    candidate_stem == target_stem
        || candidate_clean == target_stem
        || candidate_clean == target_clean
        || bounded_prefix_match(candidate_stem, target_clean)
        || bounded_prefix_match(target_clean, candidate_clean)
}

/// Find a matching Japanese subtitle file for a given video path, if one exists in the same directory.
pub fn find_paired_subtitle_for_video(vid_path: &Path) -> Option<PathBuf> {
    let parent = containing_folder(vid_path);
    let stem = vid_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let clean_stem = strip_lang_suffix(stem);

    let entries = std::fs::read_dir(parent).ok()?;
    let mut best: Option<(u8, PathBuf)> = None;

    for entry in entries.flatten() {
        let p = entry.path();
        let p_ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !crate::srt::is_subtitle_extension(&p_ext) {
            continue;
        }
        let p_stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if p_stem.ends_with(".en") || p_stem.ends_with(".eng") {
            continue;
        }
        let p_clean = strip_lang_suffix(p_stem);
        if !stems_match(p_stem, p_clean, stem, clean_stem) {
            continue;
        }
        let is_ja_tagged = p_clean != p_stem || p_stem == stem;
        let is_sup = p_ext == "sup";
        let rank = if p_clean == clean_stem {
            u8::from(is_sup)
        } else {
            2 + match (is_ja_tagged, is_sup) {
                (true, false) => 0,
                (false, false) => 1,
                (true, true) => 2,
                (false, true) => 3,
            }
        };
        if best.as_ref().is_none_or(|(best_rank, _)| rank < *best_rank) {
            best = Some((rank, p));
            if rank == 0 {
                break;
            }
        }
    }
    best.map(|(_, path)| path)
}

fn containing_folder(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn is_media_ext(path: &Path, include_audio: bool) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "mkv" | "mp4" | "webm" | "avi") {
        return true;
    }
    include_audio && matches!(ext.as_str(), "opus" | "mp3" | "m4a")
}

fn match_entry_in_dir(
    search_dir: &Path,
    stem: &str,
    clean_stem: &str,
    allow_bundles: bool,
) -> Result<Option<PathBuf>> {
    let Ok(entries) = std::fs::read_dir(search_dir) else {
        return Ok(None);
    };
    let mut best = None;
    for entry in entries.flatten() {
        let p = entry.path();
        if !(is_media_ext(&p, allow_bundles) || allow_bundles && crate::bundle::is_bundle_file(&p))
        {
            continue;
        }
        let p_stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let clean = strip_lang_suffix(p_stem);
        if clean == clean_stem {
            best = Some(p);
            break;
        }
        if best.is_none() && stems_match(p_stem, clean, stem, clean_stem) {
            best = Some(p);
        }
    }
    if let Some(bundle) = best.as_deref().filter(|p| crate::bundle::is_bundle_file(p)) {
        return Ok(Some(crate::bundle::unpack_bundle(bundle)?.audio_path));
    }
    Ok(best)
}

fn find_media_for_subtitle(
    input_path: &Path,
    parent: &Path,
    stem: &str,
    clean_stem: &str,
) -> Result<PathBuf> {
    let mut candidate_dirs = vec![parent.to_path_buf()];
    let subfolder = parent.join(".koto");
    if subfolder.is_dir() {
        candidate_dirs.push(subfolder);
    }
    let cfg = crate::config::AppConfig::load().unwrap_or_default();
    if cfg.bundles_dir.is_dir() && !candidate_dirs.contains(&cfg.bundles_dir) {
        candidate_dirs.push(cfg.bundles_dir);
    }
    for dir in candidate_dirs {
        if let Some(found) = match_entry_in_dir(&dir, stem, clean_stem, true)? {
            return Ok(found);
        }
    }
    anyhow::bail!(
        "No matching video file (.mkv, .mp4, .koto) found for subtitle: {}\n   Place the video file in the same folder to mine cards.",
        input_path.display()
    )
}

/// Find paired subtitle and audio/video file for normal playback/mining.
pub fn find_paired_media(input_path: &Path) -> Result<(PathBuf, PathBuf)> {
    if crate::bundle::is_bundle_file(input_path) {
        let unpacked = crate::bundle::unpack_bundle(input_path)?;
        return Ok((unpacked.subtitle_path, unpacked.audio_path));
    }
    if crate::bundle::is_bundle_dir(input_path) {
        let manifest_data = std::fs::read_to_string(input_path.join("manifest.json"))?;
        let manifest: crate::bundle::BundleManifest = serde_json::from_str(&manifest_data)?;
        return Ok((
            input_path.join(manifest.subtitle_file),
            input_path.join(manifest.audio_file),
        ));
    }
    let parent = containing_folder(input_path);
    let ext = input_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let clean_stem = strip_lang_suffix(stem);

    if crate::srt::is_subtitle_extension(&ext) {
        let media = find_media_for_subtitle(input_path, parent, stem, clean_stem)?;
        return Ok((input_path.to_path_buf(), media));
    }
    if is_media_ext(input_path, true) {
        if let Some(sub_path) = find_paired_subtitle_for_video(input_path) {
            return Ok((sub_path, input_path.to_path_buf()));
        }
        anyhow::bail!(
            "No matching Japanese subtitle file (.srt, .ass, .sup) found for video: {}\n   Place the subtitle file in the same folder to mine cards.\n\n   Need to generate an .srt subtitle? Try SubSink:\n   https://github.com/Praveensenpai/subsink",
            input_path.display()
        );
    }
    anyhow::bail!("Unsupported file format: {}", input_path.display());
}

/// Find paired media specifically for bundle creation (requires full video, not just audio).
pub fn find_paired_media_for_bundling(input_path: &Path) -> Result<(PathBuf, PathBuf)> {
    let parent = containing_folder(input_path);
    let ext = input_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let clean_stem = strip_lang_suffix(stem);

    if crate::srt::is_subtitle_extension(&ext) {
        if let Some(video) = match_entry_in_dir(parent, stem, clean_stem, false)? {
            return Ok((input_path.to_path_buf(), video));
        }
        anyhow::bail!(
            "No matching video file (.mkv, .mp4) found for subtitle: {}\n   A video file is required to pre-save audio and screenshots into a .koto bundle.",
            input_path.display()
        );
    }
    if is_media_ext(input_path, false) {
        if let Some(sub_path) = find_paired_subtitle_for_video(input_path) {
            return Ok((sub_path, input_path.to_path_buf()));
        }
        anyhow::bail!(
            "No matching Japanese subtitle file (.srt, .ass, .sup) found for video: {}\n   A subtitle file is required to pre-save into a .koto bundle.",
            input_path.display()
        );
    }
    anyhow::bail!(
        "Unsupported file format for bundling: {}",
        input_path.display()
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn exact_pairs_win_over_release_prefixes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for name in [
            "Show - 02 - Alternate.mkv",
            "Show - 02 - Alternate.ja.srt",
            "Show - 02.mkv",
            "Show - 02.ja.srt",
        ] {
            std::fs::write(dir.path().join(name), "")?;
        }
        let video = dir.path().join("Show - 02.mkv");
        let sub = dir.path().join("Show - 02.ja.srt");
        assert_eq!(find_paired_subtitle_for_video(&video).as_ref(), Some(&sub));
        assert_eq!(
            match_entry_in_dir(dir.path(), "Show - 02.ja", "Show - 02", true)?,
            Some(video)
        );
        Ok(())
    }

    #[test]
    fn bare_file_names_search_the_working_directory() {
        assert_eq!(
            containing_folder(Path::new("Show - 01.mkv")),
            Path::new(".")
        );
    }

    use super::*;

    #[test]
    fn test_stems_match_avoids_episode_number_prefix_collision() {
        assert!(!stems_match(
            "Anime - 10",
            "Anime - 10",
            "Anime - 1",
            "Anime - 1"
        ));
        assert!(stems_match(
            "Anime - 01.ja",
            "Anime - 01",
            "Anime - 01",
            "Anime - 01"
        ));
        assert!(stems_match(
            "Anime - 01 (1080p)",
            "Anime - 01 (1080p)",
            "Anime - 01",
            "Anime - 01"
        ));
    }

    #[test]
    fn test_find_paired_subtitle_supports_sup_and_prefers_text_sub() {
        let tmp = std::env::temp_dir().join(format!("koto_sup_pair_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create temp dir");

        let video = tmp.join("Episode 01.mkv");
        let sup = tmp.join("Episode 01.ja.sup");
        std::fs::write(&video, "").expect("write mkv");
        std::fs::write(&sup, "").expect("write sup");

        assert_eq!(find_paired_subtitle_for_video(&video), Some(sup));

        let srt = tmp.join("Episode 01.ja.srt");
        std::fs::write(&srt, "").expect("write srt");
        assert_eq!(find_paired_subtitle_for_video(&video), Some(srt));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
