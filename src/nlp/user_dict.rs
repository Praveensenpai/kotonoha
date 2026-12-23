pub mod anilist;
pub mod builder;
pub mod romaji;

#[cfg(test)]
mod tests;

use anyhow::Result;
use std::path::{Path, PathBuf};

use crate::media::title::extract_clean_show_context;

pub struct ShowUserDict {
    pub path: PathBuf,
    pub show_title: String,
    pub entry_count: usize,
    pub from_cache: bool,
}

/// Extracts the anime series title from a video path without episode numbering.
pub fn extract_show_query(video_path: &Path) -> Option<String> {
    let context = extract_clean_show_context(video_path);
    if context == "Unknown Show" {
        return None;
    }
    let title = context
        .split(" - Episode ")
        .next()
        .unwrap_or(&context)
        .trim()
        .trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '–' || c == '—')
        .trim();
    if title.is_empty() {
        None
    } else {
        Some(title.to_string())
    }
}

pub fn show_dict_cache_path(sudachi_dir: &Path, show_query: &str) -> PathBuf {
    let slug: String = show_query
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = slug.trim_matches('-');
    let hash = format!("{:x}", md5::compute(show_query.to_ascii_lowercase()));
    let prefix = if trimmed.is_empty() { "show" } else { trimmed };
    sudachi_dir
        .join("shows")
        .join(format!("{prefix}-{}.dic", &hash[..8]))
}

fn sudachi_data_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    dirs::data_dir()
        .map(|p| p.join("kotonoha"))
        .unwrap_or_else(|| home.join(".local/share/kotonoha"))
        .join("sudachi")
}

/// Ensures a per-anime Sudachi user dictionary exists for `show_query`, fetching character names
/// from AniList once and caching the compiled `.dic` locally.
pub async fn ensure_show_user_dict(
    client: &reqwest::Client,
    show_query: &str,
) -> Result<Option<ShowUserDict>> {
    let sudachi_dir = sudachi_data_dir();
    let dict_path = show_dict_cache_path(&sudachi_dir, show_query);
    if dict_path.exists() {
        return Ok(Some(ShowUserDict {
            path: dict_path,
            show_title: show_query.to_string(),
            entry_count: 0,
            from_cache: true,
        }));
    }

    let Some(media) = anilist::fetch_anime_characters(client, show_query).await? else {
        return Ok(None);
    };
    let entries = anilist::extract_name_entries(&media);
    if entries.is_empty() {
        return Ok(None);
    }

    let show_title = media
        .title
        .romaji
        .clone()
        .or_else(|| media.title.native.clone())
        .unwrap_or_else(|| show_query.to_string());
    let entry_count = entries.len();
    let out_path = dict_path.clone();

    tokio::task::spawn_blocking(move || -> Result<()> {
        let sys_dict = super::JapaneseTokenizer::load_system_dictionary(None)?;
        builder::compile_user_dict(sys_dict, &entries, &out_path)
    })
    .await??;

    Ok(Some(ShowUserDict {
        path: dict_path,
        show_title,
        entry_count,
        from_cache: false,
    }))
}
