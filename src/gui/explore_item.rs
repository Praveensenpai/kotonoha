use std::collections::HashSet;

use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;

#[derive(Debug, Clone)]
pub struct UnknownEntry {
    pub dictionary_form: String,
    pub reading: String,
}

#[derive(Debug, Clone)]
pub struct ExploreLine {
    pub uid: usize,
    pub sentence: SubtitleSentence,
    pub unknown_count: usize,
    pub unknowns: Vec<UnknownEntry>,
    pub selected_unknown: usize,
}

impl ExploreLine {
    pub fn tier_rank(&self) -> i32 {
        match self.unknown_count {
            0 => 0,
            1 => 1,
            2 => 2,
            _ => 3,
        }
    }

    pub fn tier_label(&self) -> &'static str {
        match self.unknown_count {
            0 => "i+0",
            1 => "i+1",
            2 => "i+2",
            _ => "i+3+",
        }
    }

    pub fn refresh_unknowns(&mut self, known: &HashSet<String>, ignored: &HashSet<String>) {
        self.unknowns.retain(|u| {
            !known.contains(&u.dictionary_form) && !ignored.contains(&u.dictionary_form)
        });
        self.unknown_count = self.unknowns.len();
        if self.selected_unknown >= self.unknowns.len() {
            self.selected_unknown = self.unknowns.len().saturating_sub(1);
        }
    }
}

pub fn build_explore_lines(
    subs: &[SubtitleSentence],
    tokenizer: &JapaneseTokenizer,
    known: &HashSet<String>,
    ignored: &HashSet<String>,
) -> Vec<ExploreLine> {
    let mut lines = Vec::with_capacity(subs.len());
    for (uid, s) in subs.iter().enumerate() {
        let tokens = tokenizer.tokenize_cue(s).unwrap_or_default();
        let unknowns: Vec<UnknownEntry> = crate::miner::content_lemmas(&tokens, ignored)
            .filter(|t| !known.contains(&t.dictionary_form))
            .map(|t| UnknownEntry {
                dictionary_form: t.dictionary_form.clone(),
                reading: t.reading.clone(),
            })
            .collect();
        let unknown_count = unknowns.len();
        lines.push(ExploreLine {
            uid,
            sentence: s.clone(),
            unknown_count,
            unknowns,
            selected_unknown: 0,
        });
    }
    sort_lines(&mut lines, false);
    lines
}

pub fn sort_lines(lines: &mut [ExploreLine], by_timeline: bool) {
    if by_timeline {
        lines.sort_by_key(|s| s.sentence.start_ms);
    } else {
        lines.sort_by(|a, b| {
            a.unknown_count
                .cmp(&b.unknown_count)
                .then_with(|| a.sentence.start_ms.cmp(&b.sentence.start_ms))
        });
    }
}

pub fn filter_lines(lines: &[ExploreLine], tier_filter: i32, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    lines
        .iter()
        .enumerate()
        .filter_map(|(idx, line)| {
            let tier_ok = match tier_filter {
                1 => line.unknown_count == 0,
                2 => line.unknown_count == 1,
                3 => line.unknown_count == 2,
                4 => line.unknown_count >= 3,
                _ => true,
            };
            if !tier_ok {
                return None;
            }
            if q.is_empty() || line.sentence.text.to_lowercase().contains(&q) {
                Some(idx)
            } else {
                None
            }
        })
        .collect()
}
