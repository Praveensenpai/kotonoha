mod backfill;
mod pairing;
pub mod queue;
pub mod update;
pub use backfill::*;
pub use pairing::*;

use anyhow::Result;
use console::style;
use std::path::PathBuf;

use crate::anki;
use crate::config::AppConfig;
use crate::db::Database;
use crate::nlp::JapaneseTokenizer;
use crate::srt::parse_subtitle;
use crate::ui::TerminalUi;

/// Dispatches command-line flags and returns Ok(true) if handled, or Ok(false) to continue.
pub async fn handle_cli_flag(arg: &str) -> Result<bool> {
    if arg == "--version" || arg == "-v" || arg == "-V" {
        println!("kotonoha {}", env!("CARGO_PKG_VERSION"));
        return Ok(true);
    }
    if arg == "update" || arg == "--update" || arg == "-u" {
        let extra_args: Vec<String> = std::env::args().skip(2).collect();
        update::run_update_command(&extra_args).await?;
        return Ok(true);
    }
    if arg == "--help" || arg == "-h" || arg == "--h" {
        println!(
            "🌸 kotonoha {} — Japanese i+1 Sentence Miner\n\n\
            USAGE:\n  \
              kotonoha                           Launch interactive TUI file picker\n  \
              kotonoha <MEDIA_FILE>              Parse specific subtitle/video/koto file\n  \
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
              kotonoha --completions [SHELL]     Generate shell completions (bash, zsh, fish)\n  \
              kotonoha --replace-sub <KOTO> <SRT> Hot-swap subtitle inside an existing .koto bundle\n  \
              kotonoha update           | -u     Check for and install the latest release\n  \
              kotonoha --version        | -v     Print version information\n  \
              kotonoha --help           | -h     Show help information\n  \
              Flags:   --force          | -f     Force re-bundling or overwriting",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(true);
    }
    if arg == "--replace-sub" {
        let bundle_arg = std::env::args().nth(2);
        let sub_arg = std::env::args().nth(3);
        match (bundle_arg, sub_arg) {
            (Some(b), Some(s)) => {
                crate::bundle::replace_bundle_subtitle(&PathBuf::from(b), &PathBuf::from(s))
                    .await?;
                return Ok(true);
            }
            _ => {
                anyhow::bail!("Usage: kotonoha --replace-sub <bundle.koto> <new_sub.srt>");
            }
        }
    }
    if arg == "bundle" && std::env::args().nth(2).as_deref() == Some("replace") {
        let bundle_arg = std::env::args().nth(3);
        let sub_arg = std::env::args().nth(4);
        match (bundle_arg, sub_arg) {
            (Some(b), Some(s)) => {
                crate::bundle::replace_bundle_subtitle(&PathBuf::from(b), &PathBuf::from(s))
                    .await?;
                return Ok(true);
            }
            _ => {
                anyhow::bail!("Usage: kotonoha bundle replace <bundle.koto> <new_sub.srt>");
            }
        }
    }
    if arg == "--completions" || arg == "completions" {
        let shell = std::env::args()
            .nth(2)
            .unwrap_or_else(|| "bash".to_string());
        match shell.as_str() {
            "zsh" => print!("{}", include_str!("../completions/_kotonoha")),
            "fish" => print!("{}", include_str!("../completions/kotonoha.fish")),
            _ => print!("{}", include_str!("../completions/kotonoha.bash")),
        }
        return Ok(true);
    }
    if arg == "--bundle" || arg == "-b" || arg == "bundle" || arg == "--presave" {
        let cfg = AppConfig::load().unwrap_or_default();
        let db = Database::open(&cfg.db_path).await.ok();

        let raw_args: Vec<String> = std::env::args().skip(2).collect();
        let force = raw_args.iter().any(|a| a == "--force" || a == "-f");
        let non_flag_args: Vec<PathBuf> = raw_args
            .into_iter()
            .filter(|a| a != "--force" && a != "-f")
            .map(PathBuf::from)
            .collect();

        let direct_arg = non_flag_args.first().cloned();
        let custom_out = non_flag_args.get(1).cloned();

        if let Some(input_path) = direct_arg {
            let (sub_path, vid_path) = find_paired_media_for_bundling(&input_path)?;
            let options = crate::bundle::CreateBundleOptions {
                output_path: custom_out.as_deref(),
                force,
                db: db.as_ref(),
                storage_strategy: cfg.bundle_storage,
                bundles_dir: &cfg.bundles_dir,
            };
            crate::bundle::create_bundle(&vid_path, &sub_path, options).await?;
        } else {
            let selected_files = TerminalUi::select_bundle_source_files()?;
            let total = selected_files.len();
            let batch_start = std::time::Instant::now();
            let mut completed_count = 0;
            for (idx, input_path) in selected_files.iter().enumerate() {
                if total > 1 {
                    println!(
                        "\n--- [Batch Item {}/{}] Processing: {} ---",
                        idx + 1,
                        total,
                        input_path.display()
                    );
                }
                match find_paired_media_for_bundling(input_path) {
                    Ok((sub_path, vid_path)) => {
                        let options = crate::bundle::CreateBundleOptions {
                            output_path: None,
                            force,
                            db: db.as_ref(),
                            storage_strategy: cfg.bundle_storage,
                            bundles_dir: &cfg.bundles_dir,
                        };
                        if crate::bundle::create_bundle(&vid_path, &sub_path, options)
                            .await
                            .is_ok()
                        {
                            completed_count += 1;
                        }
                    }
                    Err(e) => {
                        eprintln!(" ✖ Skipping {}: {}", input_path.display(), e);
                    }
                }
            }
            if total > 1 {
                let batch_dur = batch_start.elapsed();
                let avg_dur = if completed_count > 0 {
                    batch_dur / (completed_count as u32)
                } else {
                    std::time::Duration::ZERO
                };
                println!(
                    "\n {}",
                    style(format!(
                        "✨ Batch completed: {}/{} bundles processed in {} (avg {}/bundle)",
                        completed_count,
                        total,
                        crate::ui::format_duration(batch_dur),
                        crate::ui::format_duration(avg_dur),
                    ))
                    .green()
                    .bold()
                );
            }
        }
        if let Some(db) = db {
            db.close().await?;
        }
        return Ok(true);
    }
    if arg == "--bundles" || arg == "-B" || arg == "--manage-bundles" || arg == "bundles" {
        let cfg = AppConfig::load().unwrap_or_default();
        let db = Database::open(&cfg.db_path).await?;
        let res = TerminalUi::manage_bundles_interactive(&db).await;
        db.close().await?;
        res?;
        return Ok(true);
    }
    if arg == "--clean-bundled" || arg == "-C" || arg == "--clean-sources" || arg == "--clean" {
        let cfg = AppConfig::load().unwrap_or_default();
        let db = Database::open(&cfg.db_path).await?;
        let res = TerminalUi::clean_bundled_sources_interactive(&db).await;
        db.close().await?;
        res?;
        return Ok(true);
    }
    if arg == "--config" || arg == "-c" {
        let mut cfg = AppConfig::load()?;
        TerminalUi::configure_interactive(&mut cfg)?;
        return Ok(true);
    }
    if arg == "--show-config" || arg == "-S" {
        let cfg = AppConfig::load()?;
        TerminalUi::show_config(&cfg);
        return Ok(true);
    }
    if arg == "--sync" || arg == "-s" {
        let cfg = AppConfig::load()?;
        let db = Database::open(&cfg.db_path).await?;
        let res = anki::sync_to_anki(&cfg, &db).await;
        db.close().await?;
        res?;
        return Ok(true);
    }
    if arg == "--inspect" || arg == "-i" {
        let cfg = AppConfig::load()?;
        let db = Database::open(&cfg.db_path).await?;
        let input_path = match std::env::args().nth(2) {
            Some(p) => PathBuf::from(p),
            None => TerminalUi::select_media_file()?,
        };
        let (subtitle_path, video_path) = match find_paired_media(&input_path) {
            Ok((sub, vid)) => (sub, Some(vid)),
            Err(_) => {
                let ext = input_path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let sub = if crate::srt::is_subtitle_extension(&ext) {
                    input_path
                } else {
                    let srt = input_path.with_extension("ja.srt");
                    if srt.exists() {
                        srt
                    } else {
                        input_path
                    }
                };
                (sub, None)
            }
        };
        let sentences = parse_subtitle(&subtitle_path)?;
        let tokenizer = JapaneseTokenizer::new()?;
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
        res?;
        return Ok(true);
    }
    if arg == "--explore" || arg == "-e" || arg == "explore" {
        let cfg = AppConfig::load()?;
        let mut db = Database::open(&cfg.db_path).await?;
        let http_client = crate::ai::build_http_client();
        let _ = crate::dict::DictionaryService::ensure_offline_dictionaries_ready(
            &http_client,
            &mut db,
        )
        .await;

        let input_paths: Vec<PathBuf> = std::env::args()
            .skip(2)
            .filter(|a| !a.starts_with('-'))
            .map(PathBuf::from)
            .collect();
        let input_paths = if input_paths.is_empty() {
            TerminalUi::select_media_files()?
        } else {
            input_paths
        };
        let mut sentences = Vec::new();
        for p in &input_paths {
            let (sub_path, vid_path) = match find_paired_media(p) {
                Ok((sub, vid)) => (sub, Some(vid)),
                Err(_) => (p.clone(), None),
            };
            if let Ok(mut parsed) = parse_subtitle(&sub_path) {
                if let Some(ref vid) = vid_path {
                    for s in &mut parsed {
                        s.video_path = Some(vid.clone());
                    }
                }
                sentences.extend(parsed);
            }
        }
        let tokenizer = JapaneseTokenizer::new()?;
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
        db.close().await?;
        return Ok(true);
    }
    if arg == "--manage-ignored" || arg == "-I" || arg == "--ignored" {
        let cfg = AppConfig::load()?;
        let db = Database::open(&cfg.db_path).await?;
        let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
        let words = words_with_readings(&tokenizer, db.get_ignored_words_sorted().await?);
        let to_remove = TerminalUi::manage_ignored_words(&words)?;
        if !to_remove.is_empty() {
            let count = db.remove_ignored_words(&to_remove).await?;
            println!(" ✔ Removed {} word(s) from the ignore list.", count);
        } else {
            println!(" ℹ No changes made.");
        }
        db.close().await?;
        return Ok(true);
    }
    if arg == "--manage-known" || arg == "-k" || arg == "--known" {
        let cfg = AppConfig::load()?;
        let db = Database::open(&cfg.db_path).await?;
        let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
        let words = words_with_readings(
            &tokenizer,
            db.get_known_words_sorted_by_source("known").await?,
        );
        let to_remove = TerminalUi::manage_known_words(&words)?;
        if !to_remove.is_empty() {
            let count = db.remove_known_words(&to_remove).await?;
            println!(" ✔ Removed {} word(s) from your known list.", count);
        } else {
            println!(" ℹ No changes made.");
        }
        db.close().await?;
        return Ok(true);
    }
    if arg == "--manage-mined" || arg == "-m" || arg == "--mined" {
        let cfg = AppConfig::load()?;
        let db = Database::open(&cfg.db_path).await?;
        let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
        let words = words_with_readings(
            &tokenizer,
            db.get_known_words_sorted_by_source("mined").await?,
        );
        let to_remove = TerminalUi::manage_mined_words(&words)?;
        if !to_remove.is_empty() {
            let count = db.remove_known_words(&to_remove).await?;
            println!(" ✔ Removed {} word(s) from your mined list.", count);
        } else {
            println!(" ℹ No changes made.");
        }
        db.close().await?;
        return Ok(true);
    }
    if arg == "--backfill-translations" || arg == "-T" || arg == "backfill-translations" {
        let cfg = AppConfig::load()?;
        let db = Database::open(&cfg.db_path).await?;
        let res = run_backfill_translations_command(&cfg, &db).await;
        db.close().await?;
        res?;
        return Ok(true);
    }
    if arg == "--queue" || arg == "-q" || arg == "queue" {
        let cfg = AppConfig::load()?;
        let mut db = Database::open(&cfg.db_path).await?;
        let http_client = crate::ai::build_http_client();
        let _ = crate::dict::DictionaryService::ensure_offline_dictionaries_ready(
            &http_client,
            &mut db,
        )
        .await;
        let res = queue::run_queue_command(&cfg, &mut db, http_client).await;
        db.close().await?;
        res?;
        return Ok(true);
    }

    Ok(false)
}
