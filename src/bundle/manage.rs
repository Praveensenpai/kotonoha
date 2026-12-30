use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use crate::db::Database;

#[derive(Debug, Clone)]
pub struct BundledSourceCleanupItem {
    pub bundle_path: PathBuf,
    pub source_video: PathBuf,
    pub source_subtitle: PathBuf,
    pub video_exists: bool,
    pub subtitle_exists: bool,
}

pub fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn resolve_source_path(bundle_dir: &Path, raw: &str) -> PathBuf {
    let raw_path = PathBuf::from(raw);
    if raw_path.is_absolute() && raw_path.exists() {
        return raw_path;
    }
    let joined = bundle_dir.join(&raw_path);
    if joined.exists() {
        return joined;
    }
    if let Some(file_name) = raw_path.file_name() {
        let candidate = bundle_dir.join(file_name);
        if candidate.exists() {
            return candidate;
        }
    }
    raw_path
}

pub async fn get_bundled_items_with_existing_sources(
    db: &Database,
) -> Result<Vec<BundledSourceCleanupItem>> {
    let records = db.get_all_bundled_media().await?;
    let mut items = Vec::new();

    for record in records {
        let bundle_path = PathBuf::from(&record.bundle_path);
        if !bundle_path.exists() {
            continue;
        }
        let bundle_dir = bundle_path.parent().unwrap_or_else(|| Path::new("."));
        let source_video = resolve_source_path(bundle_dir, &record.source_video);
        let source_subtitle = resolve_source_path(bundle_dir, &record.source_subtitle);
        let video_exists = source_video.exists();
        let subtitle_exists = source_subtitle.exists();
        if !video_exists && !subtitle_exists {
            continue;
        }
        items.push(BundledSourceCleanupItem {
            bundle_path,
            source_video,
            source_subtitle,
            video_exists,
            subtitle_exists,
        });
    }

    items.sort_by(|a, b| {
        crate::format::natural_cmp(
            &a.bundle_path.to_string_lossy(),
            &b.bundle_path.to_string_lossy(),
        )
    });
    Ok(items)
}

fn move_to_trash_or_delete(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    if let Err(trash_err) = trash::delete(path) {
        std::fs::remove_file(path).with_context(|| {
            format!(
                "Failed to move {} to trash ({trash_err}), and permanent deletion failed",
                path.display()
            )
        })?;
    }
    Ok(())
}

pub fn delete_source_media_files(items: &[BundledSourceCleanupItem]) -> Result<u64> {
    let mut total_freed: u64 = 0;

    for item in items {
        if item.video_exists && item.source_video.exists() {
            if let Ok(meta) = std::fs::metadata(&item.source_video) {
                total_freed += meta.len();
            }
            let _ = move_to_trash_or_delete(&item.source_video);
        }
        if item.subtitle_exists && item.source_subtitle.exists() {
            if let Ok(meta) = std::fs::metadata(&item.source_subtitle) {
                total_freed += meta.len();
            }
            let _ = move_to_trash_or_delete(&item.source_subtitle);
        }
    }

    Ok(total_freed)
}

pub async fn delete_bundle_archive(bundle_path: &Path, db: Option<&Database>) -> Result<()> {
    if bundle_path.exists() {
        move_to_trash_or_delete(bundle_path)?;
    }

    if let Some(database) = db {
        let _ = database
            .delete_bundled_media_by_path(&bundle_path.to_string_lossy())
            .await;
    }

    Ok(())
}
