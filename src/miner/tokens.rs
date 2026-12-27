use std::collections::{HashMap, HashSet};

use super::{content_lemmas, CandidateSentence};

pub(super) fn is_better_candidate(
    candidate: &CandidateSentence,
    existing: &CandidateSentence,
) -> bool {
    if candidate.density_tier != existing.density_tier {
        return candidate.density_tier < existing.density_tier;
    }
    let score_diff = candidate.quality_score - existing.quality_score;
    if score_diff.abs() > 0.05 {
        return score_diff > 0.0;
    }
    let dist_cand = (candidate.sentence.text.chars().count() as isize - 22).abs();
    let dist_exist = (existing.sentence.text.chars().count() as isize - 22).abs();
    dist_cand < dist_exist
}

#[cfg(test)]
pub(super) fn insert_best_candidate(
    best: &mut HashMap<String, CandidateSentence>,
    candidate: CandidateSentence,
) {
    match best.entry(candidate.target_word.clone()) {
        std::collections::hash_map::Entry::Vacant(e) => {
            e.insert(candidate);
        }
        std::collections::hash_map::Entry::Occupied(mut e) => {
            if is_better_candidate(&candidate, e.get()) {
                e.insert(candidate);
            }
        }
    }
}

#[cfg(test)]
pub(super) fn sort_candidates(mut candidates: Vec<CandidateSentence>) -> Vec<CandidateSentence> {
    candidates.sort_by(|a, b| {
        b.quality_score
            .partial_cmp(&a.quality_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.density_tier.cmp(&b.density_tier))
            .then_with(|| b.episode_freq.cmp(&a.episode_freq))
            .then_with(|| {
                let dist_a = (a.sentence.text.chars().count() as isize - 22).abs();
                let dist_b = (b.sentence.text.chars().count() as isize - 22).abs();
                dist_a.cmp(&dist_b)
            })
    });
    candidates
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

fn is_honorific_suffix(word: &str) -> bool {
    matches!(
        word,
        "ちゃん" | "さん" | "君" | "様" | "殿" | "氏" | "たん" | "先輩"
    )
}

pub(super) fn classify_tokens(
    tokens: &[crate::nlp::TokenInfo],
    known_words: &HashSet<String>,
    ignored_words: &HashSet<String>,
) -> (
    Vec<String>,
    Vec<String>,
    Vec<String>,
    HashMap<String, String>,
) {
    let mut unknown_words = Vec::new();
    let mut known_context = Vec::new();
    let mut ignored_context = Vec::new();
    let mut readings = HashMap::new();

    for t in tokens {
        let dict_form = &t.dictionary_form;
        readings.insert(dict_form.clone(), t.reading.clone());
        if ignored_words.contains(dict_form) {
            let tag = if t.is_proper_noun { "Name" } else { "Ignored" };
            push_unique(&mut ignored_context, format!("{dict_form} ({tag})"));
            continue;
        }
        if !t.is_content_word && is_honorific_suffix(dict_form) {
            push_unique(&mut ignored_context, format!("{dict_form} (Suffix)"));
        }
    }
    for t in content_lemmas(tokens, ignored_words) {
        let dict_form = &t.dictionary_form;
        let target_list = if known_words.contains(dict_form) {
            &mut known_context
        } else {
            &mut unknown_words
        };
        target_list.push(dict_form.clone());
    }

    (unknown_words, known_context, ignored_context, readings)
}
