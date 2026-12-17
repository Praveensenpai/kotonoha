mod ai;
mod anki;
mod bundle;
mod commands;
mod config;
mod db;
mod dict;
mod media;
mod miner;
mod nlp;
mod queue;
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

    if cfg.ai.enable_ai {
        match (cfg.ai.has_valid_groq_key(), cfg.ai.has_valid_gemini_key()) {
            (true, true) => println!(
                " {}  Groq AI ready (Model: {}, fallback: Gemini {})",
                style("✔").green().bold(),
                style(&cfg.ai.groq_model).cyan().bold(),
                style(&cfg.ai.gemini_model).dim()
            ),
            (true, false) => println!(
                " {}  Groq AI ready (Model: {})",
                style("✔").green().bold(),
                style(&cfg.ai.groq_model).cyan().bold()
            ),
            (false, true) => println!(
                " {}  Gemini AI ready (Model: {})",
                style("✔").green().bold(),
                style(&cfg.ai.gemini_model).cyan().bold()
            ),
            (false, false) => println!(
                " {}  AI API key not set — AI disambiguation & translations disabled.\n    Set {} / {} env var or run {} to configure.",
                style("⚠").yellow().bold(),
                style("GROQ_API_KEY").yellow().bold(),
                style("GEMINI_API_KEY").yellow().bold(),
                style("kotonoha --config").cyan()
            ),
        }
    }

    if unsynced_count > 0 {
        println!(
            " {}  {} unsynced card{} in database. Please run {} so old media can be cleaned up.",
            style("⚠").yellow().bold(),
            style(unsynced_count).yellow().bold(),
            if unsynced_count == 1 { "" } else { "s" },
            style("kotonoha --sync").cyan()
        );
    }

    let queue_path = crate::queue::queue_file_path();
    if let Ok(entries) = crate::queue::read_queue(&queue_path) {
        if !entries.is_empty() {
            println!(
                " {}  {} queued timestamp{} from mpv. Run {} to mine.",
                style("📥").cyan(),
                style(entries.len()).cyan().bold(),
                if entries.len() == 1 { "" } else { "s" },
                style("kotonoha --queue").cyan().bold()
            );
        }
    }
}

async fn clean_cache_if_needed(cfg: &AppConfig, db: &Database) {
    if cfg.max_cached_cards == 0 {
        return;
    }
    let protected = db.get_unsynced_media_paths().await.unwrap_or_default();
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

fn load_and_pair_inputs(input_paths: &[PathBuf]) -> Result<Vec<srt::SubtitleSentence>> {
    let mut all_sentences = Vec::new();
    let mut paired_count = 0;

    for input_path in input_paths {
        let (sub_path, vid_path) = match commands::find_paired_media(input_path) {
            Ok(pair) => pair,
            Err(e) => {
                eprintln!(
                    " {} Skipping {}: {}",
                    style("⚠").yellow(),
                    input_path.display(),
                    e
                );
                continue;
            }
        };

        match parse_subtitle(&sub_path) {
            Ok(mut sentences) => {
                for s in &mut sentences {
                    s.video_path = Some(vid_path.clone());
                }
                print_parsed_log(input_path, &sub_path, &vid_path, sentences.len());
                all_sentences.extend(sentences);
                paired_count += 1;
            }
            Err(e) => {
                eprintln!(
                    " {} Failed to parse subtitle {}: {}",
                    style("⚠").yellow(),
                    sub_path.display(),
                    e
                );
            }
        }
    }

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

#[tokio::main]
async fn main() -> Result<()> {
    let _ = crate::queue::ensure_mpv_companion_script_installed();

    let first_arg = std::env::args().nth(1);
    commands::update::maybe_auto_check_for_updates(first_arg.as_deref()).await;

    if let Some(arg) = first_arg {
        if commands::handle_cli_flag(&arg).await? {
            return Ok(());
        }
    }

    TerminalUi::print_banner();

    let cfg = AppConfig::load()?;
    let mut db = Database::open(&cfg.db_path).await?;
    let http_client = ai::build_http_client();

    let anki_connected = anki::anki_connected(&cfg.anki.connect_url).await;
    let unsynced = db.get_unsynced_mined_cards().await.unwrap_or_default();
    print_service_status(&cfg, anki_connected, unsynced.len());

    clean_cache_if_needed(&cfg, &db).await;
    println!();

    let _ = DictionaryService::ensure_offline_dictionaries_ready(&http_client, &mut db).await;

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

    let input_paths = if input_paths.is_empty() {
        TerminalUi::select_media_files()?
    } else {
        input_paths
    };

    let sentences = load_and_pair_inputs(&input_paths)?;

    if is_explore {
        let tokenizer = nlp::JapaneseTokenizer::new()?;
        let mut known_words = db.get_known_words().await?;
        let mut ignored_words = db.get_ignored_words().await?;
        let video_path = sentences.iter().find_map(|s| s.video_path.as_deref());
        TerminalUi::run_explorer(ui::explorer::ExplorerParams {
            sentences: &sentences,
            tokenizer: &tokenizer,
            known_words: &mut known_words,
            ignored_words: &mut ignored_words,
            video_path,
            cfg: &cfg,
            db: &db,
            http_client: &http_client,
        })
        .await?;
        db.close().await?;
        return Ok(());
    }

    session::run_session(sentences, &cfg, db, http_client).await
}

#[cfg(test)]
mod tests {
    use super::*;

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
