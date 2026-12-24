use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub mod render;
pub mod selector;
pub mod state;

pub use selector::run_file_selector;
pub use state::{SelectableFile, SubtitleStatus};

use super::helpers::natural_cmp;

pub fn is_hidden_or_ignored_entry(entry: &walkdir::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    // Skip hidden dot-files and dot-directories except .koto bundle folders
    if entry.depth() > 0 && name.starts_with('.') && name != ".koto" {
        return false;
    }
    // Skip common large non-media build/cache directories
    if matches!(
        name.as_ref(),
        "node_modules"
            | "target"
            | "venv"
            | ".venv"
            | "env"
            | "collection.media"
            | "__pycache__"
            | "vendor"
    ) {
        return false;
    }
    true
}

fn resolve_search_dirs(home: &Path) -> Vec<PathBuf> {
    let mut search_dirs = Vec::new();
    for sub in &["Videos", "Downloads", "Anime"] {
        let dir = home.join(sub);
        if dir.exists() && !search_dirs.contains(&dir) {
            search_dirs.push(dir);
        }
    }
    search_dirs.push(PathBuf::from("."));
    search_dirs
}

fn deduplicate_canonical_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    let mut unique = Vec::with_capacity(paths.len());
    for path in paths {
        let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if seen.insert(canonical) {
            unique.push(path);
        }
    }
    unique
}

pub(crate) fn sort_items_by_sub_priority(items: &mut [SelectableFile]) {
    items.sort_by(|left, right| {
        left.status
            .priority()
            .cmp(&right.status.priority())
            .then_with(|| natural_cmp(&left.path.to_string_lossy(), &right.path.to_string_lossy()))
    });
}

fn discover_central_bundles(allowed_exts: &[&str]) -> Vec<PathBuf> {
    if !allowed_exts.contains(&"koto") {
        return Vec::new();
    }
    let cfg = crate::config::AppConfig::load().unwrap_or_default();
    if !cfg.bundles_dir.exists() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&cfg.bundles_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && crate::bundle::is_bundle_file(p))
        .collect()
}

fn scan_dir_for_media(dir: &Path, max_depth: usize, allowed_exts: &[&str]) -> Vec<PathBuf> {
    if !dir.exists() {
        return Vec::new();
    }
    WalkDir::new(dir)
        .max_depth(max_depth)
        .into_iter()
        .filter_entry(is_hidden_or_ignored_entry)
        .filter_map(|e| e.ok())
        .map(|e| e.into_path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| allowed_exts.contains(&ext.to_lowercase().as_str()))
        })
        .collect()
}

pub fn discover_media_files(allowed_exts: &[&str], spinner_msg: &str) -> Result<Vec<PathBuf>> {
    let pb = ProgressBar::new_spinner();
    if let Ok(style) = ProgressStyle::default_spinner().template(" {spinner:.green} {msg}") {
        pb.set_style(style);
    }
    pb.set_message(spinner_msg.to_string());
    pb.enable_steady_tick(std::time::Duration::from_millis(80));

    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let is_cwd_home = std::env::current_dir()
        .map(|cwd| cwd == home)
        .unwrap_or(false);
    let mut files = Vec::new();
    for dir in resolve_search_dirs(&home) {
        let max_depth = if dir == Path::new(".") && is_cwd_home {
            2
        } else {
            6
        };
        files.extend(scan_dir_for_media(&dir, max_depth, allowed_exts));
    }

    files.extend(discover_central_bundles(allowed_exts));
    pb.finish_and_clear();
    let mut files = deduplicate_canonical_paths(files);
    files.sort_by(|left, right| natural_cmp(&left.to_string_lossy(), &right.to_string_lossy()));
    files.dedup();
    Ok(files)
}

pub fn select_media_file() -> Result<PathBuf> {
    let files = discover_media_files(
        &[
            "srt", "ass", "ssa", "vtt", "sup", "mkv", "mp4", "webm", "koto",
        ],
        "Scanning for media and subtitle files...",
    )?;

    if files.is_empty() {
        let input = super::kit::run_text_input(&super::kit::TextSpec {
            title: "Media Path",
            prompt: "No media files auto-discovered. Enter file path:",
            default_value: "",
            masked: false,
        })?
        .unwrap_or_default();
        if input.trim().is_empty() {
            anyhow::bail!("No file selected.");
        }
        return Ok(PathBuf::from(input.trim()));
    }

    let mut items = classify_media_files(files);
    sort_items_by_sub_priority(&mut items);

    let mut selected = run_file_selector("Select Subtitle or Anime Video File", items, false)?;
    if let Some(path) = selected.pop() {
        Ok(path)
    } else {
        anyhow::bail!("No file selected.");
    }
}

pub fn select_media_files() -> Result<Vec<PathBuf>> {
    let files = discover_media_files(
        &[
            "srt", "ass", "ssa", "vtt", "sup", "mkv", "mp4", "webm", "koto",
        ],
        "Scanning for media and subtitle files...",
    )?;

    if files.is_empty() {
        let input = super::kit::run_text_input(&super::kit::TextSpec {
            title: "Media Path",
            prompt: "No media files auto-discovered. Enter file path:",
            default_value: "",
            masked: false,
        })?
        .unwrap_or_default();
        if input.trim().is_empty() {
            anyhow::bail!("No file selected.");
        }
        return Ok(vec![PathBuf::from(input.trim())]);
    }

    let mut items = classify_media_files(files);
    sort_items_by_sub_priority(&mut items);

    run_file_selector("Select Subtitle, Video, or Bundle File(s)", items, true)
}

pub fn select_bundle_source_files() -> Result<Vec<PathBuf>> {
    let files = discover_media_files(
        &[
            "srt", "ass", "ssa", "vtt", "sup", "mkv", "mp4", "webm", "avi",
        ],
        "Scanning for unbundled video and subtitle files...",
    )?;

    if files.is_empty() {
        let input = super::kit::run_text_input(&super::kit::TextSpec {
            title: "Bundle Source Path",
            prompt: "No unbundled media files discovered. Enter file path:",
            default_value: "",
            masked: false,
        })?
        .unwrap_or_default();
        if input.trim().is_empty() {
            anyhow::bail!("No file selected.");
        }
        return Ok(vec![PathBuf::from(input.trim())]);
    }

    let mut items: Vec<SelectableFile> = files
        .into_iter()
        .filter_map(classify_bundle_source_file)
        .collect();
    sort_items_by_sub_priority(&mut items);

    run_file_selector(
        "Select Video or Subtitle File(s) to Bundle into .koto",
        items,
        true,
    )
}

fn classify_media_files(files: Vec<PathBuf>) -> Vec<SelectableFile> {
    let mut videos_by_dir: std::collections::HashMap<PathBuf, Vec<String>> =
        std::collections::HashMap::new();
    for path in &files {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "mkv" | "mp4" | "webm") {
            let parent = path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf();
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                videos_by_dir
                    .entry(parent)
                    .or_default()
                    .push(stem.to_string());
            }
        }
    }
    files
        .into_iter()
        .filter_map(|path| classify_media_file(path, &videos_by_dir))
        .collect()
}

fn classify_media_file(
    path: PathBuf,
    videos_by_dir: &std::collections::HashMap<PathBuf, Vec<String>>,
) -> Option<SelectableFile> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext == "koto" {
        return Some(SelectableFile {
            path,
            status: SubtitleStatus::Bundle,
        });
    }

    if matches!(ext.as_str(), "mkv" | "mp4" | "webm") {
        let status = if crate::commands::find_paired_subtitle_for_video(&path).is_some() {
            SubtitleStatus::HasSub
        } else {
            SubtitleStatus::NoSub
        };
        return Some(SelectableFile { path, status });
    }

    if crate::srt::is_subtitle_extension(&ext) {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let clean_stem = crate::commands::strip_lang_suffix(stem);

        let has_video = videos_by_dir.get(parent).is_some_and(|stems| {
            stems.iter().any(|p_stem| {
                crate::commands::stems_match(
                    p_stem,
                    crate::commands::strip_lang_suffix(p_stem),
                    stem,
                    clean_stem,
                )
            })
        });

        if !has_video {
            return Some(SelectableFile {
                path,
                status: SubtitleStatus::HasSub,
            });
        }
    }

    None
}

pub(crate) fn classify_bundle_source_file(path: PathBuf) -> Option<SelectableFile> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if matches!(ext.as_str(), "mkv" | "mp4" | "webm" | "avi") {
        // If this video already has a paired subtitle, omit it — the subtitle
        // row represents the pair and will be used to drive bundling.
        if crate::commands::find_paired_subtitle_for_video(&path).is_some() {
            return None;
        }
        return Some(SelectableFile {
            path,
            status: SubtitleStatus::NoSub,
        });
    }

    if crate::srt::is_subtitle_extension(&ext) {
        return Some(SelectableFile {
            path,
            status: SubtitleStatus::HasSub,
        });
    }

    None
}
