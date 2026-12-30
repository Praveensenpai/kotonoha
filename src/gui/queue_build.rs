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
    q.line_idx = 0;
    q.word_idx = 0;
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

fn entry_issue_tag(entry: &crate::queue::QueueEntry, q: &QueueState) -> &'static str {
    q.issues.get(&entry.video_path).copied().unwrap_or_default()
}

fn empty_state_copy(q: &QueueState) -> (&'static str, String, String, String) {
    let Some(entry) = q.entries.get(q.entry_idx) else {
        return ("", String::new(), String::new(), String::new());
    };
    if !q.lines.is_empty() {
        let hint = if q.show_all_tokens {
            "No tokens found on this line.".to_string()
        } else {
            "No content words on this line. Switch to All Tokens to inspect particles.".to_string()
        };
        return ("", String::new(), String::new(), hint);
    }
    let issue = entry_issue_tag(entry, q);
    if issue == "Video missing" {
        let body = format!(
            "This queued video was moved or deleted:\n{}",
            entry.video_path.display()
        );
        return (
            "missing-video",
            "Video file not found".to_string(),
            body,
            "Restore the video or remove this entry.".to_string(),
        );
    }
    if issue == "Unreadable subs" {
        return (
            "missing-subs",
            "Could not read subtitles".into(),
            "The subtitle file is empty or could not be parsed. Check its format and refresh."
                .into(),
            "Replace the subtitle file and refresh.".into(),
        );
    }
    if issue == "No subs" {
        let body = format!(
            "Place a matching .ja.srt or .srt file next to the video, then refresh:\n{}",
            entry.video_path.display()
        );
        return (
            "missing-subs",
            "No subtitle file found".to_string(),
            body,
            "Add matching subtitles and refresh.".to_string(),
        );
    }
    let secs = q.window_ms / 1000;
    let ts = format_timestamp(entry.timestamp_ms);
    (
        "empty-window",
        format!("No dialogue within ±{secs}s"),
        format!("Widen the time window slider above to search further around {ts}."),
        "Adjust the window slider to load nearby lines.".to_string(),
    )
}

pub fn sync_ui(ui: &MainWindow, state: &SharedState) {
    let Ok(g) = state.lock() else {
        return;
    };
    let q = &g.queue;
    ui.set_queue_has_entries(!q.entries.is_empty());
    ui.set_queue_active_index(q.entry_idx as i32);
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
            issue: entry_issue_tag(e, q).into(),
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
    let (empty_kind, empty_title, empty_body, words_hint) = empty_state_copy(q);
    ui.set_queue_empty_kind(empty_kind.into());
    ui.set_queue_empty_title(empty_title.into());
    ui.set_queue_empty_body(empty_body.into());
    if g.tokenizer.is_none() && !q.lines.is_empty() {
        ui.set_queue_words_hint("Tokenizer unavailable. Check Setup Doctor.".into());
    } else {
        ui.set_queue_words_hint(words_hint.into());
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_missing_media_bad_subtitles_and_silent_windows() {
        let video_path = std::path::PathBuf::from("Episode 24.mkv");
        let mut queue = QueueState::default();
        queue.entries.push(crate::queue::QueueEntry {
            video_path: video_path.clone(),
            timestamp_ms: 667000,
        });
        assert_eq!(empty_state_copy(&queue).1, "No dialogue within ±10s");
        for (issue, title) in [
            ("Video missing", "Video file not found"),
            ("No subs", "No subtitle file found"),
            ("Unreadable subs", "Could not read subtitles"),
        ] {
            queue.issues.insert(video_path.clone(), issue);
            assert_eq!(empty_state_copy(&queue).1, title);
        }
    }
}
