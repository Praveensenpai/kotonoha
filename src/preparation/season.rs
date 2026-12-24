use crate::{bundle, commands, config, srt};
use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static TAGS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]|\([^)]*\)").ok());
static EPISODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:(.*?)\s*[-–— ]+)?(?:(s\d{1,3})\s*)?e(?:p(?:isode)?)?[- ]*(\d{1,4})(?:v\d+)?\b",
    )
    .ok()
});
static NUMBER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(.*?)\s*[-–— ]+)?(\d{1,3})(?:v\d+)?(?:\s+(?:480|720|1080|2160)p)?(?:\s*[-–—].*)?$").ok()
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Episode {
    pub title: String,
    pub number: u32,
    pub path: PathBuf,
    pub folder: PathBuf,
}

fn identify(path: &Path) -> Option<(String, u32)> {
    let stem = if path.is_dir() {
        path.file_name()?
    } else {
        path.file_stem()?
    }
    .to_str()?;
    let stripped = commands::strip_lang_suffix(stem);
    let clean = TAGS
        .as_ref()?
        .replace_all(stripped, " ")
        .replace(['.', '_'], " ");
    let clean = clean.trim();
    let (parts, number, season) = if let Some(parts) = EPISODE.as_ref()?.captures(clean) {
        let season = parts.get(2).map(|s| s.as_str()).unwrap_or("");
        let number = parts[3].parse().ok()?;
        (parts, number, season)
    } else {
        let parts = NUMBER.as_ref()?.captures(clean)?;
        let number = parts[2].parse().ok()?;
        (parts, number, "")
    };
    let title = parts
        .get(1)
        .map(|s| s.as_str())
        .unwrap_or("")
        .trim_end_matches([' ', '-', '–', '—']);
    let title = if title.is_empty() {
        path.parent()?.file_name()?.to_str()?
    } else {
        title
    };
    let label = format!("{title} {season}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (number > 0).then_some((label, number))
}

impl Episode {
    pub fn detect(input: &Path) -> Option<Self> {
        let path = std::path::absolute(input).ok()?;
        let (title, number) = identify(&path)?;
        let key = format!(
            "{}\n{}",
            path.parent()?.canonicalize().ok()?.display(),
            title.to_lowercase()
        );
        let folder = config::default_data_dir()
            .join("corrections")
            .join(format!("{:x}", md5::compute(key)));
        Some(Self {
            title,
            number,
            path,
            folder,
        })
    }

    pub fn discover(&self) -> Result<BTreeMap<u32, PathBuf>> {
        let mut episodes = BTreeMap::new();
        for entry in std::fs::read_dir(self.path.parent().context("Missing episode directory")?)? {
            let path = entry?.path();
            let Some((title, n)) = identify(&path) else {
                continue;
            };
            if title.to_lowercase() != self.title.to_lowercase() || !eligible(&path) {
                continue;
            }
            episodes
                .entry(n)
                .and_modify(|old: &mut PathBuf| {
                    if path < *old {
                        *old = path.clone()
                    }
                })
                .or_insert(path);
        }
        episodes.insert(self.number, self.path.clone());
        Ok(episodes)
    }
}

fn eligible(path: &Path) -> bool {
    if path.is_symlink()
        || path
            .file_name()
            .is_none_or(|s| s.as_encoded_bytes().starts_with(b"."))
    {
        return false;
    }
    if bundle::is_bundle_dir(path) {
        return true;
    }
    if !path.is_file() {
        return false;
    }
    if bundle::is_bundle_file(path) {
        return true;
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_lowercase();
    matches!(
        ext.as_str(),
        "mkv" | "mp4" | "webm" | "avi" | "m4a" | "mp3" | "opus"
    ) && commands::find_paired_subtitle_for_video(path).is_some()
}

#[derive(Serialize, Deserialize, Debug, Default)]
pub(super) struct Plan {
    pub approved: BTreeMap<u32, PathBuf>,
    pub pending: Vec<u32>,
    pub provider: Option<super::provider::Provider>,
}

impl Plan {
    pub fn selected_paths(selected: &[&Episode]) -> Result<BTreeMap<u32, PathBuf>> {
        let mut paths = BTreeMap::new();
        for ep in selected {
            if let Some(previous) = paths.insert(ep.number, ep.path.clone()) {
                anyhow::ensure!(
                    previous == ep.path,
                    "Select one version of episode {} at a time",
                    ep.number
                );
            }
        }
        Ok(paths)
    }

    pub fn choose(inputs: &[&Episode]) -> Result<Self> {
        let ep = inputs.first().context("Missing episode metadata")?;
        let selected = Self::selected_paths(inputs)?;
        let mut episodes = ep.discover()?;
        episodes.extend(selected.clone());
        let choice =
            crate::ui::prompts::choose_preparation(&ep.title, episodes.len(), selected.len())?;
        match choice {
            crate::ui::prompts::Preparation::Season => {}
            crate::ui::prompts::Preparation::Selected => {
                episodes = selected;
            }
            crate::ui::prompts::Preparation::Skip => episodes.clear(),
        }
        let pending = episodes.keys().copied().collect();
        let provider = if episodes.is_empty() {
            None
        } else {
            Some(crate::ui::prompts::choose_provider()?)
        };
        Ok(Self {
            approved: episodes,
            pending,
            provider,
        })
    }

    pub fn includes(&self, ep: &Episode) -> bool {
        self.approved.get(&ep.number).is_some_and(|path| {
            path == &ep.path
                || paired_video(path).is_some_and(|video| Some(video) == paired_video(&ep.path))
        })
    }
}

fn paired_video(path: &Path) -> Option<PathBuf> {
    let ext = path.extension()?.to_str()?;
    if srt::is_subtitle_extension(ext) {
        commands::find_paired_media(path)
            .ok()?
            .1
            .canonicalize()
            .ok()
    } else {
        path.canonicalize().ok()
    }
}
