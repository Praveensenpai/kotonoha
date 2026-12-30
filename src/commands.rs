mod backfill;
mod pairing;
pub mod reports;
pub mod update;
pub use backfill::*;
pub use pairing::*;

use anyhow::Result;
use console::style;
use std::path::PathBuf;

use crate::anki;
use crate::config::AppConfig;
use crate::db::Database;
use crate::format::format_duration;
use crate::gui::LaunchMode;

fn print_help() {
    println!(
        "kotonoha {}   Japanese i+1 Sentence Miner (Desktop GUI + CLI)\n\n\
        USAGE:\n  \
          kotonoha                           Open the desktop GUI Home Hub\n  \
          kotonoha <MEDIA_FILE>...           Open GUI directly in Mining mode\n  \
          kotonoha --explore [FILE] | -e     Open GUI in subtitle Explore mode\n  \
          kotonoha --queue          | -q     Open GUI in MPV Queue mode\n  \
          kotonoha --bundles        | -B     Open GUI in Bundle Manager\n  \
          kotonoha --config         | -c     Open GUI in Settings\n  \
          kotonoha --manage-known   | -k     Open GUI in Known Words list\n  \
          kotonoha --manage-mined   | -m     Open GUI in Mined Words list\n  \
          kotonoha --manage-ignored | -I     Open GUI in Ignored Words list\n  \
          kotonoha --bundle [FILE]  | -b     Create .koto bundle (headless CLI)\n  \
          kotonoha --clean-bundled  | -C     Open GUI Bundle Manager to clean sources\n  \
          kotonoha --show-config    | -S     Print active configuration (headless)\n  \
          kotonoha --sync           | -s     Push locally mined cards to Anki (headless)\n  \
          kotonoha --backfill-translations | -T Generate missing translations (headless)\n  \
          kotonoha --doctor [--json]         Check setup without changing files (alias: doctor)\n  \
          kotonoha --reports [--json|--clear] Inspect or clear reported mining cards (headless)\n  \
          kotonoha --completions [SHELL]     Generate shell completions (bash, zsh, fish)\n  \
          kotonoha --replace-sub <KOTO> <SRT> Hot-swap subtitle inside an existing .koto bundle\n  \
          kotonoha update           | -u     Check for and install the latest release\n  \
          kotonoha --version        | -v     Print version information\n  \
          kotonoha --help           | -h     Show help information",
        env!("CARGO_PKG_VERSION")
    );
}

fn show_config_stdout(cfg: &AppConfig) {
    println!("kotonoha {} config", env!("CARGO_PKG_VERSION"));
    println!(
        "  config_dir:         {}",
        crate::config::default_config_dir().display()
    );
    println!("  db_path:            {}", cfg.db_path.display());
    println!("  media_dir:          {}", cfg.media_dir.display());
    println!("  bundles_dir:        {}", cfg.bundles_dir.display());
    println!("  default_card_limit: {}", cfg.default_card_limit);
    println!("  max_cached_cards:   {}", cfg.max_cached_cards);
    println!("  anki.connect_url:   {}", cfg.anki.connect_url);
    println!("  anki.deck_name:     {}", cfg.anki.deck_name);
    println!("  ai.enable_ai:       {}", cfg.ai.enable_ai);
    println!("  ai.gemini_model:    {}", cfg.ai.gemini_model);
    println!("  nadeshiko.enabled:  {}", cfg.nadeshiko.enabled);
    println!("  grammar.enabled:    {}", cfg.grammar.enabled);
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
    let Some(input_path) = non_flag_args.first() else {
        if let Some(db) = db {
            let _ = db.close().await;
        }
        anyhow::bail!("Usage: kotonoha --bundle <MEDIA_FILE> [OUTPUT.koto] [--force]");
    };
    let start = std::time::Instant::now();
    let (sub_path, vid_path) = find_paired_media_for_bundling(input_path)?;
    let options = crate::bundle::CreateBundleOptions {
        output_path: non_flag_args.get(1).map(PathBuf::as_path),
        force,
        db: db.as_ref(),
        storage_strategy: cfg.bundle_storage,
        bundles_dir: &cfg.bundles_dir,
    };
    crate::bundle::create_bundle(&vid_path, &sub_path, options).await?;
    println!(
        " {}",
        style(format!(
            "Bundle created in {}.",
            format_duration(start.elapsed())
        ))
        .green()
    );
    if let Some(db) = db {
        db.close().await?;
    }
    Ok(())
}

async fn run_db_command(kind: &str) -> Result<()> {
    let cfg = AppConfig::load()?;
    let db = Database::open(&cfg.db_path).await?;
    let res = match kind {
        "sync" => anki::sync_to_anki(&cfg, &db).await,
        _ => run_backfill_translations_command(&cfg, &db).await,
    };
    db.close().await?;
    res
}

fn parse_gui_mode(args: &[String]) -> Option<LaunchMode> {
    let first = args.first().map(String::as_str)?;
    match first {
        "--reports" | "reports" if args.len() == 1 => Some(LaunchMode::Reports),
        "--bundles" | "-B" | "--manage-bundles" | "bundles" | "--clean-bundled" | "-C" => {
            Some(LaunchMode::Bundles)
        }
        "--config" | "-c" => Some(LaunchMode::Settings),
        "--queue" | "-q" | "queue" => Some(LaunchMode::Queue),
        "--manage-known" | "-k" | "--known" => Some(LaunchMode::Vocab(0)),
        "--manage-mined" | "-m" | "--mined" => Some(LaunchMode::Vocab(1)),
        "--manage-ignored" | "-I" | "--ignored" => Some(LaunchMode::Vocab(2)),
        "--explore" | "-e" | "explore" => Some(LaunchMode::Explore(
            args[1..]
                .iter()
                .filter(|a| !a.starts_with('-'))
                .map(PathBuf::from)
                .collect(),
        )),
        _ => None,
    }
}

fn maybe_handle_headless_empty_queue(first: &str) -> bool {
    if !matches!(first, "--queue" | "-q" | "queue") {
        return false;
    }
    let has_display =
        std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
    if has_display {
        return false;
    }
    let entries = crate::queue::read_queue(&crate::queue::queue_file_path()).unwrap_or_default();
    if !entries.is_empty() {
        return false;
    }
    if crate::queue::companion_path().is_file() {
        println!("Queue is empty. Press Shift+Q in mpv to save a moment.");
    } else {
        println!(
            "Queue is empty. Install scripts/kotonoha-queue.lua in your mpv scripts directory."
        );
    }
    true
}

/// Dispatch CLI flags: returns `Ok(None)` if handled headlessly, or `Ok(Some(mode))` to open GUI.
pub async fn handle_cli_args(args: &[String]) -> Result<Option<LaunchMode>> {
    let Some(first) = args.first().map(String::as_str) else {
        return Ok(Some(LaunchMode::Home));
    };
    if maybe_handle_headless_empty_queue(first) {
        return Ok(None);
    }
    if let Some(mode) = parse_gui_mode(args) {
        return Ok(Some(mode));
    }
    match first {
        "--version" | "-v" | "-V" => println!("kotonoha {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "--h" => print_help(),
        "update" | "--update" | "-u" => update::run_update_command(&args[1..]).await?,
        "--replace-sub" => {
            run_replace_sub(
                args.get(1).cloned(),
                args.get(2).cloned(),
                "Usage: kotonoha --replace-sub <bundle.koto> <new_sub.srt>",
            )
            .await?;
        }
        "bundle" if args.get(1).map(String::as_str) == Some("replace") => {
            run_replace_sub(
                args.get(2).cloned(),
                args.get(3).cloned(),
                "Usage: kotonoha bundle replace <bundle.koto> <new_sub.srt>",
            )
            .await?;
        }
        "--completions" | "completions" => print_completions(),
        "--bundle" | "-b" | "bundle" | "--presave" => run_bundle_command().await?,
        "--show-config" | "-S" => show_config_stdout(&AppConfig::load()?),
        "--sync" | "-s" => run_db_command("sync").await?,
        "--backfill-translations" | "-T" | "backfill-translations" => {
            run_db_command("backfill").await?;
        }
        "--reports" | "reports" => reports::run_reports_command(&args[1..])?,
        other if other.starts_with('-') => {
            anyhow::bail!("Unknown option '{other}'. Run 'kotonoha --help' for usage.");
        }
        _ => {
            return Ok(Some(LaunchMode::Mine(
                args.iter().map(PathBuf::from).collect(),
            )))
        }
    }
    Ok(None)
}
