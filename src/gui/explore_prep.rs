use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use slint::Weak;

use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::DictionaryService;
use crate::gui::explore_item::{build_explore_lines, filter_lines};
use crate::gui::progress::{file_list_summary, plural, ProgressTarget, StepTracker};
use crate::gui::state::ExploreState;
use crate::nlp::JapaneseTokenizer;
use crate::ui_types::MainWindow;

pub const EXPLORE_STEPS: [&str; 4] = ["Subtitles", "Dictionary", "Tokenizer", "Difficulty index"];

pub async fn prepare_explore(
    paths: &[PathBuf],
    cfg: &AppConfig,
    http: &Arc<reqwest::Client>,
    weak: &Weak<MainWindow>,
) -> anyhow::Result<(Arc<JapaneseTokenizer>, ExploreState)> {
    let mut tracker = StepTracker::new(
        weak.clone(),
        ProgressTarget::Explore,
        format!("Preparing {}", file_list_summary(paths)),
        &EXPLORE_STEPS,
    );
    let subs = load_subtitles(paths, &mut tracker).await?;
    let mut db = Database::open(&cfg.db_path).await?;
    prepare_dictionary(http, &mut db, &mut tracker).await;
    let (tok, known, ignored) = load_tokenizer_and_words(&mut db, &subs, &mut tracker).await?;
    let _ = db.close().await;
    build_state(subs, tok, known, ignored, &mut tracker).await
}

async fn load_subtitles(
    paths: &[PathBuf],
    tracker: &mut StepTracker,
) -> anyhow::Result<Vec<crate::srt::SubtitleSentence>> {
    tracker.activate(0, format!("pairing {}", plural(paths.len(), "file")));
    let loaded = match super::home_ctrl::collect_paired_cues(paths).await {
        Ok(items) => items,
        Err(err) => {
            tracker.fail(0, err.to_string());
            return Err(err);
        }
    };
    let ep_count = loaded.len();
    let subs: Vec<_> = loaded.into_iter().flat_map(|(_, cues)| cues).collect();
    tracker.done(
        0,
        format!(
            "{} · {}",
            plural(ep_count, "file"),
            plural(subs.len(), "line")
        ),
    );
    Ok(subs)
}

async fn prepare_dictionary(
    http: &Arc<reqwest::Client>,
    db: &mut Database,
    tracker: &mut StepTracker,
) {
    tracker.activate(1, "checking offline dictionary index");
    let _ = DictionaryService::ensure_offline_dictionaries_ready_with_progress(http, db, |msg| {
        tracker.update_detail(1, msg)
    })
    .await;
    tracker.done(1, "offline JMdict ready");
}

async fn load_tokenizer_and_words(
    db: &mut Database,
    subs: &[crate::srt::SubtitleSentence],
    tracker: &mut StepTracker,
) -> anyhow::Result<(
    Arc<JapaneseTokenizer>,
    std::collections::HashSet<String>,
    std::collections::HashSet<String>,
)> {
    tracker.activate(
        2,
        format!("loading Sudachi for {}", plural(subs.len(), "line")),
    );
    let tok = Arc::new(crate::session::prepare_session_tokenizer(db, subs, None).await?);
    let known = db.get_known_words().await.unwrap_or_default();
    let ignored = db.get_ignored_words().await.unwrap_or_default();
    tracker.done(2, format!("{} known words", known.len()));
    Ok((tok, known, ignored))
}

async fn build_state(
    subs: Vec<crate::srt::SubtitleSentence>,
    tok: Arc<JapaneseTokenizer>,
    known: std::collections::HashSet<String>,
    ignored: std::collections::HashSet<String>,
    tracker: &mut StepTracker,
) -> anyhow::Result<(Arc<JapaneseTokenizer>, ExploreState)> {
    tracker.activate(
        3,
        format!("ranking {} by difficulty", plural(subs.len(), "line")),
    );
    let tokenizer = Arc::clone(&tok);
    let (sentences, subs, known, ignored) = tokio::task::spawn_blocking(move || {
        let lines = build_explore_lines(&subs, &tokenizer, &known, &ignored);
        (lines, subs, known, ignored)
    })
    .await?;
    let i1_count = sentences.iter().filter(|l| l.tier_rank() == 1).count();
    tracker.done(3, format!("{} lines · {i1_count} i+1", sentences.len()));
    let visible_indices = filter_lines(&sentences, 0, "");
    let video_path = subs.iter().find_map(|s| s.video_path.clone());
    Ok((
        tok,
        ExploreState {
            sentences,
            visible_indices,
            selected_row: 0,
            filter: 0,
            sort_timeline: false,
            search: String::new(),
            queued_cards: HashMap::new(),
            video_path,
            all_subs: subs,
            dict_cache: HashMap::new(),
            known,
            ignored,
        },
    ))
}
