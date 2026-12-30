use std::path::PathBuf;
use std::sync::Arc;

use slint::ComponentHandle;

use crate::anki;
use crate::commands;
use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::DictionaryService;
use crate::gui::state::{SharedState, VIEW_MINE};
use crate::gui::{explore_ctrl, mining_ctrl};
use crate::miner::MiningEngine;
use crate::nlp::JapaneseTokenizer;
use crate::queue;
use crate::reports;
use crate::session::controller::SessionController;
use crate::srt::SubtitleSentence;
use crate::ui_types::MainWindow;

struct HomeSnapshot {
    anki_ok: bool,
    ai_label: String,
    known: usize,
    mined: usize,
    unsynced: usize,
    queue: usize,
    bundles: usize,
    reports: usize,
}

async fn fetch_home_snapshot(cfg: &AppConfig, http: &reqwest::Client) -> HomeSnapshot {
    let anki_ok = anki::anki_connected(http, &cfg.anki.connect_url).await;
    let queue_n = queue::read_queue(&queue::queue_file_path())
        .map(|v| v.len())
        .unwrap_or(0);
    let reports_n = reports::read_reports(&reports::reports_file_path())
        .map(|v| v.len())
        .unwrap_or(0);
    let (known, mined, unsynced, bundles) = match Database::open(&cfg.db_path).await {
        Ok(db) => {
            let (k, m, _) = db.word_counts().await.unwrap_or_default();
            let u = db.count_cards_pending_anki_sync().await.unwrap_or(0);
            let b = db.bundle_count().await.unwrap_or(0);
            cleanup_media_cache(cfg, &db).await;
            let _ = db.close().await;
            (k, m, u, b)
        }
        Err(_) => (0, 0, 0, 0),
    };
    let ai_label = if cfg.ai.enable_ai {
        cfg.ai
            .provider_chain_labels()
            .into_iter()
            .next()
            .unwrap_or_else(|| "AI off".to_string())
    } else {
        "AI off".to_string()
    };
    HomeSnapshot {
        anki_ok,
        ai_label,
        known,
        mined,
        unsynced,
        queue: queue_n,
        bundles,
        reports: reports_n,
    }
}

async fn cleanup_media_cache(cfg: &AppConfig, db: &Database) {
    if cfg.max_cached_cards == 0 {
        return;
    }
    if let Ok(protected) = db.get_unsynced_media_paths().await {
        let _ = crate::media::MediaExtractor::clean_old_media(
            &cfg.media_dir,
            cfg.max_cached_cards,
            &protected,
        );
    }
}

pub fn refresh_home_stats(ui: &MainWindow, state: &SharedState) {
    let weak = ui.as_weak();
    let (rt, cfg, http) = {
        let Ok(guard) = state.lock() else {
            return;
        };
        (
            guard.runtime.clone(),
            guard.cfg.clone(),
            Arc::clone(&guard.http),
        )
    };
    rt.spawn(async move {
        let snap = fetch_home_snapshot(&cfg, &http).await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(win) = weak.upgrade() else {
                return;
            };
            win.set_version_label(format!("v{}", env!("CARGO_PKG_VERSION")).into());
            win.set_ai_label(snap.ai_label.into());
            win.set_anki_connected(snap.anki_ok);
            win.set_known_count(snap.known as i32);
            win.set_mined_count(snap.mined as i32);
            win.set_unsynced_count(snap.unsynced as i32);
            win.set_queue_count(snap.queue as i32);
            win.set_bundle_count(snap.bundles as i32);
            win.set_reports_count(snap.reports as i32);
        });
    });
}

pub fn sync_anki_action(ui: &MainWindow, state: &SharedState) {
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(guard) = state.lock() else {
            return;
        };
        (guard.runtime.clone(), guard.cfg.clone())
    };
    ui.set_home_busy(true);
    ui.set_home_status("Syncing mined cards to Anki...".into());
    rt.spawn(async move {
        let msg = match Database::open(&cfg.db_path).await {
            Ok(db) => {
                let res = anki::sync_to_anki(&cfg, &db).await;
                let _ = db.close().await;
                match res {
                    Ok(()) => "Anki sync complete.".to_string(),
                    Err(e) => format!("Sync failed: {e}"),
                }
            }
            Err(e) => format!("Database error: {e}"),
        };
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_home_busy(false);
                win.set_home_status(msg.into());
                refresh_home_stats(&win, &st);
            }
        });
    });
}

pub fn check_update_action(ui: &MainWindow, state: &SharedState) {
    let weak = ui.as_weak();
    let (rt, http) = {
        let Ok(guard) = state.lock() else {
            return;
        };
        (guard.runtime.clone(), Arc::clone(&guard.http))
    };
    ui.set_home_status("Checking GitHub Releases...".into());
    ui.set_update_status("Checking GitHub Releases...".into());
    rt.spawn(async move {
        let url = "https://api.github.com/repos/Praveensenpai/kotonoha/releases/latest";
        let resp = http
            .get(url)
            .header(
                reqwest::header::USER_AGENT,
                format!("kotonoha/{}", env!("CARGO_PKG_VERSION")),
            )
            .send()
            .await;
        let msg = format_update_response(resp).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_home_status(msg.clone().into());
                win.set_update_status(msg.into());
            }
        });
    });
}

async fn format_update_response(resp: Result<reqwest::Response, reqwest::Error>) -> String {
    let r = match resp {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => return format!("Update check returned HTTP {}.", r.status()),
        Err(e) => return format!("Update check failed: {e}"),
    };
    match r.json::<serde_json::Value>().await {
        Ok(v) => {
            let tag = v
                .get("tag_name")
                .and_then(|s| s.as_str())
                .unwrap_or("unknown");
            let cur = format!("v{}", env!("CARGO_PKG_VERSION"));
            if tag == cur {
                format!("Up to date ({cur}).")
            } else {
                format!("Update available: {cur} -> {tag}. Run `kotonoha update` to install.")
            }
        }
        Err(e) => format!("Failed to parse release info: {e}"),
    }
}

pub fn load_inputs_for_mine(ui: &MainWindow, state: &SharedState, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    ui.set_active_view(VIEW_MINE);
    ui.set_mine_loading(true);
    ui.set_mine_has_card(false);
    ui.set_mine_notice("Loading subtitles, dictionary, and tokenizer...".into());

    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg, http) = {
        let Ok(guard) = state.lock() else {
            return;
        };
        (
            guard.runtime.clone(),
            guard.cfg.clone(),
            Arc::clone(&guard.http),
        )
    };
    rt.spawn(async move {
        let outcome = prepare_mining_session(&paths, &cfg, &http).await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(win) = weak.upgrade() else {
                return;
            };
            apply_mine_ready(&win, &st, outcome);
        });
    });
}

fn apply_mine_ready(
    win: &MainWindow,
    st: &SharedState,
    outcome: anyhow::Result<(Arc<JapaneseTokenizer>, SessionController)>,
) {
    match outcome {
        Ok((tok, ctrl)) => {
            let empty = ctrl.is_empty();
            if let Ok(mut guard) = st.lock() {
                guard.tokenizer = Some(tok);
                guard.active_identity = None;
                guard.session = Some(ctrl);
            }
            if empty {
                win.set_mine_loading(false);
                win.set_mine_has_card(false);
                win.set_mine_notice("No i+1 candidates found in selected file(s).".into());
            } else {
                mining_ctrl::load_active_card(win, st);
            }
        }
        Err(err) => {
            win.set_mine_loading(false);
            win.set_mine_has_card(false);
            win.set_mine_notice(format!("Error: {err}").into());
        }
    }
}

pub async fn collect_paired_cues(
    paths: &[PathBuf],
) -> anyhow::Result<Vec<(PathBuf, Vec<SubtitleSentence>)>> {
    let inputs = paths.to_vec();
    tokio::task::spawn_blocking(move || {
        let mut loaded = Vec::new();
        let mut last_error = None;
        for input in inputs {
            match load_cues(&input) {
                Ok(cues) => loaded.push((input, cues)),
                Err(err) => last_error = Some(err),
            }
        }
        if loaded.is_empty() {
            return Err(last_error
                .unwrap_or_else(|| anyhow::anyhow!("Select an episode or subtitle file.")));
        }
        Ok(loaded)
    })
    .await?
}

fn load_cues(input: &std::path::Path) -> anyhow::Result<Vec<SubtitleSentence>> {
    let (sub, vid) = commands::find_paired_media(input)?;
    let mut parsed = crate::srt::parse_subtitle(&sub)?;
    anyhow::ensure!(
        !parsed.is_empty(),
        "No dialogue found in {}. Check the subtitle format.",
        sub.display()
    );
    for cue in &mut parsed {
        cue.video_path = Some(vid.clone());
    }
    Ok(parsed)
}

async fn prefetch_first_batch_ai(
    ctrl: &mut SessionController,
    cfg: &AppConfig,
    db: &Database,
    http: &Arc<reqwest::Client>,
) {
    let primary: Vec<_> = ctrl
        .groups
        .iter()
        .take(cfg.default_card_limit.max(1))
        .map(|g| g.primary_candidate().clone())
        .collect();
    if primary.is_empty() {
        return;
    }
    let mut cfg_mut = cfg.clone();
    let _ = db
        .clean_expired_ai_cache(cfg_mut.ai.ai_cache_ttl_minutes)
        .await;
    let prep = crate::session::ai_batch::prepare_ai_batch(&primary, &cfg_mut, db, http).await;
    let crate::session::ai_batch::AiCollectOutcome::Ready(ai_map) =
        crate::session::ai_batch::collect_ai_results(prep, &primary, &mut cfg_mut, db).await;
    ctrl.set_ai_results(ai_map);
}

async fn prepare_mining_session(
    paths: &[PathBuf],
    cfg: &AppConfig,
    http: &Arc<reqwest::Client>,
) -> anyhow::Result<(Arc<JapaneseTokenizer>, SessionController)> {
    let mut loaded = collect_paired_cues(paths).await?;
    let mut db = Database::open(&cfg.db_path).await?;
    let _ = DictionaryService::ensure_offline_dictionaries_ready(http, &mut db).await;
    crate::preparation::open_batch(&mut loaded, http, &cfg.preparation).await;
    let sentences: Vec<_> = loaded.into_iter().flat_map(|(_, cues)| cues).collect();
    let user_dict = crate::session::resolve_show_user_dict(http, &sentences).await;
    let tok = Arc::new(
        crate::session::prepare_session_tokenizer(&db, &sentences, user_dict.as_deref()).await?,
    );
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
    let mut ctrl = SessionController::new(if i1.is_empty() { single } else { i1 }, &db).await;
    prefetch_first_batch_ai(&mut ctrl, cfg, &db, http).await;
    let _ = db.close().await;
    Ok((tok, ctrl))
}

pub fn load_inputs_for_explore(ui: &MainWindow, state: &SharedState, paths: Vec<PathBuf>) {
    explore_ctrl::start_explore(ui, state, paths);
}

#[cfg(test)]
mod tests {
    use super::collect_paired_cues;

    #[tokio::test]
    async fn failed_pairing_is_visible_and_valid_inputs_still_load() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let video = temp.path().join("Episode 24.mkv");
        std::fs::write(&video, [])?;
        let error = collect_paired_cues(std::slice::from_ref(&video))
            .await
            .expect_err("a missing subtitle must return its pairing error");
        assert!(error.to_string().contains("No matching Japanese subtitle"));
        let subtitle = video.with_extension("ja.srt");
        std::fs::write(&subtitle, "1\n00:00:01,000 --> 00:00:03,000\nおはよう\n")?;
        let loaded = collect_paired_cues(&[temp.path().join("Missing.mkv"), video.clone()]).await?;
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].1[0].video_path.as_ref(), Some(&video));
        Ok(())
    }
}
