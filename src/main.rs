mod ai;
mod anki;
mod bundle;
mod commands;
mod config;
mod db;
mod dict;
mod doctor;
mod domain;
mod hub;
mod media;
mod miner;
mod nlp;
mod preparation;
mod providers;
mod queue;
mod reports;
mod session;
mod srt;
mod ui;

use anyhow::Result;
use config::AppConfig;
use console::style;
use db::Database;
use dict::DictionaryService;
use srt::parse_subtitle;
use std::path::{Path, PathBuf};
use ui::TerminalUi;

fn print_ai_status(cfg: &AppConfig) {
    if !cfg.ai.enable_ai {
        return;
    }
    let chain = cfg.ai.provider_chain_labels();
    if chain.is_empty() {
        println!(
            " {}  AI API key not set — AI disambiguation & translations disabled.\n    Set {} env var or run {} to configure.",
            style("⚠").yellow().bold(),
            style("GEMINI_API_KEY").yellow().bold(),
            style("kotonoha --config").cyan()
        );
        return;
    }
    let primary = &chain[0];
    let fallback = if chain.len() > 1 {
        format!(" (fallback: {})", chain[1..].join(" → "))
    } else {
        String::new()
    };
    println!(
        " {}  Card analysis AI: {}{}",
        style("✔").green().bold(),
        style(primary).cyan().bold(),
        style(fallback).dim()
    );
}

fn print_service_status(cfg: &AppConfig, anki_connected: bool, unsynced_count: usize) {
    if anki_connected {
        println!(
            " {}  Anki connected (Deck: {})",
            style("✔").green().bold(),
            style(&cfg.anki.deck_name).cyan().bold()
        );
    } else {
        println!(
            " {}  Anki not connected — cards will be saved locally.\n    Use {} to push them to Anki later.",
            style("⚠").yellow().bold(),
            style("kotonoha --sync").cyan()
        );
    }

    print_ai_status(cfg);

    if unsynced_count > 0 {
        let suffix = if unsynced_count == 1 { "" } else { "s" };
        println!(
            " {}  {} unsynced card{} in database. Please run {} so old media can be cleaned up.",
            style("⚠").yellow().bold(),
            style(unsynced_count).yellow().bold(),
            suffix,
            style("kotonoha --sync").cyan()
        );
    }

    let queue_path = crate::queue::queue_file_path();
    if let Ok(entries) = crate::queue::read_queue(&queue_path) {
        if !entries.is_empty() {
            let suffix = if entries.len() == 1 { "" } else { "s" };
            println!(
                " {}  {} queued timestamp{} from mpv. Run {} to mine.",
                style("📥").cyan(),
                style(entries.len()).cyan().bold(),
                suffix,
                style("kotonoha --queue").cyan().bold()
            );
        }
    }
}

async fn clean_cache_if_needed(cfg: &AppConfig, db: &Database) {
    if cfg.max_cached_cards == 0 {
        return;
    }
    let Ok(protected) = db.get_unsynced_media_paths().await else {
        eprintln!("Skipping media cleanup because unsynced files could not be identified.");
        return;
    };
    if let Ok(cleaned) =
        media::MediaExtractor::clean_old_media(&cfg.media_dir, cfg.max_cached_cards, &protected)
    {
        if cleaned > 0 {
            println!(" 🧹 Auto-cleaned {} old cached media file(s).", cleaned);
        }
    }
}

fn strip_bundle_cache_hash(dir_name: &str) -> &str {
    if dir_name.len() > 9 {
        let split = dir_name.len() - 9;
        if let Some(rest) = dir_name.get(split..) {
            if rest.starts_with('_') && rest[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                return &dir_name[..split];
            }
        }
    }
    dir_name
}

fn media_display_name(path: &Path) -> String {
    let cache_dir = crate::bundle::get_bundles_cache_dir();
    if path.starts_with(&cache_dir) {
        if let Some(stem) = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
        {
            return format!("{}.koto", strip_bundle_cache_hash(stem));
        }
    }

    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let is_generic = matches!(
        file_name.to_ascii_lowercase().as_str(),
        "subtitles.srt"
            | "subtitle.srt"
            | "sub.srt"
            | "audio.opus"
            | "audio.mp3"
            | "audio.m4a"
            | "video.mkv"
            | "video.mp4"
    );

    if is_generic {
        if let Some(parent) = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
        {
            if !parent.is_empty() && parent != "." {
                return format!("{}/{}", parent, file_name);
            }
        }
    }

    file_name.to_string()
}

fn print_parsed_log(input_path: &Path, sub_path: &Path, vid_path: &Path, line_count: usize) {
    if crate::bundle::is_bundle_file(input_path) || crate::bundle::is_bundle_dir(input_path) {
        let name = input_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bundle.koto");
        println!(
            " ✔ [{}] Parsed {} lines (bundled audio)",
            style(name).cyan(),
            line_count
        );
    } else {
        let sub_name = media_display_name(sub_path);
        let vid_name = media_display_name(vid_path);
        println!(
            " ✔ [{}] Parsed {} lines (paired with {})",
            style(sub_name).cyan(),
            line_count,
            style(vid_name).green()
        );
    }
}

fn load_single_input(input_path: &Path) -> Option<Vec<srt::SubtitleSentence>> {
    let (sub_path, vid_path) = match commands::find_paired_media(input_path) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!(
                " {} Skipping {}: {}",
                style("⚠").yellow(),
                input_path.display(),
                e
            );
            return None;
        }
    };
    let mut sentences = match parse_subtitle(&sub_path) {
        Ok(items) => items,
        Err(e) => {
            eprintln!(
                " {} Failed to parse subtitle {}: {}",
                style("⚠").yellow(),
                sub_path.display(),
                e
            );
            return None;
        }
    };
    for s in &mut sentences {
        s.video_path = Some(vid_path.clone());
    }
    print_parsed_log(input_path, &sub_path, &vid_path, sentences.len());
    Some(sentences)
}

async fn load_and_pair_inputs(
    input_paths: &[PathBuf],
    settings: &config::PreparationSettings,
    client: &reqwest::Client,
) -> Result<Vec<srt::SubtitleSentence>> {
    let mut loaded = Vec::new();

    for input_path in input_paths {
        let Some(sentences) = load_single_input(input_path) else {
            continue;
        };
        loaded.push((input_path.clone(), sentences));
    }

    preparation::open_batch(&mut loaded, client, settings).await;
    let paired_count = loaded.len();
    let all_sentences: Vec<srt::SubtitleSentence> = loaded
        .into_iter()
        .flat_map(|(_, sentences)| sentences)
        .collect();

    if all_sentences.is_empty() {
        anyhow::bail!("No valid subtitle lines found from selected file(s).");
    }

    if paired_count > 1 {
        println!(
            "\n ℹ Total: {} files, {} subtitle lines combined.\n",
            style(paired_count).cyan().bold(),
            style(all_sentences.len()).green().bold()
        );
    }

    Ok(all_sentences)
}

fn parse_session_args() -> Result<(bool, Vec<PathBuf>)> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let is_explore = raw_args.iter().any(|a| a == "--explore" || a == "-e");
    let input_paths: Vec<PathBuf> = raw_args
        .into_iter()
        .filter(|a| a != "--explore" && a != "-e")
        .map(PathBuf::from)
        .collect();
    for path in &input_paths {
        if path.to_string_lossy().starts_with('-') {
            anyhow::bail!(
                "Unknown option '{}'. Run 'kotonoha --help' for usage.",
                path.display()
            );
        }
    }
    let resolved = if input_paths.is_empty() {
        TerminalUi::select_media_files()?
    } else {
        input_paths
    };
    Ok((is_explore, resolved))
}

async fn run_explore_mode(
    sentences: &[srt::SubtitleSentence],
    cfg: &AppConfig,
    db: Database,
    http_client: &reqwest::Client,
) -> Result<()> {
    let user_dict_path = session::resolve_show_user_dict(http_client, sentences).await;
    let tokenizer =
        session::prepare_session_tokenizer(&db, sentences, user_dict_path.as_deref()).await?;
    let mut known_words = db.get_known_words().await?;
    let mut ignored_words = db.get_ignored_words().await?;
    let video_path = sentences.iter().find_map(|s| s.video_path.as_deref());
    TerminalUi::run_explorer(ui::explorer::ExplorerParams {
        sentences,
        tokenizer: &tokenizer,
        known_words: &mut known_words,
        ignored_words: &mut ignored_words,
        video_path,
        cfg,
        db: &db,
        http_client,
    })
    .await?;
    db.close().await
}

#[tokio::main]
async fn main() -> Result<()> {
    let first_arg = std::env::args().nth(1);
    if matches!(first_arg.as_deref(), Some("--doctor" | "doctor")) {
        let args: Vec<_> = std::env::args().skip(2).collect();
        std::process::exit(doctor::run(&args).await?);
    }
    let _ = crate::queue::ensure_mpv_companion_script_installed();
    commands::update::maybe_auto_check_for_updates(first_arg.as_deref()).await;

    if let Some(arg) = first_arg {
        if commands::handle_cli_flag(&arg).await? {
            return Ok(());
        }
    } else if std::io::IsTerminal::is_terminal(&std::io::stdin())
        && std::io::IsTerminal::is_terminal(&std::io::stdout())
    {
        return hub::run_home_loop().await;
    }

    TerminalUi::print_banner();
    let cfg = AppConfig::load()?;
    let mut db = Database::open(&cfg.db_path).await?;
    let http_client = ai::build_http_client();

    let anki_connected = anki::anki_connected(&http_client, &cfg.anki.connect_url).await;
    let unsynced_count = db.count_cards_pending_anki_sync().await.unwrap_or(0);
    print_service_status(&cfg, anki_connected, unsynced_count);
    clean_cache_if_needed(&cfg, &db).await;
    println!();

    let _ = DictionaryService::ensure_offline_dictionaries_ready(&http_client, &mut db).await;
    let (is_explore, input_paths) = parse_session_args()?;
    let sentences = load_and_pair_inputs(&input_paths, &cfg.preparation, &http_client).await?;

    if is_explore {
        return run_explore_mode(&sentences, &cfg, db, &http_client).await;
    }
    session::run_session(sentences, &cfg, db, http_client).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn failed_media_lookup_prevents_cleanup() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let cfg = AppConfig {
            max_cached_cards: 1,
            media_dir: temp.path().into(),
            ..AppConfig::default()
        };
        let db = Database::open(&temp.path().join("cards.db")).await?;
        let paths = ["old.opus", "new.jpg"].map(|name| temp.path().join(name));
        for path in &paths {
            std::fs::write(path, "data")?;
        }
        db.clone().close().await?;
        clean_cache_if_needed(&cfg, &db).await;
        assert!(paths.iter().all(|p| p.exists()));
        Ok(())
    }

    #[test]
    fn test_media_display_name_generic_file_uses_parent() {
        let p = Path::new("/anime/Episode 01/subtitles.srt");
        assert_eq!(media_display_name(p), "Episode 01/subtitles.srt");

        let p2 = Path::new("/anime/Episode 01/audio.opus");
        assert_eq!(media_display_name(p2), "Episode 01/audio.opus");
    }

    #[test]
    fn test_media_display_name_standard_file_returns_filename() {
        let p = Path::new("/anime/[SubsPlease] Yuru Camp - 01.ja.srt");
        assert_eq!(media_display_name(p), "[SubsPlease] Yuru Camp - 01.ja.srt");

        let p2 = Path::new("/anime/[SubsPlease] Yuru Camp - 01.mkv");
        assert_eq!(media_display_name(p2), "[SubsPlease] Yuru Camp - 01.mkv");
    }

    #[test]
    fn test_media_display_name_bundle_cache_recovers_koto() {
        let cache_dir = crate::bundle::get_bundles_cache_dir();
        let p = cache_dir.join("Yuru Camp S3 - 01").join("subtitles.srt");
        assert_eq!(media_display_name(&p), "Yuru Camp S3 - 01.koto");
    }
}
