use std::collections::HashSet;

use crate::nlp::TokenInfo;
use crate::srt::SubtitleSentence;

use super::state::{QueueWord, WindowLine, WordFilterContext, WordStatus};

pub fn cue_offset_ms(start_ms: u64, end_ms: u64, ts_ms: u64) -> i64 {
    if ts_ms >= start_ms && ts_ms <= end_ms {
        0
    } else if end_ms < ts_ms {
        end_ms as i64 - ts_ms as i64
    } else {
        start_ms as i64 - ts_ms as i64
    }
}

pub fn format_offset(offset_ms: i64) -> String {
    if offset_ms == 0 {
        return "NOW".to_string();
    }
    let sign = if offset_ms < 0 { "-" } else { "+" };
    let abs = offset_ms.unsigned_abs();
    let secs = abs / 1000;
    let tenths = (abs % 1000) / 100;
    format!("{sign}{secs}.{tenths}s")
}

pub fn filter_window_lines(
    subs: &[SubtitleSentence],
    ts_ms: u64,
    window_ms: u64,
) -> Vec<WindowLine> {
    let low = ts_ms.saturating_sub(window_ms);
    let high = ts_ms.saturating_add(window_ms);
    subs.iter()
        .enumerate()
        .filter(|(_, s)| s.end_ms >= low && s.start_ms <= high)
        .map(|(sub_index, s)| WindowLine {
            sub_index,
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            offset_ms: cue_offset_ms(s.start_ms, s.end_ms, ts_ms),
            text: s.text.clone(),
            actor: s.actor.clone(),
            unknown_count: 0,
            content_count: 0,
            words: Vec::new(),
            all_tokens: Vec::new(),
        })
        .collect()
}

pub fn pick_initial_line(lines: &[WindowLine]) -> usize {
    if let Some(pos) = lines.iter().position(|l| l.offset_ms == 0) {
        return pos;
    }
    if let Some((pos, _)) = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.offset_ms < 0)
        .max_by_key(|(_, l)| l.offset_ms)
    {
        return pos;
    }
    0
}

fn word_status(lemma: &str, filters: &WordFilterContext<'_>) -> WordStatus {
    if filters.mined.contains(lemma) {
        WordStatus::Mined
    } else if filters.ignored.contains(lemma) {
        WordStatus::Ignored
    } else if filters.known.contains(lemma) {
        WordStatus::Known
    } else {
        WordStatus::Unknown
    }
}

pub(super) fn build_word_lists(
    tokens: &[TokenInfo],
    filters: &WordFilterContext<'_>,
) -> (Vec<QueueWord>, Vec<QueueWord>, usize, usize) {
    let mut content = Vec::new();
    let mut extras = Vec::new();
    let mut seen_content = HashSet::new();
    let mut seen_extra = HashSet::new();
    let mut unknown_count = 0;

    for token in tokens {
        let lemma = token.dictionary_form.trim();
        if lemma.is_empty() {
            continue;
        }
        let status = word_status(lemma, filters);
        let item = QueueWord {
            surface: token.surface.clone(),
            lemma: lemma.to_string(),
            reading: token.reading.clone(),
            is_content_word: token.is_content_word,
            status,
        };
        if token.is_content_word {
            if seen_content.insert(item.lemma.clone()) {
                if status == WordStatus::Unknown {
                    unknown_count += 1;
                }
                content.push(item);
            }
        } else if seen_extra.insert(item.lemma.clone()) {
            extras.push(item);
        }
    }

    content.sort_by_key(|w| w.status.sort_rank());
    let content_count = content.len();
    let mut all_tokens = content.clone();
    all_tokens.extend(extras);
    (content, all_tokens, unknown_count, content_count)
}
