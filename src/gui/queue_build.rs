use std::collections::HashSet;

use slint::{ModelRc, VecModel};

use crate::format::format_timestamp;
use crate::gui::queue_ctrl::{visible_words, GuiQueueLine, GuiQueueWord};
use crate::gui::state::{QueueState, SharedState};
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;
use crate::ui_types::{MainWindow, QueueEntryRow, QueueLineRow, QueueWordChip};

pub fn compute_offset_label(s: &SubtitleSentence, ts_ms: u64) -> String {
    let offset_ms = if ts_ms >= s.start_ms && ts_ms <= s.end_ms {
        0
    } else if s.end_ms < ts_ms {
        s.end_ms as i64 - ts_ms as i64
    } else {
        s.start_ms as i64 - ts_ms as i64
    };
    if offset_ms == 0 {
        return "NOW".to_string();
    }
    let sign = if offset_ms < 0 { "-" } else { "+" };
    let abs = offset_ms.unsigned_abs();
    format!("{sign}{}.{}s", abs / 1000, (abs % 1000) / 100)
}

fn build_line_words(
    s: &SubtitleSentence,
    tok: Option<&JapaneseTokenizer>,
    filters: (&HashSet<String>, &HashSet<String>, &HashSet<String>),
) -> Vec<GuiQueueWord> {
    let Some(tokenizer) = tok else {
        return Vec::new();
    };
    let (known, ignored, mined) = filters;
    let mut words = Vec::new();
    let mut seen = HashSet::new();
    for t in tokenizer.tokenize_cue(s).unwrap_or_default() {
        let lemma = t.dictionary_form.trim();
        if lemma.is_empty() || !seen.insert(lemma.to_string()) {
            continue;
        }
        let status = if mined.contains(lemma) {
            "[M]"
        } else if ignored.contains(lemma) {
            "[I]"
        } else if known.contains(lemma) {
            "[K]"
        } else {
            "[U]"
        };
        words.push(GuiQueueWord {
            surface: t.surface,
            lemma: lemma.to_string(),
            reading: t.reading,
            is_content: t.is_content_word,
            status,
        });
    }
    words
}

pub fn rebuild_lines_locked(
    q: &mut QueueState,
    tok: Option<&JapaneseTokenizer>,
    known: &HashSet<String>,
    ignored: &HashSet<String>,
) {
    q.lines.clear();
    let Some(entry) = q.entries.get(q.entry_idx) else {
        return;
    };
    let Some(subs) = q.subs_by_video.get(&entry.video_path) else {
        return;
    };
    let low = entry.timestamp_ms.saturating_sub(q.window_ms);
    let high = entry.timestamp_ms.saturating_add(q.window_ms);
    for (sub_index, s) in subs.iter().enumerate() {
        if s.end_ms < low || s.start_ms > high {
            continue;
        }
        let words = build_line_words(s, tok, (known, ignored, &q.mined_words));
        q.lines.push(GuiQueueLine {
            sub_index,
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            offset_label: compute_offset_label(s, entry.timestamp_ms),
            text: s.text.clone(),
            words,
        });
    }
    if let Some(pos) = q.lines.iter().position(|l| l.offset_label == "NOW") {
        q.line_idx = pos;
    }
}

pub fn sync_ui(ui: &MainWindow, state: &SharedState) {
    let Ok(g) = state.lock() else {
        return;
    };
    let q = &g.queue;
    ui.set_queue_has_entries(!q.entries.is_empty());
    ui.set_queue_count(q.entries.len() as i32);
    ui.set_queue_window_secs((q.window_ms / 1000) as f32);
    ui.set_queue_all_tokens(q.show_all_tokens);
    let entry_rows: Vec<QueueEntryRow> = q
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| QueueEntryRow {
            title: crate::media::extract_clean_show_context(&e.video_path).into(),
            timestamp: format_timestamp(e.timestamp_ms).into(),
            selected: i == q.entry_idx,
        })
        .collect();
    ui.set_queue_entries(ModelRc::new(VecModel::from(entry_rows)));
    if let Some(e) = q.entries.get(q.entry_idx) {
        ui.set_queue_title(crate::media::extract_clean_show_context(&e.video_path).into());
        ui.set_queue_timestamp(format_timestamp(e.timestamp_ms).into());
    }
    let line_rows: Vec<QueueLineRow> = q
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| QueueLineRow {
            offset: l.offset_label.clone().into(),
            text: l.text.clone().into(),
            unknown_count: l.words.iter().filter(|w| w.status == "[U]").count() as i32,
            selected: i == q.line_idx,
        })
        .collect();
    ui.set_queue_lines(ModelRc::new(VecModel::from(line_rows)));
    apply_word_chips(ui, q);
}

fn apply_word_chips(ui: &MainWindow, q: &QueueState) {
    let mut selected_word = String::new();
    let chips: Vec<QueueWordChip> = q
        .lines
        .get(q.line_idx)
        .map(|l| {
            let vis = visible_words(l, q.show_all_tokens);
            let safe_idx = q.word_idx.min(vis.len().saturating_sub(1));
            if let Some(w) = vis.get(safe_idx) {
                selected_word = w.lemma.clone();
            }
            vis.into_iter()
                .enumerate()
                .map(|(i, w)| QueueWordChip {
                    surface: w.surface.clone().into(),
                    lemma: w.lemma.clone().into(),
                    reading: w.reading.clone().into(),
                    status_tag: w.status.into(),
                    selected: i == safe_idx,
                })
                .collect()
        })
        .unwrap_or_default();
    ui.set_queue_words(ModelRc::new(VecModel::from(chips)));
    ui.set_queue_selected_word(selected_word.into());
}
