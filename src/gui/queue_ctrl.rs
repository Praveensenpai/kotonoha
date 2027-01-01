use std::collections::HashSet;
use std::sync::Arc;

use slint::ComponentHandle;

use super::state::QueueState;
use crate::commands;
use crate::db::Database;
use crate::gui::mining_media::start_single_word_session;
use crate::gui::progress::{plural, ProgressTarget, StepTracker};
use crate::gui::queue_build::{rebuild_lines_locked, sync_ui};
use crate::gui::state::{SharedState, VIEW_QUEUE};
use crate::miner::{context, BuildCandidateParams, MiningEngine};
use crate::nlp::JapaneseTokenizer;
use crate::queue::{self, QueueEntry};
use crate::srt;
use crate::ui_types::MainWindow;

#[derive(Debug, Clone)]
pub struct GuiQueueWord {
    pub surface: String,
    pub lemma: String,
    pub reading: String,
    pub is_content: bool,
    pub status: &'static str,
}

#[derive(Debug, Clone)]
pub struct GuiQueueLine {
    pub sub_index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub offset_label: String,
    pub text: String,
    pub words: Vec<GuiQueueWord>,
}

fn read_subtitles(q: &mut QueueState) -> anyhow::Result<()> {
    q.entries = queue::read_queue(&queue::queue_file_path())?;
    q.subs_by_video.clear();
    q.issues.clear();
    for entry in &q.entries {
        let video = &entry.video_path;
        if q.subs_by_video.contains_key(video) || q.issues.contains_key(video) {
            continue;
        }
        if !video.is_file() {
            q.issues.insert(video.clone(), "Video missing");
            continue;
        }
        let Some(sub) = commands::find_paired_subtitle_for_video(video) else {
            q.issues.insert(video.clone(), "No subs");
            continue;
        };
        match srt::parse_subtitle(&sub) {
            Ok(lines) if !lines.is_empty() => {
                q.subs_by_video.insert(video.clone(), Arc::new(lines));
            }
            _ => {
                q.issues.insert(video.clone(), "Unreadable subs");
            }
        }
    }
    Ok(())
}

async fn fetch_word_sets(cfg: &crate::config::AppConfig) -> (HashSet<String>, HashSet<String>) {
    let Ok(db) = Database::open(&cfg.db_path).await else {
        return (HashSet::new(), HashSet::new());
    };
    let k = db.get_known_words().await.unwrap_or_default();
    let ig = db.get_ignored_words().await.unwrap_or_default();
    let _ = db.close().await;
    (k, ig)
}

#[derive(Clone, Copy, PartialEq)]
enum WindowChange {
    Refresh,
    Select,
    Rebuild,
}

pub fn refresh_queue(ui: &MainWindow, state: &SharedState) {
    load_window(ui, state, WindowChange::Refresh, |_| {});
}

pub fn select_entry(ui: &MainWindow, state: &SharedState, idx: i32) {
    if let Ok(index) = usize::try_from(idx) {
        load_window(ui, state, WindowChange::Select, |q| q.entry_idx = index);
    }
}

pub fn window_changed(ui: &MainWindow, state: &SharedState, secs: f32) {
    let ms = (secs.round() as u64).clamp(5, 60) * 1000;
    load_window(ui, state, WindowChange::Rebuild, |q| q.window_ms = ms);
}

const QUEUE_STEPS: [&str; 3] = ["Queue & subtitles", "Tokenizer", "Dialogue window"];

fn load_window(
    ui: &MainWindow,
    state: &SharedState,
    change: WindowChange,
    update: impl FnOnce(&mut QueueState),
) {
    super::audio::stop(ui, state);
    let (rt, cfg, mut q, tok) = {
        let Ok(mut g) = state.lock() else {
            return;
        };
        update(&mut g.queue);
        g.queue.request = Arc::new(());
        g.queue.lines.clear();
        (
            g.runtime.clone(),
            g.cfg.clone(),
            g.queue.clone(),
            g.tokenizer.clone(),
        )
    };
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let request = Arc::clone(&q.request);
    let title = match change {
        WindowChange::Refresh => "Refreshing MPV queue",
        WindowChange::Select => "Loading queued moment",
        WindowChange::Rebuild => "Updating dialogue window",
    };
    ui.set_queue_loading(true);
    ui.set_queue_load_title(title.into());
    ui.set_queue_load_step("1/3".into());
    ui.set_queue_load_progress(0.0);
    ui.set_queue_load_steps(slint::ModelRc::new(slint::VecModel::from(Vec::<
        crate::ui_types::ProgressStep,
    >::new())));
    ui.set_queue_status("Reading queued moments and vocabulary...".into());
    let task_weak = weak.clone();
    rt.spawn(async move {
        let mut tracker = StepTracker::new(task_weak, ProgressTarget::Queue, title, &QUEUE_STEPS);
        tracker.activate(0, "reading queue & known vocabulary");
        let (known, ignored) = fetch_word_sets(&cfg).await;
        let result = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            if change == WindowChange::Refresh {
                tracker.update_detail(0, "scanning queued videos for subtitle files");
                read_subtitles(&mut q)?;
            }
            let issues = q.issues.len();
            let sub_msg = if issues > 0 {
                format!("{} · {issues} issue(s)", plural(q.entries.len(), "moment"))
            } else {
                format!(
                    "{} · {}",
                    plural(q.entries.len(), "moment"),
                    plural(q.subs_by_video.len(), "video")
                )
            };
            tracker.done(0, sub_msg);
            tracker.activate(
                1,
                if tok.is_some() {
                    "reusing loaded tokenizer"
                } else {
                    "initializing Sudachi tokenizer"
                },
            );
            let tok = tok.or_else(|| {
                if q.subs_by_video.is_empty() {
                    return None;
                }
                JapaneseTokenizer::new().ok().map(Arc::new)
            });
            tracker.done(
                1,
                if tok.is_some() {
                    "tokenizer ready"
                } else {
                    "skipped (no subtitles)"
                },
            );
            q.entry_idx = q.entry_idx.min(q.entries.len().saturating_sub(1));
            let secs = q.window_ms / 1000;
            tracker.activate(2, format!("tokenizing ±{secs}s window"));
            rebuild_lines_locked(&mut q, tok.as_deref(), &known, &ignored);
            tracker.done(2, plural(q.lines.len(), "line"));
            Ok((q, tok, change))
        })
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
        let _ = weak.upgrade_in_event_loop(move |win| apply_window(&win, &st, request, result));
    });
}

fn apply_window(
    win: &MainWindow,
    st: &SharedState,
    request: Arc<()>,
    result: anyhow::Result<(QueueState, Option<Arc<JapaneseTokenizer>>, WindowChange)>,
) {
    let Ok(mut g) = st.lock() else {
        return;
    };
    if !Arc::ptr_eq(&request, &g.queue.request) {
        return;
    }
    win.set_queue_loading(false);
    let mut play = false;
    match result {
        Ok((mut q, tok, change)) => {
            play = change != WindowChange::Rebuild;
            q.show_all_tokens = g.queue.show_all_tokens;
            g.queue = q;
            if tok.is_some() {
                g.tokenizer = tok;
            }
            win.set_queue_status("".into());
        }
        Err(e) => win.set_queue_status(format!("Could not load queue. {e}").into()),
    }
    drop(g);
    sync_ui(win, st);
    if play {
        super::audio::autoplay(win, st, VIEW_QUEUE);
    }
}

pub fn remove_entry(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    let removed = {
        let Ok(mut g) = state.lock() else {
            return;
        };
        let i = idx as usize;
        if i >= g.queue.entries.len() {
            return;
        }
        let mut remaining = g.queue.entries.clone();
        remaining.remove(i);
        if let Err(e) = persist_queue_file(&remaining) {
            ui.set_queue_status(format!("Could not remove moment. {e}").into());
            return;
        }
        g.queue.entries = remaining;
        if i < g.queue.entry_idx {
            g.queue.entry_idx -= 1;
        }
        g.queue.entry_idx = g
            .queue
            .entry_idx
            .min(g.queue.entries.len().saturating_sub(1));
        true
    };
    if removed {
        load_window(ui, state, WindowChange::Rebuild, |_| {});
    }
}

fn persist_queue_file(entries: &[QueueEntry]) -> anyhow::Result<()> {
    let mut out = String::new();
    for item in entries {
        if let Ok(line) = serde_json::to_string(item) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    let path = queue::queue_file_path();
    let tmp = tempfile::NamedTempFile::new_in(crate::config::default_data_dir())?;
    std::fs::write(tmp.path(), out)?;
    tmp.persist(path)?;
    Ok(())
}

pub fn select_line(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    if let Ok(mut g) = state.lock() {
        if g.queue.line_idx == idx as usize {
            return;
        }
        g.queue.line_idx = (idx as usize).min(g.queue.lines.len().saturating_sub(1));
        g.queue.word_idx = 0;
    }
    sync_ui(ui, state);
    super::audio::autoplay(ui, state, VIEW_QUEUE);
}

pub fn select_word(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    if let Ok(mut g) = state.lock() {
        g.queue.word_idx = idx as usize;
    }
    sync_ui(ui, state);
}

pub fn toggle_all_tokens(ui: &MainWindow, state: &SharedState) {
    if let Ok(mut g) = state.lock() {
        g.queue.show_all_tokens = !g.queue.show_all_tokens;
        g.queue.word_idx = 0;
    }
    sync_ui(ui, state);
}

pub fn preview_line(ui: &MainWindow, state: &SharedState, idx: i32) {
    let seg = state.lock().ok().and_then(|g| {
        let entry = g.queue.entries.get(g.queue.entry_idx)?;
        let line = g.queue.lines.get(idx as usize)?;
        Some((entry.video_path.clone(), line.start_ms, line.end_ms))
    });
    super::audio::cue(ui, state, super::audio::Source::Queue(idx), seg);
}

pub fn mine_selected_word(ui: &MainWindow, state: &SharedState) {
    let cand_opt = state.lock().ok().and_then(|mut g| {
        let tok = g.tokenizer.clone()?;
        let entry = g.queue.entries.get(g.queue.entry_idx)?;
        let subs = g.queue.subs_by_video.get(&entry.video_path)?;
        let line = g.queue.lines.get(g.queue.line_idx)?;
        let words = visible_words(line, g.queue.show_all_tokens);
        let word = words.get(g.queue.word_idx)?.lemma.clone();
        let mut sentence = subs.get(line.sub_index)?.clone();
        sentence.video_path = Some(entry.video_path.clone());
        let tokens = tok.tokenize_cue(&sentence).unwrap_or_default();
        let (before, after) = context::extract_dialogue_context(
            subs,
            line.sub_index,
            context::DEFAULT_MAX_CONTEXT_LINES,
            context::DEFAULT_MAX_CONTEXT_LINES,
            context::DEFAULT_MAX_DIALOGUE_GAP_MS,
        );
        let series_title = Some(crate::media::extract_clean_show_context(&entry.video_path));
        g.queue.mined_words.insert(word.clone());
        Some(MiningEngine::build_candidate(BuildCandidateParams {
            sentence: &sentence,
            target_word: &word,
            tokens: &tokens,
            known_words: &HashSet::new(),
            ignored_words: &HashSet::new(),
            before_context: before,
            after_context: after,
            series_title,
        }))
    });
    if let Some(cand) = cand_opt {
        start_single_word_session(ui, state, vec![cand]);
    } else {
        ui.set_active_view(VIEW_QUEUE);
        ui.set_queue_status("Select a subtitle line and word to mine.".into());
    }
}

pub fn visible_words(line: &GuiQueueLine, show_all: bool) -> Vec<&GuiQueueWord> {
    line.words
        .iter()
        .filter(|w| show_all || w.is_content)
        .collect()
}
