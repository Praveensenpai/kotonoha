mod backfill;
mod pairing;
pub mod queue;
pub mod reports;
pub mod update;
pub use backfill::*;
pub use pairing::*;

use anyhow::Result;
use console::style;
use std::path::{Path, PathBuf};

use crate::anki;
use crate::config::AppConfig;
use crate::db::Database;
use crate::nlp::JapaneseTokenizer;
use crate::srt::parse_subtitle;
use crate::ui::TerminalUi;

fn print_help() {
    println!(
        "🌸 kotonoha {} — Japanese i+1 Sentence Miner\n\n\
        USAGE:\n  \
          kotonoha                           Launch interactive TUI file picker\n  \
          kotonoha <MEDIA_FILE>              Parse specific subtitle/video/koto file\n  \
          kotonoha --prepare [FILE]          Choose scope and provider for subtitle review\n  \
          kotonoha --bundle         | -b     Pre-save video into lightweight .koto package (~18MB)\n  \
          kotonoha --bundles        | -B     View, inspect and manage saved .koto bundles\n  \
          kotonoha --clean-bundled  | -C     Select & remove original source files of bundled media\n  \
          kotonoha --config         | -c     Interactive TUI configuration manager\n  \
          kotonoha --show-config    | -S     Display active configuration settings\n  \
          kotonoha --inspect [FILE] | -i     Inspect sentences (Space plays selected audio; ★=i+1)\n  \
          kotonoha --explore [FILE] | -e     Explore sentences sorted by difficulty (i+0 → i+n)\n  \
          kotonoha --manage-known   | -k     View & remove words from the known database\n  \
          kotonoha --manage-mined   | -m     View & remove words from the mined list\n  \
          kotonoha --manage-ignored | -I     View & remove words from the ignore list\n  \
          kotonoha --backfill-translations | -T Generate missing translations for mined cards\n  \
          kotonoha --sync           | -s     Push locally mined cards to Anki\n  \
          kotonoha --queue          | -q     Review & mine queued mpv moments (Shift+Q in mpv)\n  \
          kotonoha --reports [--json|--clear] Inspect or clear reported mining cards\n  \
          kotonoha --completions [SHELL]     Generate shell completions (bash, zsh, fish)\n  \
          kotonoha --replace-sub <KOTO> <SRT> Hot-swap subtitle inside an existing .koto bundle\n  \
          kotonoha update           | -u     Check for and install the latest release\n  \
          kotonoha --version        | -v     Print version information\n  \
          kotonoha --help           | -h     Show help information\n  \
          Flags:   --force          | -f     Force re-bundling or overwriting",
        env!("CARGO_PKG_VERSION")
    );
}

async fn run_replace_sub(
    bundle_arg: Option<String>,
    sub_arg: Option<String>,
    usage: &str,
) -> Result<()> {
    let (Some(b), Some(s)) = (bundle_arg, sub_arg) else {
        anyhow::bail!("{usage}");
    };
    crate::bundle::replace_bundle_subtitle(&PathBuf::from(b), &PathBuf::from(s)).await
}

fn print_completions() {
    let shell = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "bash".to_string());
    match shell.as_str() {
        "zsh" => print!("{}", include_str!("../completions/_kotonoha")),
        "fish" => print!("{}", include_str!("../completions/kotonoha.fish")),
        _ => print!("{}", include_str!("../completions/kotonoha.bash")),
    }
}

async fn bundle_batch(
    selected_files: &[PathBuf],
    force: bool,
    cfg: &AppConfig,
    db: Option<&Database>,
) {
    let total = selected_files.len();
    let batch_start = std::time::Instant::now();
    let mut completed = 0;
    for (idx, input_path) in selected_files.iter().enumerate() {
        if total > 1 {
            println!(
                "\n--- [Batch Item {}/{}] Processing: {} ---",
                idx + 1,
                total,
                input_path.display()
            );
        }
        let Ok((sub_path, vid_path)) = find_paired_media_for_bundling(input_path) else {
            eprintln!(" ✖ Skipping {}: failed to pair media", input_path.display());
            continue;
        };
        let options = crate::bundle::CreateBundleOptions {
            output_path: None,
            force,
            db,
            storage_strategy: cfg.bundle_storage,
            bundles_dir: &cfg.bundles_dir,
        };
        if crate::bundle::create_bundle(&vid_path, &sub_path, options)
            .await
            .is_ok()
        {
            completed += 1;
        }
    }
    if total > 1 {
        let batch_dur = batch_start.elapsed();
        let avg_dur = if completed > 0 {
            batch_dur / (completed as u32)
        } else {
            std::time::Duration::ZERO
        };
        println!(
            "\n {}",
            style(format!(
                "✨ Batch completed: {completed}/{total} bundles processed in {} (avg {}/bundle)",
                crate::ui::format_duration(batch_dur),
                crate::ui::format_duration(avg_dur),
            ))
            .green()
            .bold()
        );
    }
}

async fn run_bundle_command() -> Result<()> {
    let cfg = AppConfig::load().unwrap_or_default();
    let db = Database::open(&cfg.db_path).await.ok();
    let raw_args: Vec<String> = std::env::args().skip(2).collect();
    let force = raw_args.iter().any(|a| a == "--force" || a == "-f");
    let non_flag_args: Vec<PathBuf> = raw_args
        .into_iter()
        .filter(|a| a != "--force" && a != "-f")
        .map(PathBuf::from)
        .collect();
    if let Some(input_path) = non_flag_args.first() {
        let (sub_path, vid_path) = find_paired_media_for_bundling(input_path)?;
        let options = crate::bundle::CreateBundleOptions {
            output_path: non_flag_args.get(1).map(PathBuf::as_path),
            force,
            db: db.as_ref(),
            storage_strategy: cfg.bundle_storage,
            bundles_dir: &cfg.bundles_dir,
        };
        crate::bundle::create_bundle(&vid_path, &sub_path, options).await?;
    } else {
        let selected = TerminalUi::select_bundle_source_files()?;
        bundle_batch(&selected, force, &cfg, db.as_ref()).await;
    }
    if let Some(db) = db {
        db.close().await?;
    }
    Ok(())
}

fn resolve_inspect_pair(input_path: &Path) -> (PathBuf, Option<PathBuf>) {
    if let Ok((sub, vid)) = find_paired_media(input_path) {
        return (sub, Some(vid));
    }
    let ext = input_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let sub = if crate::srt::is_subtitle_extension(&ext) {
        input_path.to_path_buf()
    } else {
        let srt = input_path.with_extension("ja.srt");
        if srt.exists() {
            srt
        } else {
            input_path.to_path_buf()
        }
    };
    (sub, None)
}

async fn run_inspect_command() -> Result<()> {
    let cfg = AppConfig::load()?;
    let db = Database::open(&cfg.db_path).await?;
    let input_path = match std::env::args().nth(2) {
        Some(p) => PathBuf::from(p),
        None => TerminalUi::select_media_file()?,
    };
    let (subtitle_path, video_path) = resolve_inspect_pair(&input_path);
    let mut sentences = parse_subtitle(&subtitle_path)?;
    crate::preparation::reuse(&input_path, &mut sentences);
    let tokenizer = JapaneseTokenizer::for_cues(&sentences, None)?;
    let known_words = db.get_known_words().await?;
    let ignored_words = db.get_ignored_words().await?;
    let res = TerminalUi::inspect_sentences(crate::ui::InspectSentencesParams {
        sentences: &sentences,
        tokenizer: &tokenizer,
        known_words: &known_words,
        ignored_words: &ignored_words,
        video_path: video_path.as_deref(),
    });
    db.close().await?;
    res
}

async fn run_explore_command() -> Result<()> {
    let cfg = AppConfig::load()?;
    let mut db = Database::open(&cfg.db_path).await?;
    let http_client = crate::ai::build_http_client();
    let _ =
        crate::dict::DictionaryService::ensure_offline_dictionaries_ready(&http_client, &mut db)
            .await;
    let raw_paths: Vec<PathBuf> = std::env::args()
        .skip(2)
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .collect();
    let input_paths = if raw_paths.is_empty() {
        TerminalUi::select_media_files()?
    } else {
        raw_paths
    };
    let mut loaded = Vec::new();
    for p in &input_paths {
        let (sub_path, vid_path) = find_paired_media(p)
            .map(|(s, v)| (s, Some(v)))
            .unwrap_or_else(|_| (p.clone(), None));
        let Ok(mut parsed) = parse_subtitle(&sub_path) else {
            continue;
        };
        if let Some(ref vid) = vid_path {
            parsed
                .iter_mut()
                .for_each(|s| s.video_path = Some(vid.clone()));
        }
        loaded.push((p.clone(), parsed));
    }
    crate::preparation::open_batch(&mut loaded, &http_client, &cfg.preparation).await;
    let sentences: Vec<_> = loaded.into_iter().flat_map(|(_, cues)| cues).collect();
    let dict = crate::session::resolve_show_user_dict(&http_client, &sentences).await;
    let tokenizer = JapaneseTokenizer::for_cues(&sentences, dict.as_deref())?;
    let mut known_words = db.get_known_words().await?;
    let mut ignored_words = db.get_ignored_words().await?;
    let video_path = sentences.iter().find_map(|s| s.video_path.as_deref());
    let selected = TerminalUi::run_explorer(crate::ui::explorer::ExplorerParams {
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
    if !selected.is_empty() {
        crate::session::mining::run_mining_loop(selected, &cfg, &mut db, http_client).await?;
    }
    db.close().await
}

async fn run_manage_words_command(mode: &str) -> Result<()> {
    let cfg = AppConfig::load()?;
    let db = Database::open(&cfg.db_path).await?;
    let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
    let (to_remove, label, is_ignored) = match mode {
        "ignored" => {
            let words = words_with_readings(&tokenizer, db.get_ignored_words_sorted().await?);
            (TerminalUi::manage_ignored_words(&words)?, "ignore", true)
        }
        "known" => {
            let words = words_with_readings(
                &tokenizer,
                db.get_known_words_sorted_by_source("known").await?,
            );
            (TerminalUi::manage_known_words(&words)?, "known", false)
        }
        _ => {
            let words = words_with_readings(
                &tokenizer,
                db.get_known_words_sorted_by_source("mined").await?,
            );
            (TerminalUi::manage_mined_words(&words)?, "mined", false)
        }
    };
    if to_remove.is_empty() {
        println!(" ℹ No changes made.");
    } else {
        let count = if is_ignored {
            db.remove_ignored_words(&to_remove).await?
        } else {
            db.remove_known_words(&to_remove).await?
        };
        println!(" ✔ Removed {count} word(s) from the {label} list.");
    }
    db.close().await
}

async fn run_db_command(kind: &str) -> Result<()> {
    let cfg = AppConfig::load()?;
    let mut db = Database::open(&cfg.db_path).await?;
    let res = match kind {
        "bundles" => TerminalUi::manage_bundles_interactive(&db).await,
        "clean" => TerminalUi::clean_bundled_sources_interactive(&db).await,
        "sync" => anki::sync_to_anki(&cfg, &db).await,
        "backfill" => run_backfill_translations_command(&cfg, &db).await,
        _ => {
            let http_client = crate::ai::build_http_client();
            let _ = crate::dict::DictionaryService::ensure_offline_dictionaries_ready(
                &http_client,
                &mut db,
            )
            .await;
            queue::run_queue_command(&cfg, &mut db, http_client).await
        }
    };
    db.close().await?;
    res
}

/// Dispatches command-line flags and returns Ok(true) if handled, or Ok(false) to continue.
pub async fn handle_cli_flag(arg: &str) -> Result<bool> {
    match arg {
        "--version" | "-v" | "-V" => println!("kotonoha {}", env!("CARGO_PKG_VERSION")),
        "update" | "--update" | "-u" => {
            let extra_args: Vec<String> = std::env::args().skip(2).collect();
            update::run_update_command(&extra_args).await?;
        }
        "--help" | "-h" | "--h" => print_help(),
        "--replace-sub" => {
            run_replace_sub(
                std::env::args().nth(2),
                std::env::args().nth(3),
                "Usage: kotonoha --replace-sub <bundle.koto> <new_sub.srt>",
            )
            .await?;
        }
        "bundle" if std::env::args().nth(2).as_deref() == Some("replace") => {
            run_replace_sub(
                std::env::args().nth(3),
                std::env::args().nth(4),
                "Usage: kotonoha bundle replace <bundle.koto> <new_sub.srt>",
            )
            .await?;
        }
        "--completions" | "completions" => print_completions(),
        "--bundle" | "-b" | "bundle" | "--presave" => run_bundle_command().await?,
        "--bundles" | "-B" | "--manage-bundles" | "bundles" => run_db_command("bundles").await?,
        "--clean-bundled" | "-C" | "--clean-sources" | "--clean" => {
            run_db_command("clean").await?;
        }
        "--config" | "-c" => TerminalUi::configure_interactive(&mut AppConfig::load()?)?,
        "--show-config" | "-S" => TerminalUi::show_config(&AppConfig::load()?),
        "--sync" | "-s" => run_db_command("sync").await?,
        "--inspect" | "-i" => run_inspect_command().await?,
        "--explore" | "-e" | "explore" => run_explore_command().await?,
        "--manage-ignored" | "-I" | "--ignored" => run_manage_words_command("ignored").await?,
        "--manage-known" | "-k" | "--known" => run_manage_words_command("known").await?,
        "--manage-mined" | "-m" | "--mined" => run_manage_words_command("mined").await?,
        "--backfill-translations" | "-T" | "backfill-translations" => {
            run_db_command("backfill").await?;
        }
        "--queue" | "-q" | "queue" => run_db_command("queue").await?,
        "--reports" | "reports" => {
            let extra_args: Vec<String> = std::env::args().skip(2).collect();
            reports::run_reports_command(&extra_args)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
