use crate::{commands, config};
use regex::Regex;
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
}
