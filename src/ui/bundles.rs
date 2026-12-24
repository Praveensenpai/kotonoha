use anyhow::Result;
use console::style;
use std::path::{Path, PathBuf};

use super::kit::{
    run_confirm, run_multi_select, run_select, ConfirmSpec, MultiSelectItem, MultiSelectSpec,
    SelectItem, SelectSpec,
};
use super::theme::Theme;
use super::TerminalUi;
use crate::bundle::{
    delete_bundle_archive, delete_source_media_files, format_size,
    get_bundled_items_with_existing_sources, read_bundle_manifest,
};
use crate::db::Database;

impl TerminalUi {
    pub async fn manage_bundles_interactive(db: &Database) -> Result<()> {
        loop {
            let records = db.get_all_bundled_media().await?;
            let missing = records
                .iter()
                .filter(|r| !Path::new(&r.bundle_path).exists())
                .count();
            let subtitle = format!("{} recorded bundle(s) · {missing} missing", records.len());
            let items = vec![
                SelectItem::simple("List All Recorded Bundles")
                    .with_badge(format!("{}", records.len()), Theme::CYAN)
                    .with_detail("Inspect sizes, source status, and screenshots."),
                SelectItem::simple("Clean Original Source Files")
                    .with_badge("reclaim", Theme::YELLOW)
                    .with_detail("Move original video/sub files already saved in .koto to trash."),
                SelectItem::simple("Delete .koto Bundles")
                    .with_badge("trash", Theme::RED)
                    .with_detail("Select one or more .koto archives to move to trash."),
                SelectItem::simple("Prune Missing Bundle Records")
                    .with_badge(
                        format!("{missing}"),
                        if missing > 0 {
                            Theme::YELLOW
                        } else {
                            Theme::MUTED
                        },
                    )
                    .with_detail("Remove stale database rows whose .koto files no longer exist."),
                SelectItem::simple("Back").with_detail("Return to Home Hub or shell."),
            ];
            let spec = SelectSpec {
                title: "Bundle Manager",
                subtitle: &subtitle,
                help: "Esc goes back.",
                items: &items,
                default_idx: 0,
            };
            match run_select(&spec)? {
                Some(0) => Self::list_bundles_view(db).await?,
                Some(1) => Self::clean_bundled_sources_interactive(db).await?,
                Some(2) => Self::delete_bundles_interactive(db).await?,
                Some(3) => Self::prune_bundles_interactive(db).await?,
                _ => return Ok(()),
            }
        }
    }

    fn source_exists(bundle_dir: &Path, raw: &str) -> bool {
        let path = PathBuf::from(raw);
        (path.is_absolute() && path.exists())
            || bundle_dir.join(&path).exists()
            || path
                .file_name()
                .is_some_and(|f| bundle_dir.join(f).exists())
    }

    fn build_bundle_detail(r: &crate::db::entities::bundled_media::Model) -> String {
        let bundle_path = PathBuf::from(&r.bundle_path);
        let bundle_dir = bundle_path.parent().unwrap_or_else(|| Path::new("."));
        let vid = if Self::source_exists(bundle_dir, &r.source_video) {
            "source on disk"
        } else {
            "source cleaned"
        };
        let meta = read_bundle_manifest(&bundle_path)
            .map(|m| {
                format!(
                    "{} lines · screenshots: {}",
                    m.sentence_count,
                    if m.has_screenshots { "yes" } else { "no" }
                )
            })
            .unwrap_or_else(|_| "manifest unreadable".to_string());
        format!("{vid} · {meta} · {}", r.created_at)
    }

    pub async fn list_bundles_view(db: &Database) -> Result<()> {
        let mut records = db.get_all_bundled_media().await?;
        if records.is_empty() {
            println!(" No bundles recorded in the database yet.");
            return Ok(());
        }
        records.sort_by(|a, b| super::natural_cmp(&a.bundle_path, &b.bundle_path));
        let items: Vec<SelectItem> = records
            .iter()
            .map(|r| {
                let p = Path::new(&r.bundle_path);
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&r.bundle_path);
                let (badge, color) = if p.exists() {
                    let size = std::fs::metadata(p)
                        .map(|m| format_size(m.len()))
                        .unwrap_or_else(|_| "?".to_string());
                    (size, Theme::GREEN)
                } else {
                    ("MISSING".to_string(), Theme::RED)
                };
                SelectItem::simple(name)
                    .with_badge(badge, color)
                    .with_detail(Self::build_bundle_detail(r))
            })
            .collect();
        let subtitle = format!(
            "{} recorded archive(s) — Enter or Esc to go back",
            records.len()
        );
        let spec = SelectSpec {
            title: "Recorded Bundles",
            subtitle: &subtitle,
            help: "Arrow keys inspect bundle details.",
            items: &items,
            default_idx: 0,
        };
        let _ = run_select(&spec)?;
        Ok(())
    }

    pub async fn clean_bundled_sources_interactive(db: &Database) -> Result<()> {
        let cleanup_items = get_bundled_items_with_existing_sources(db).await?;
        if cleanup_items.is_empty() {
            let _ = run_confirm(&ConfirmSpec {
                title: "Clean Source Files",
                message: "No original source files remain on disk to clean.",
                default_yes: true,
            })?;
            return Ok(());
        }
        let mut items: Vec<MultiSelectItem> = cleanup_items
            .iter()
            .map(|it| {
                MultiSelectItem::new(
                    it.display_name(),
                    format_size(it.total_source_size()),
                    Theme::YELLOW,
                )
            })
            .collect();
        let mut spec = MultiSelectSpec {
            title: "Clean Original Source Files",
            subtitle: "Check bundled episodes whose original video/sub should move to trash",
            items: &mut items,
        };
        let Some(indices) = run_multi_select(&mut spec)? else {
            return Ok(());
        };
        let chosen: Vec<_> = indices
            .into_iter()
            .filter_map(|i| cleanup_items.get(i).cloned())
            .collect();
        if chosen.is_empty() {
            return Ok(());
        }
        let total_size: u64 = chosen.iter().map(|i| i.total_source_size()).sum();
        let msg = format!(
            "Move original source files for {} item(s) to trash (frees ~{})?",
            chosen.len(),
            format_size(total_size)
        );
        if !run_confirm(&ConfirmSpec {
            title: "Confirm Source Cleanup",
            message: &msg,
            default_yes: false,
        })? {
            return Ok(());
        }
        let freed = delete_source_media_files(&chosen)?;
        println!(
            " {}",
            style(format!(
                "Moved source files to trash (freed {}).",
                format_size(freed)
            ))
            .green()
        );
        Ok(())
    }

    pub async fn delete_bundles_interactive(db: &Database) -> Result<()> {
        let mut records = db.get_all_bundled_media().await?;
        if records.is_empty() {
            return Ok(());
        }
        records.sort_by(|a, b| super::natural_cmp(&a.bundle_path, &b.bundle_path));
        let mut items: Vec<MultiSelectItem> = records
            .iter()
            .map(|r| {
                let p = Path::new(&r.bundle_path);
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&r.bundle_path);
                let (meta, color) = if p.exists() {
                    let s = std::fs::metadata(p)
                        .map(|m| format_size(m.len()))
                        .unwrap_or_default();
                    (s, Theme::CYAN)
                } else {
                    ("MISSING".to_string(), Theme::RED)
                };
                MultiSelectItem::new(name, meta, color)
            })
            .collect();
        let mut spec = MultiSelectSpec {
            title: "Delete .koto Bundles",
            subtitle: "Check bundles to move to trash",
            items: &mut items,
        };
        let Some(indices) = run_multi_select(&mut spec)? else {
            return Ok(());
        };
        if indices.is_empty() {
            return Ok(());
        }
        let msg = format!("Move {} .koto bundle(s) to trash?", indices.len());
        if !run_confirm(&ConfirmSpec {
            title: "Confirm Bundle Deletion",
            message: &msg,
            default_yes: false,
        })? {
            return Ok(());
        }
        for i in indices {
            if let Some(r) = records.get(i) {
                delete_bundle_archive(Path::new(&r.bundle_path), Some(db)).await?;
            }
        }
        Ok(())
    }

    pub async fn prune_bundles_interactive(db: &Database) -> Result<()> {
        let pruned = db.prune_missing_bundles().await?;
        let msg = if pruned > 0 {
            format!("Pruned {pruned} missing bundle record(s) from the database.")
        } else {
            "All database bundle records are up to date with disk.".to_string()
        };
        let _ = run_confirm(&ConfirmSpec {
            title: "Prune Bundles",
            message: &msg,
            default_yes: true,
        })?;
        Ok(())
    }
}
