use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use slint::ComponentHandle;

use crate::commands;
use crate::db::Database;
use crate::gui::mining_media::start_single_word_session;
use crate::gui::queue_build::{rebuild_lines_locked, sync_ui};
use crate::gui::state::{SharedState, VIEW_QUEUE};
use crate::miner::{context, BuildCandidateParams, MiningEngine};
use crate::nlp::JapaneseTokenizer;
use crate::queue::{self, QueueEntry};
use crate::srt::{self, SubtitleSentence};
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

async fn load_queue_payload(
    cfg: &crate::config::AppConfig,
) -> (
    Vec<QueueEntry>,
    HashMap<PathBuf, Vec<SubtitleSentence>>,
    Option<Arc<JapaneseTokenizer>>,
    HashSet<String>,
    HashSet<String>,
) {
    let entries = queue::read_queue(&queue::queue_file_path()).unwrap_or_default();
    let mut subs_map = HashMap::new();
    for entry in &entries {
        if subs_map.contains_key(&entry.video_path) {
            continue;
        }
        if let Some(sub_p) = commands::find_paired_subtitle_for_video(&entry.video_path) {
            if let Ok(parsed) = srt::parse_subtitle(&sub_p) {
                subs_map.insert(entry.video_path.clone(), parsed);
            }
        }
    }
    let tok = if entries.is_empty() {
        None
    } else {
        tokio::task::spawn_blocking(|| JapaneseTokenizer::new().ok().map(Arc::new))
            .await
            .ok()
            .flatten()
    };
    let (known, ignored) = fetch_word_sets(cfg).await;
    (entries, subs_map, tok, known, ignored)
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

pub fn refresh_queue(ui: &MainWindow, state: &SharedState) {
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    ui.set_queue_status("Loading MPV queue...".into());
    rt.spawn(async move {
        let (entries, subs_map, tok, known, ignored) = load_queue_payload(&cfg).await;
        if let Ok(mut g) = st.lock() {
            if let Some(t) = tok {
                g.tokenizer = Some(t);
            }
            g.queue.entries = entries;
            g.queue.subs_by_video = subs_map;
            g.queue.entry_idx = g
                .queue
                .entry_idx
                .min(g.queue.entries.len().saturating_sub(1));
            let active_tok = g.tokenizer.clone();
            rebuild_lines_locked(&mut g.queue, active_tok.as_deref(), &known, &ignored);
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_queue_status(String::new().into());
                sync_ui(&win, &st);
            }
        });
    });
}

pub fn select_entry(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx >= 0 {
        reload_current_window(ui, state, Some(idx as usize), None);
    }
}

pub fn window_changed(ui: &MainWindow, state: &SharedState, secs: f32) {
    let ms = (secs.round() as u64).clamp(5, 60) * 1000;
    reload_current_window(ui, state, None, Some(ms));
}

fn reload_current_window(
    ui: &MainWindow,
    state: &SharedState,
    entry_idx: Option<usize>,
    window_ms: Option<u64>,
) {
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    rt.spawn(async move {
        let (known, ignored) = fetch_word_sets(&cfg).await;
        if let Ok(mut g) = st.lock() {
            if let Some(ei) = entry_idx {
                g.queue.entry_idx = ei.min(g.queue.entries.len().saturating_sub(1));
                g.queue.line_idx = 0;
                g.queue.word_idx = 0;
            }
            if let Some(w) = window_ms {
                g.queue.window_ms = w;
            }
            let tok = g.tokenizer.clone();
            rebuild_lines_locked(&mut g.queue, tok.as_deref(), &known, &ignored);
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                sync_ui(&win, &st);
            }
        });
    });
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
        g.queue.entries.remove(i);
        persist_queue_file(&g.queue.entries);
        g.queue.entry_idx = g
            .queue
            .entry_idx
            .min(g.queue.entries.len().saturating_sub(1));
        true
    };
    if removed {
        reload_current_window(ui, state, None, None);
    }
}

fn persist_queue_file(entries: &[QueueEntry]) {
    let mut out = String::new();
    for item in entries {
        if let Ok(line) = serde_json::to_string(item) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    let _ = std::fs::write(queue::queue_file_path(), out);
}

pub fn select_line(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    if let Ok(mut g) = state.lock() {
        g.queue.line_idx = (idx as usize).min(g.queue.lines.len().saturating_sub(1));
        g.queue.word_idx = 0;
    }
    sync_ui(ui, state);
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

pub fn preview_line(state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    let Ok(mut g) = state.lock() else {
        return;
    };
    let seg = g.queue.entries.get(g.queue.entry_idx).and_then(|entry| {
        let line = g.queue.lines.get(idx as usize)?;
        Some((entry.video_path.clone(), line.start_ms, line.end_ms))
    });
    if let Some((vid, s, e)) = seg {
        g.audio.play_segment(&vid, s, e);
    }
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
