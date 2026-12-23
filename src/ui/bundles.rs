use anyhow::Result;
use console::style;
use inquire::{Confirm, MultiSelect, Select};
use std::path::{Path, PathBuf};

use super::TerminalUi;
use crate::bundle::{
    delete_bundle_archive, delete_source_media_files, format_size,
    get_bundled_items_with_existing_sources, read_bundle_manifest,
};
use crate::db::Database;

impl TerminalUi {
    pub async fn manage_bundles_interactive(db: &Database) -> Result<()> {
        loop {
            println!("\n{}", style("📦 Kotonoha Bundle Manager").bold().magenta());
            println!("{}", style("═".repeat(50)).dim());

            let options = vec![
                "1. 📋 List All Recorded Bundles",
                "2. 🧹 Clean / Remove Original Source Files (Reclaim Disk Space)",
                "3. 🗑️ Delete .koto Bundles",
                "4. 🔄 Prune Missing Bundles from Database",
                "5. 🔙 Back / Exit",
            ];

            let choice = match Select::new("Choose an action:", options).prompt() {
                Ok(c) => c,
                Err(_) => return Ok(()),
            };

            match choice {
                c if c.starts_with("1.") => {
                    Self::list_bundles_view(db).await?;
                }
                c if c.starts_with("2.") => {
                    Self::clean_bundled_sources_interactive(db).await?;
                }
                c if c.starts_with("3.") => {
                    Self::delete_bundles_interactive(db).await?;
                }
                c if c.starts_with("4.") => {
                    Self::prune_bundles_interactive(db).await?;
                }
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

    fn print_bundle_record(idx: usize, r: &crate::db::entities::bundled_media::Model) {
        let bundle_path = PathBuf::from(&r.bundle_path);
        let exists = bundle_path.exists();
        let size_str = if exists {
            std::fs::metadata(&bundle_path)
                .map(|m| format_size(m.len()))
                .unwrap_or_else(|_| "Unknown size".to_string())
        } else {
            style("MISSING FROM DISK").red().to_string()
        };
        let status_badge = if exists {
            style("✔ OK").green()
        } else {
            style("✖ NOT FOUND").red()
        };
        println!(
            "{}. {} [{}] ({})",
            idx + 1,
            style(&r.bundle_path).bold(),
            status_badge,
            size_str
        );
        let bundle_dir = bundle_path.parent().unwrap_or_else(|| Path::new("."));
        let label = |flag: bool| {
            if flag {
                style("(on disk)").yellow()
            } else {
                style("(cleaned/missing)").dim()
            }
        };
        println!(
            "   📹 Source Video: {} {}",
            style(&r.source_video).dim(),
            label(Self::source_exists(bundle_dir, &r.source_video))
        );
        println!(
            "   📝 Source Sub:   {} {}",
            style(&r.source_subtitle).dim(),
            label(Self::source_exists(bundle_dir, &r.source_subtitle))
        );
        if let Ok(manifest) = read_bundle_manifest(&bundle_path) {
            let shots = if manifest.has_screenshots {
                style("Yes").green()
            } else {
                style("No").dim()
            };
            println!(
                "   📊 Sentences: {} | Screenshots: {}",
                style(manifest.sentence_count).cyan(),
                shots
            );
        }
        println!("   🕒 Created At:   {}", style(&r.created_at).dim());
        println!("{}", style("─".repeat(80)).dim());
    }

    pub async fn list_bundles_view(db: &Database) -> Result<()> {
        let mut records = db.get_all_bundled_media().await?;
        if records.is_empty() {
            println!(
                "\n{}",
                style("ℹ No bundles recorded in the database yet.").yellow()
            );
            return Ok(());
        }
        records.sort_by(|a, b| super::natural_cmp(&a.bundle_path, &b.bundle_path));
        println!(
            "\n{}",
            style(format!("📋 Recorded Bundles ({})", records.len()))
                .bold()
                .cyan()
        );
        println!("{}", style("─".repeat(80)).dim());
        for (idx, r) in records.iter().enumerate() {
            Self::print_bundle_record(idx, r);
        }
        Ok(())
    }

    fn prompt_cleanup_selection(
        cleanup_items: Vec<crate::bundle::BundledSourceCleanupItem>,
    ) -> Vec<crate::bundle::BundledSourceCleanupItem> {
        struct DisplayWrapper(crate::bundle::BundledSourceCleanupItem);
        impl std::fmt::Display for DisplayWrapper {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0.display_name())
            }
        }
        let display_items: Vec<DisplayWrapper> =
            cleanup_items.into_iter().map(DisplayWrapper).collect();
        match MultiSelect::new(
            "Select source files to delete (Space to tick/untick, Enter to proceed):",
            display_items,
        )
        .with_formatter(&|opts| format!("{} item(s) selected", opts.len()))
        .prompt()
        {
            Ok(selected) => selected.into_iter().map(|w| w.0).collect(),
            Err(_) => {
                println!("Deletion cancelled.");
                Vec::new()
            }
        }
    }

    pub async fn clean_bundled_sources_interactive(db: &Database) -> Result<()> {
        let cleanup_items = get_bundled_items_with_existing_sources(db).await?;
        if cleanup_items.is_empty() {
            println!(
                "\n{}",
                style("✔ No original source files to clean (all source files are already removed or missing).")
                    .green()
            );
            return Ok(());
        }
        println!(
            "\n{}\n{}\n{}\n",
            style("🧹 Clean Original Source Files (Reclaim Space)")
                .bold()
                .yellow(),
            style("The following source videos and subtitles are safely bundled into standalone .koto files.").dim(),
            style("You can safely delete the original video/sub files because .koto has all required audio/subs.").dim()
        );
        let chosen_items = Self::prompt_cleanup_selection(cleanup_items);
        if chosen_items.is_empty() {
            println!("No files selected for deletion.");
            return Ok(());
        }
        let total_size: u64 = chosen_items.iter().map(|i| i.total_source_size()).sum();
        println!(
            "\n⚠️  {} items selected. You will free approx {}.",
            style(chosen_items.len()).bold().red(),
            style(format_size(total_size)).bold().green()
        );
        let confirm = Confirm::new(
            "Are you sure you want to move these original source files to the trash bin?",
        )
        .with_default(false)
        .prompt()?;
        if !confirm {
            println!("Operation aborted.");
            return Ok(());
        }
        let freed = delete_source_media_files(&chosen_items)?;
        println!(
            "{}",
            style(format!(
                "✔ Successfully moved source files to trash! Freed {}.",
                format_size(freed)
            ))
            .bold()
            .green()
        );
        Ok(())
    }

    fn prompt_bundle_deletion(
        records: Vec<crate::db::entities::bundled_media::Model>,
    ) -> Vec<PathBuf> {
        struct BundleRecordWrapper(crate::db::entities::bundled_media::Model);
        impl std::fmt::Display for BundleRecordWrapper {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let p = Path::new(&self.0.bundle_path);
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&self.0.bundle_path);
                let size = if p.exists() {
                    std::fs::metadata(p)
                        .map(|m| format!(" [{}]", format_size(m.len())))
                        .unwrap_or_default()
                } else {
                    " [MISSING]".to_string()
                };
                write!(f, "{name}{size}")
            }
        }
        let display_records: Vec<BundleRecordWrapper> =
            records.into_iter().map(BundleRecordWrapper).collect();
        MultiSelect::new(
            "Select .koto bundles to move to trash (Space to tick, Enter to confirm):",
            display_records,
        )
        .with_formatter(&|opts| format!("{} bundle(s) selected", opts.len()))
        .prompt()
        .map(|s| {
            s.into_iter()
                .map(|w| PathBuf::from(w.0.bundle_path))
                .collect()
        })
        .unwrap_or_default()
    }

    pub async fn delete_bundles_interactive(db: &Database) -> Result<()> {
        let mut records = db.get_all_bundled_media().await?;
        if records.is_empty() {
            println!("\n{}", style("ℹ No bundles to delete.").yellow());
            return Ok(());
        }
        records.sort_by(|a, b| super::natural_cmp(&a.bundle_path, &b.bundle_path));
        let selected = Self::prompt_bundle_deletion(records);
        if selected.is_empty() {
            println!("No bundles selected.");
            return Ok(());
        }
        let confirm = Confirm::new(&format!(
            "Are you sure you want to move {} bundle(s) to the trash bin?",
            selected.len()
        ))
        .with_default(false)
        .prompt()?;
        if !confirm {
            return Ok(());
        }
        for path in selected {
            delete_bundle_archive(&path, Some(db)).await?;
            println!(" 🗑️ Moved to trash: {}", path.display());
        }
        println!("{}", style("✔ Selected bundles moved to trash.").green());
        Ok(())
    }

    pub async fn prune_bundles_interactive(db: &Database) -> Result<()> {
        let pruned = db.prune_missing_bundles().await?;
        if pruned > 0 {
            println!(
                "{}",
                style(format!(
                    "✔ Pruned {} missing bundle records from the database.",
                    pruned
                ))
                .bold()
                .green()
            );
        } else {
            println!(
                "{}",
                style("✔ All database bundle records are up to date with disk.").green()
            );
        }
        Ok(())
    }
}
