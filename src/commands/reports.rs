use anyhow::Result;
use console::style;
use std::path::Path;

use crate::reports::{clear_reports, read_reports, reports_file_path, ReportEntry};
use crate::ui::helpers::format_timestamp;

enum ReportsMode {
    Human,
    Json,
    Clear,
    Help,
}

fn parse_reports_mode(args: &[String]) -> Result<ReportsMode> {
    match args {
        [] => Ok(ReportsMode::Human),
        [flag] if flag == "--json" => Ok(ReportsMode::Json),
        [flag] if flag == "--clear" => Ok(ReportsMode::Clear),
        [flag] if flag == "--help" || flag == "-h" => Ok(ReportsMode::Help),
        _ => anyhow::bail!("Usage: kotonoha --reports [--json | --clear]"),
    }
}

fn print_reports_help() {
    println!(
        "kotonoha --reports — Inspect or clear reported mining cards\n\n\
        USAGE:\n  \
          kotonoha --reports           Print a readable summary of reported cards\n  \
          kotonoha --reports --json    Print reported cards as a JSON array\n  \
          kotonoha --reports --clear   Remove all saved reports"
    );
}

fn print_single_report(idx: usize, entry: &ReportEntry) {
    let source = entry
        .series_title
        .clone()
        .or_else(|| {
            entry
                .video_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| entry.video_path.display().to_string());
    let review_tag = if entry.review.is_some() {
        "reviewed"
    } else {
        "sudachi-only"
    };
    println!(
        " {}. {} [{}] ({review_tag})",
        style(idx + 1).cyan().bold(),
        style(source).bold(),
        format_timestamp(entry.start_ms)
    );
    println!("    Sentence: {}", entry.sentence);
    println!(
        "    Target:   {} (surface: {}, reading: {})",
        style(&entry.target_word).magenta(),
        entry.target_surface,
        entry.target_reading
    );
    if let Some(warning) = entry.tokenizer_warning.as_deref().filter(|w| !w.is_empty()) {
        println!("    Warning:  {}", style(warning).yellow());
    }
    println!();
}

pub fn run_reports_command(args: &[String]) -> Result<()> {
    let mode = parse_reports_mode(args)?;
    let path = reports_file_path();
    run_reports_with_path(mode, &path)
}

fn run_reports_with_path(mode: ReportsMode, path: &Path) -> Result<()> {
    match mode {
        ReportsMode::Help => print_reports_help(),
        ReportsMode::Clear => {
            let removed = clear_reports(path)?;
            println!(" Cleared {removed} reported card(s).");
        }
        ReportsMode::Json => {
            let entries = read_reports(path)?;
            println!("{}", serde_json::to_string_pretty(&entries)?);
        }
        ReportsMode::Human => {
            let entries = read_reports(path)?;
            if entries.is_empty() {
                println!(" No reported cards saved ({}).", path.display());
                return Ok(());
            }
            println!(
                "\n Reported cards: {} ({})\n",
                style(entries.len()).cyan().bold(),
                path.display()
            );
            for (idx, entry) in entries.iter().enumerate() {
                print_single_report(idx, entry);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reports_mode_validates_flags() {
        assert!(matches!(parse_reports_mode(&[]), Ok(ReportsMode::Human)));
        assert!(matches!(
            parse_reports_mode(&["--json".to_string()]),
            Ok(ReportsMode::Json)
        ));
        assert!(matches!(
            parse_reports_mode(&["--clear".to_string()]),
            Ok(ReportsMode::Clear)
        ));
        assert!(matches!(
            parse_reports_mode(&["-h".to_string()]),
            Ok(ReportsMode::Help)
        ));
        assert!(parse_reports_mode(&["--bad".to_string()]).is_err());
        assert!(parse_reports_mode(&["--json".to_string(), "--clear".to_string()]).is_err());
    }

    #[test]
    fn clear_reports_with_path_handles_missing_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("reports.jsonl");
        run_reports_with_path(ReportsMode::Clear, &path)?;
        run_reports_with_path(ReportsMode::Json, &path)?;
        run_reports_with_path(ReportsMode::Human, &path)?;
        Ok(())
    }
}
