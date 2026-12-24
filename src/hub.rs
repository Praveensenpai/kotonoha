use anyhow::Result;

use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::DictionaryService;
use crate::ui::home::{run_home_hub, HomeAction, HomeStats};
use crate::ui::kit::{run_select, SelectItem, SelectSpec};
use crate::ui::theme::Theme;
use crate::ui::TerminalUi;
use crate::{ai, anki, commands, queue, reports, session};

async fn collect_home_stats(
    cfg: &AppConfig,
    db: &Database,
    client: &reqwest::Client,
    status_message: Option<String>,
) -> HomeStats {
    let anki_connected = anki::anki_connected(client, &cfg.anki.connect_url).await;
    let ai_label = if cfg.ai.enable_ai {
        cfg.ai
            .provider_chain_labels()
            .into_iter()
            .next()
            .unwrap_or_default()
    } else {
        String::new()
    };
    let queue_count = queue::read_queue(&queue::queue_file_path())
        .map(|v| v.len())
        .unwrap_or(0);
    let unsynced_count = db.count_cards_pending_anki_sync().await.unwrap_or(0);
    let known_count = db
        .get_known_words_sorted_by_source("known")
        .await
        .map(|v| v.len())
        .unwrap_or(0);
    let mined_count = db
        .get_known_words_sorted_by_source("mined")
        .await
        .map(|v| v.len())
        .unwrap_or(0);
    let ignored_count = db.get_ignored_words().await.map(|s| s.len()).unwrap_or(0);
    let bundle_count = db
        .get_all_bundled_media()
        .await
        .map(|v| v.len())
        .unwrap_or(0);
    let reports_count = reports::read_reports(&reports::reports_file_path())
        .map(|v| v.len())
        .unwrap_or(0);

    HomeStats {
        version: env!("CARGO_PKG_VERSION").to_string(),
        anki_connected,
        ai_label,
        queue_count,
        unsynced_count,
        known_count,
        mined_count,
        ignored_count,
        bundle_count,
        reports_count,
        status_message,
    }
}

async fn run_vocabulary_menu(db: &Database) -> Result<Option<String>> {
    let known = db
        .get_known_words_sorted_by_source("known")
        .await
        .map(|v| v.len())
        .unwrap_or(0);
    let mined = db
        .get_known_words_sorted_by_source("mined")
        .await
        .map(|v| v.len())
        .unwrap_or(0);
    let ignored = db.get_ignored_words().await.map(|s| s.len()).unwrap_or(0);
    let items = vec![
        SelectItem::simple("Known Words")
            .with_badge(format!("{known}"), Theme::GREEN)
            .with_detail("Review or remove words marked as known."),
        SelectItem::simple("Mined Words")
            .with_badge(format!("{mined}"), Theme::CYAN)
            .with_detail("Review or remove words already mined."),
        SelectItem::simple("Ignored Words")
            .with_badge(format!("{ignored}"), Theme::SUBTEXT)
            .with_detail("Review or remove ignored names and terms."),
        SelectItem::simple("Back").with_detail("Return to Home Hub."),
    ];
    let spec = SelectSpec {
        title: "Vocabulary Lists",
        subtitle: "Manage saved word lists",
        help: "Esc goes back.",
        items: &items,
        default_idx: 0,
    };
    let mode = match run_select(&spec)? {
        Some(0) => "known",
        Some(1) => "mined",
        Some(2) => "ignored",
        _ => return Ok(None),
    };
    commands::run_manage_words_command(mode).await?;
    Ok(Some(format!("Updated {mode} word list.")))
}

async fn run_inspect_from_hub(db: &Database) -> Result<Option<String>> {
    let input_path = TerminalUi::select_media_file()?;
    let (subtitle_path, video_path) = commands::resolve_inspect_pair(&input_path);
    let mut sentences = crate::srt::parse_subtitle(&subtitle_path)?;
    crate::preparation::reuse(&input_path, &mut sentences);
    let tokenizer = crate::nlp::JapaneseTokenizer::for_cues(&sentences, None)?;
    let known_words = db.get_known_words().await?;
    let ignored_words = db.get_ignored_words().await?;
    TerminalUi::inspect_sentences(crate::ui::InspectSentencesParams {
        sentences: &sentences,
        tokenizer: &tokenizer,
        known_words: &known_words,
        ignored_words: &ignored_words,
        video_path: video_path.as_deref(),
    })?;
    Ok(None)
}

async fn dispatch_home_action(
    action: HomeAction,
    cfg: &mut AppConfig,
    http_client: &reqwest::Client,
) -> Result<Option<String>> {
    match action {
        HomeAction::Quit => Ok(None),
        HomeAction::Settings => {
            TerminalUi::configure_interactive(cfg)?;
            *cfg = AppConfig::load()?;
            Ok(Some("Settings updated.".to_string()))
        }
        HomeAction::Update => {
            commands::update::run_update_command(&[]).await?;
            Ok(Some("Update check finished.".to_string()))
        }
        HomeAction::Reports => {
            commands::reports::run_reports_command(&[])?;
            let _ = crate::ui::kit::run_confirm(&crate::ui::kit::ConfirmSpec {
                title: "Reports",
                message: "Press Enter or Esc to return to Home Hub.",
                default_yes: true,
            })?;
            Ok(None)
        }
        other => dispatch_db_action(other, cfg, http_client).await,
    }
}

async fn dispatch_db_action(
    action: HomeAction,
    cfg: &AppConfig,
    http_client: &reqwest::Client,
) -> Result<Option<String>> {
    let mut db = Database::open(&cfg.db_path).await?;
    let result = match action {
        HomeAction::Mine => {
            let _ =
                DictionaryService::ensure_offline_dictionaries_ready(http_client, &mut db).await;
            let paths = TerminalUi::select_media_files()?;
            let sentences =
                crate::load_and_pair_inputs(&paths, &cfg.preparation, http_client).await?;
            session::run_session(sentences, cfg, db, http_client.clone()).await?;
            return Ok(Some("Mining session finished.".to_string()));
        }
        HomeAction::Explore => {
            let _ =
                DictionaryService::ensure_offline_dictionaries_ready(http_client, &mut db).await;
            let paths = TerminalUi::select_media_files()?;
            let sentences =
                crate::load_and_pair_inputs(&paths, &cfg.preparation, http_client).await?;
            crate::run_explore_mode(&sentences, cfg, db, http_client).await?;
            return Ok(Some("Explorer closed.".to_string()));
        }
        HomeAction::Queue => {
            let _ =
                DictionaryService::ensure_offline_dictionaries_ready(http_client, &mut db).await;
            commands::queue::run_queue_command(cfg, &mut db, http_client.clone()).await?;
            Ok(None)
        }
        HomeAction::Inspect => run_inspect_from_hub(&db).await,
        HomeAction::Bundles => {
            TerminalUi::manage_bundles_interactive(&db).await?;
            Ok(None)
        }
        HomeAction::Vocabulary => run_vocabulary_menu(&db).await,
        HomeAction::Sync => {
            anki::sync_to_anki(cfg, &db).await?;
            Ok(Some("Anki sync finished.".to_string()))
        }
        _ => Ok(None),
    };
    let _ = db.close().await;
    result
}

pub async fn run_home_loop() -> Result<()> {
    let mut cfg = AppConfig::load()?;
    let http_client = ai::build_http_client();
    let mut cursor = 0usize;
    let mut status_message: Option<String> = None;

    loop {
        let stats = if let Ok(db) = Database::open(&cfg.db_path).await {
            let s = collect_home_stats(&cfg, &db, &http_client, status_message.take()).await;
            let _ = db.close().await;
            s
        } else {
            HomeStats {
                version: env!("CARGO_PKG_VERSION").to_string(),
                status_message: status_message.take(),
                ..HomeStats::default()
            }
        };

        let (action, next_cursor) = run_home_hub(&stats, cursor)?;
        cursor = next_cursor;
        if action == HomeAction::Quit {
            return Ok(());
        }
        match dispatch_home_action(action, &mut cfg, &http_client).await {
            Ok(msg) => status_message = msg,
            Err(err) => status_message = Some(format!("Cancelled or error: {err:#}")),
        }
    }
}
