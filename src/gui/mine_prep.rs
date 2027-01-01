use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use slint::Weak;
use tokio::sync::oneshot;

use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::DictionaryService;
use crate::gui::progress::{file_list_summary, plural, ProgressTarget, StepTracker};
use crate::gui::state::SharedState;
use crate::miner::MiningEngine;
use crate::nlp::JapaneseTokenizer;
use crate::preparation::{open_batch_with_hooks, ReviewHooks, ReviewPromptInfo};
use crate::session::controller::SessionController;
use crate::ui_types::MainWindow;

const MINE_STEPS: [&str; 7] = [
    "Subtitles",
    "Dictionary",
    "Subtitle review",
    "Character dict",
    "Tokenizer",
    "Candidate scan",
    "AI prefetch",
];

fn build_review_hooks(
    weak: &Weak<MainWindow>,
    state: &SharedState,
    tracker: &Arc<Mutex<StepTracker>>,
) -> ReviewHooks {
    let choose_weak = weak.clone();
    let choose_state = Arc::clone(state);
    let status_tracker = Arc::clone(tracker);
    ReviewHooks {
        choose: Box::new(move |info: ReviewPromptInfo| {
            let (tx, rx) = oneshot::channel();
            if let Ok(mut g) = choose_state.lock() {
                if let Some(prev) = g.review_sender.replace(tx) {
                    let _ = prev.send(None);
                }
            }
            let detail = format!(
                "{} · {} unreviewed line(s)",
                info.title, info.unreviewed_lines
            );
            let warning = info.codex_warning.unwrap_or_default();
            let _ = choose_weak.upgrade_in_event_loop(move |win| {
                win.set_review_modal_title(detail.into());
                win.set_review_modal_warning(warning.into());
                win.set_review_agy_available(info.agy_available);
                win.set_review_codex_available(info.codex_available);
                win.set_review_modal_open(true);
            });
            rx
        }),
        on_status: Arc::new(move |msg: &str, frac: f32| {
            if let Ok(mut t) = status_tracker.lock() {
                t.update_step_progress(2, msg, frac);
            }
        }),
    }
}

async fn prefetch_first_batch_ai(
    ctrl: &mut SessionController,
    cfg: &AppConfig,
    db: &Database,
    http: &Arc<reqwest::Client>,
    tracker: &Arc<Mutex<StepTracker>>,
) {
    if !cfg.ai.enable_ai {
        if let Ok(mut t) = tracker.lock() {
            t.done(6, "disabled");
        }
        return;
    }
    let limit = cfg.default_card_limit.max(1);
    let primary: Vec<_> = ctrl
        .groups
        .iter()
        .take(limit)
        .map(|g| g.primary_candidate().clone())
        .collect();
    if primary.is_empty() {
        if let Ok(mut t) = tracker.lock() {
            t.done(6, "no cards");
        }
        return;
    }
    let provider = cfg.ai.primary_provider_label();
    if let Ok(mut t) = tracker.lock() {
        t.activate(
            6,
            format!(
                "checking cache for {} ({provider})",
                plural(primary.len(), "card")
            ),
        );
    }
    let mut cfg_mut = cfg.clone();
    let _ = db
        .clean_expired_ai_cache(cfg_mut.ai.ai_cache_ttl_minutes)
        .await;
    let prep = crate::session::ai_batch::prepare_ai_batch(&primary, &cfg_mut, db, http).await;
    let cached = prep.cached_results.len();
    let uncached = primary.len().saturating_sub(cached);
    if uncached > 0 && prep.task_handle.is_some() {
        if let Ok(mut t) = tracker.lock() {
            t.update_detail(
                6,
                format!("{cached} cached · fetching {uncached} via {provider}"),
            );
        }
    }
    let crate::session::ai_batch::AiCollectOutcome::Ready(ai_map) =
        crate::session::ai_batch::collect_ai_results_with_progress(
            prep,
            &primary,
            &mut cfg_mut,
            db,
            |msg| {
                if let Ok(mut t) = tracker.lock() {
                    t.update_detail(6, msg);
                }
            },
        )
        .await;
    let final_msg = if !ai_map.is_empty() {
        format!("{} ready", plural(ai_map.len(), "card"))
    } else if !cfg.ai.has_valid_api_key() {
        "no provider configured".to_string()
    } else {
        "offline dict fallback".to_string()
    };
    ctrl.set_ai_results(ai_map);
    if let Ok(mut t) = tracker.lock() {
        t.done(6, final_msg);
    }
}

fn with_tracker(tracker: &Arc<Mutex<StepTracker>>, f: impl FnOnce(&mut StepTracker)) {
    if let Ok(mut t) = tracker.lock() {
        f(&mut t);
    }
}

pub async fn prepare_mining_session(
    paths: &[PathBuf],
    cfg: &AppConfig,
    http: &Arc<reqwest::Client>,
    weak: &Weak<MainWindow>,
    state: &SharedState,
) -> anyhow::Result<(Arc<JapaneseTokenizer>, SessionController)> {
    let label = file_list_summary(paths);
    let tracker = Arc::new(Mutex::new(StepTracker::new(
        weak.clone(),
        ProgressTarget::Mine,
        format!("Preparing {label}"),
        &MINE_STEPS,
    )));

    with_tracker(&tracker, |t| {
        t.activate(0, format!("pairing {}", plural(paths.len(), "file")));
    });
    let mut loaded = match super::home_ctrl::collect_paired_cues(paths).await {
        Ok(items) => items,
        Err(err) => {
            with_tracker(&tracker, |t| t.fail(0, err.to_string()));
            return Err(err);
        }
    };
    let ep_count = loaded.len();
    let cue_count: usize = loaded.iter().map(|(_, cues)| cues.len()).sum();
    with_tracker(&tracker, |t| {
        t.done(
            0,
            format!(
                "{} · {}",
                plural(ep_count, "file"),
                plural(cue_count, "line")
            ),
        );
        t.activate(1, "opening database & checking offline index");
    });

    let mut db = match Database::open(&cfg.db_path).await {
        Ok(db) => db,
        Err(err) => {
            with_tracker(&tracker, |t| t.fail(1, err.to_string()));
            return Err(err);
        }
    };
    let _ =
        DictionaryService::ensure_offline_dictionaries_ready_with_progress(http, &mut db, |msg| {
            with_tracker(&tracker, |t| t.update_detail(1, msg));
        })
        .await;
    with_tracker(&tracker, |t| {
        t.done(1, "offline JMdict ready");
        t.activate(2, "checking subtitle review cache");
    });

    let hooks = build_review_hooks(weak, state, &tracker);
    let review_summary = open_batch_with_hooks(&mut loaded, http, &cfg.preparation, &hooks).await;
    with_tracker(&tracker, |t| {
        t.done(2, review_summary);
        t.activate(3, "checking show character dictionary");
    });

    let sentences: Vec<_> = loaded.into_iter().flat_map(|(_, cues)| cues).collect();
    let user_dict = crate::session::resolve_show_user_dict(http, &sentences).await;
    with_tracker(&tracker, |t| {
        t.done(
            3,
            if user_dict.is_some() {
                "loaded show dict"
            } else {
                "standard Sudachi"
            },
        );
        t.activate(
            4,
            format!("loading Sudachi for {}", plural(sentences.len(), "line")),
        );
    });

    let tok = match crate::session::prepare_session_tokenizer(&db, &sentences, user_dict.as_deref())
        .await
    {
        Ok(tok) => Arc::new(tok),
        Err(err) => {
            with_tracker(&tracker, |t| t.fail(4, err.to_string()));
            return Err(err);
        }
    };
    with_tracker(&tracker, |t| {
        t.done(4, "tokenizer ready");
        t.activate(
            5,
            format!("scanning {} for i+1 words", plural(sentences.len(), "line")),
        );
    });

    let tokenized: Vec<_> = sentences
        .iter()
        .map(|s| tok.tokenize_cue(s).unwrap_or_default())
        .collect();
    let (known, ignored) = (
        db.get_known_words().await.unwrap_or_default(),
        db.get_ignored_words().await.unwrap_or_default(),
    );
    let (i1, single) = MiningEngine::find_candidate_groups_from_tokens(
        &sentences,
        &tokenized,
        &known,
        &ignored,
        cfg.mining.effective_max_alternatives(),
    );
    let using_fallback = i1.is_empty();
    let groups = if using_fallback { single } else { i1 };
    let scan_summary = if groups.is_empty() {
        "0 candidates".to_string()
    } else if using_fallback {
        format!("{} (fallback)", plural(groups.len(), "group"))
    } else {
        format!("{} i+1 ({} known)", groups.len(), known.len())
    };
    with_tracker(&tracker, |t| t.done(5, scan_summary));

    let mut ctrl = SessionController::new(groups, &db).await;
    prefetch_first_batch_ai(&mut ctrl, cfg, &db, http, &tracker).await;
    let _ = db.close().await;
    Ok((tok, ctrl))
}
