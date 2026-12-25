use std::cmp::Ordering;
use std::collections::HashMap;

use super::{is_better_candidate, CandidateSentence};
use crate::domain::CandidateGroup;

/// Normalize Japanese sentence text for deduplicating identical dialogue lines.
pub fn normalize_sentence_key(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '。' | '、'
                        | '！'
                        | '？'
                        | '!'
                        | '?'
                        | '…'
                        | '「'
                        | '」'
                        | '『'
                        | '』'
                        | '（'
                        | '）'
                        | '('
                        | ')'
                        | '"'
                        | '\''
                        | '・'
                        | '—'
                        | '―'
                        | '〜'
                        | '~'
                )
        })
        .collect::<String>()
        .to_lowercase()
}

pub(super) fn compare_alternatives(a: &CandidateSentence, b: &CandidateSentence) -> Ordering {
    a.density_tier
        .cmp(&b.density_tier)
        .then_with(|| {
            let diff = a.quality_score - b.quality_score;
            if diff.abs() > 0.05 {
                b.quality_score
                    .partial_cmp(&a.quality_score)
                    .unwrap_or(Ordering::Equal)
            } else {
                Ordering::Equal
            }
        })
        .then_with(|| {
            let dist_a = (a.sentence.text.chars().count() as isize - 22).abs();
            let dist_b = (b.sentence.text.chars().count() as isize - 22).abs();
            dist_a.cmp(&dist_b)
        })
        .then_with(|| {
            b.quality_score
                .partial_cmp(&a.quality_score)
                .unwrap_or(Ordering::Equal)
        })
        .then_with(|| a.video_path.cmp(&b.video_path))
        .then_with(|| a.sentence.start_ms.cmp(&b.sentence.start_ms))
        .then_with(|| a.sentence.index.cmp(&b.sentence.index))
}

/// Insert `candidate` into a bounded top-K list per target lemma, deduplicating by
/// normalized sentence text and keeping the best occurrence deterministically.
pub(super) fn insert_alternative_candidate(
    groups: &mut HashMap<String, Vec<CandidateSentence>>,
    candidate: CandidateSentence,
    max_alternatives: usize,
) {
    let limit = max_alternatives.max(1);
    let norm_key = normalize_sentence_key(&candidate.sentence.text);
    let list = groups.entry(candidate.target_word.clone()).or_default();

    if let Some(existing_pos) = list
        .iter()
        .position(|c| normalize_sentence_key(&c.sentence.text) == norm_key)
    {
        if is_better_candidate(&candidate, &list[existing_pos]) {
            list[existing_pos] = candidate;
            list.sort_by(compare_alternatives);
        }
        return;
    }

    list.push(candidate);
    list.sort_by(compare_alternatives);
    if list.len() > limit {
        list.truncate(limit);
    }
}

pub(super) fn sort_candidate_groups(mut groups: Vec<CandidateGroup>) -> Vec<CandidateGroup> {
    groups.sort_by(|a, b| {
        let pa = a.primary_candidate();
        let pb = b.primary_candidate();
        pb.quality_score
            .partial_cmp(&pa.quality_score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| pa.density_tier.cmp(&pb.density_tier))
            .then_with(|| pb.episode_freq.cmp(&pa.episode_freq))
            .then_with(|| {
                let dist_a = (pa.sentence.text.chars().count() as isize - 22).abs();
                let dist_b = (pb.sentence.text.chars().count() as isize - 22).abs();
                dist_a.cmp(&dist_b)
            })
            .then_with(|| pa.target_word.cmp(&pb.target_word))
            .then_with(|| pa.video_path.cmp(&pb.video_path))
            .then_with(|| pa.sentence.start_ms.cmp(&pb.sentence.start_ms))
    });
    groups
}
