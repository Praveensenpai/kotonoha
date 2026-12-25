pub mod alternatives;
pub mod context;
pub mod quality;

pub use self::alternatives::normalize_sentence_key;
use self::alternatives::{insert_alternative_candidate, sort_candidate_groups};

use self::context::{
    extract_dialogue_context, DEFAULT_MAX_CONTEXT_LINES, DEFAULT_MAX_DIALOGUE_GAP_MS,
};
use self::quality::QualityScorer;
#[cfg(test)]
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;
use std::collections::HashSet;

#[cfg(test)]
#[derive(Debug, Clone)]
pub struct CandidateBuckets {
    pub sentence_i1: Vec<CandidateSentence>,
    pub single_word_unknowns: Vec<CandidateSentence>,
}

#[derive(Debug, Clone)]
pub struct CandidateSentence {
    pub sentence: SubtitleSentence,
    pub target_word: String,
    pub target_surface: String,
    pub target_reading: String,
    pub known_context_words: Vec<String>,
    pub unknown_context_words: Vec<String>,
    pub ignored_context_words: Vec<String>,
    pub episode_freq: usize,
    pub density_tier: usize,
    pub quality_score: f32,
    pub video_path: std::path::PathBuf,
    pub before_context: Vec<String>,
    pub after_context: Vec<String>,
    pub series_title: Option<String>,
}

/// Count one learning target per lemma, keeping the first spoken form.
pub fn content_lemmas<'a>(
    tokens: &'a [crate::nlp::TokenInfo],
    ignored: &'a HashSet<String>,
) -> impl Iterator<Item = &'a crate::nlp::TokenInfo> {
    let mut seen = HashSet::new();
    tokens.iter().filter(move |t| {
        t.is_content_word
            && !ignored.contains(&t.dictionary_form)
            && seen.insert(t.dictionary_form.as_str())
    })
}

fn compute_density_tier(known_context_count: usize) -> usize {
    match known_context_count {
        0 => 4,
        1 => 3,
        2 | 3 => 2,
        _ => 1,
    }
}

fn is_better_candidate(candidate: &CandidateSentence, existing: &CandidateSentence) -> bool {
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
fn insert_best_candidate(
    best: &mut std::collections::HashMap<String, CandidateSentence>,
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

fn is_clipped_ellipsis_fragment(text: &str) -> bool {
    let trimmed = text.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '」' | '』' | '）' | ')' | '"' | '\'')
    });
    trimmed.ends_with('…') || trimmed.ends_with("...")
}

#[cfg(test)]
fn sort_candidates(mut candidates: Vec<CandidateSentence>) -> Vec<CandidateSentence> {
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

pub struct MiningEngine {
    #[cfg(test)]
    tokenizer: JapaneseTokenizer,
}

impl MiningEngine {
    #[cfg(test)]
    pub fn new(tokenizer: JapaneseTokenizer) -> Self {
        Self { tokenizer }
    }

    #[cfg(test)]
    pub fn find_candidates(
        &self,
        sentences: &[SubtitleSentence],
        known_words: &HashSet<String>,
        ignored_words: &HashSet<String>,
    ) -> Vec<CandidateSentence> {
        self.find_candidate_buckets(sentences, known_words, ignored_words)
            .sentence_i1
    }

    #[cfg(test)]
    pub fn find_candidate_buckets(
        &self,
        sentences: &[SubtitleSentence],
        known_words: &HashSet<String>,
        ignored_words: &HashSet<String>,
    ) -> CandidateBuckets {
        let tokenized: Vec<Vec<crate::nlp::TokenInfo>> = sentences
            .iter()
            .map(|sub| self.tokenizer.tokenize_cue(sub).unwrap_or_default())
            .collect();
        Self::find_candidate_buckets_from_tokens(sentences, &tokenized, known_words, ignored_words)
    }

    pub fn find_candidate_groups_from_tokens(
        sentences: &[SubtitleSentence],
        tokenized: &[Vec<crate::nlp::TokenInfo>],
        known_words: &HashSet<String>,
        ignored_words: &HashSet<String>,
        max_alternatives: usize,
    ) -> (
        Vec<crate::domain::CandidateGroup>,
        Vec<crate::domain::CandidateGroup>,
    ) {
        let episode_word_freq =
            Self::count_word_frequencies_from_tokens(tokenized, known_words, ignored_words);
        let mut i1_groups = std::collections::HashMap::new();
        let mut single_groups = std::collections::HashMap::new();

        for (idx, (sub, tokens)) in sentences.iter().zip(tokenized.iter()).enumerate() {
            let ctx = CandidateBuildCtx {
                sentences,
                idx,
                known_words,
                ignored_words,
                episode_word_freq: &episode_word_freq,
            };
            let Some((candidate, is_sentence_i1)) = Self::build_line_candidate(sub, tokens, &ctx)
            else {
                continue;
            };
            let target_map = if is_sentence_i1 {
                &mut i1_groups
            } else {
                &mut single_groups
            };
            insert_alternative_candidate(target_map, candidate, max_alternatives);
        }

        single_groups.retain(|word, _| !i1_groups.contains_key(word));
        let to_sorted = |map: std::collections::HashMap<String, Vec<CandidateSentence>>| {
            let groups = map
                .into_values()
                .filter_map(crate::domain::CandidateGroup::from_local_examples)
                .collect();
            sort_candidate_groups(groups)
        };
        (to_sorted(i1_groups), to_sorted(single_groups))
    }

    fn build_line_candidate(
        sub: &SubtitleSentence,
        tokens: &[crate::nlp::TokenInfo],
        ctx: &CandidateBuildCtx<'_>,
    ) -> Option<(CandidateSentence, bool)> {
        let (unknown_words, known_context, ignored_context, readings) =
            Self::classify_tokens(tokens, ctx.known_words, ctx.ignored_words);
        if unknown_words.len() != 1 {
            return None;
        }
        let target_word = unknown_words[0].clone();
        let target_surface = crate::nlp::find_surface_for_lemma(tokens, &target_word)
            .unwrap_or_else(|| target_word.clone());
        let target_reading = readings
            .get(&target_word)
            .cloned()
            .unwrap_or_else(|| target_word.clone());
        let (before_context, after_context) = extract_dialogue_context(
            ctx.sentences,
            ctx.idx,
            DEFAULT_MAX_CONTEXT_LINES,
            DEFAULT_MAX_CONTEXT_LINES,
            DEFAULT_MAX_DIALOGUE_GAP_MS,
        );
        let has_context = !known_context.is_empty();
        let is_sentence_i1 = if has_context && sub.text.chars().count() >= 4 {
            true
        } else if !has_context && !is_clipped_ellipsis_fragment(&sub.text) {
            false
        } else {
            return None;
        };
        let candidate = CandidateSentence {
            sentence: sub.clone(),
            episode_freq: ctx
                .episode_word_freq
                .get(&target_word)
                .copied()
                .unwrap_or(1),
            density_tier: compute_density_tier(known_context.len()),
            quality_score: QualityScorer::score(&sub.text, &target_word, tokens),
            series_title: sub
                .video_path
                .as_deref()
                .map(crate::media::extract_clean_show_context),
            video_path: sub.video_path.clone().unwrap_or_default(),
            target_word,
            target_surface,
            target_reading,
            known_context_words: known_context,
            unknown_context_words: Vec::new(),
            ignored_context_words: ignored_context,
            before_context,
            after_context,
        };
        Some((candidate, is_sentence_i1))
    }

    #[cfg(test)]
    pub fn find_candidate_buckets_from_tokens(
        sentences: &[SubtitleSentence],
        tokenized: &[Vec<crate::nlp::TokenInfo>],
        known_words: &HashSet<String>,
        ignored_words: &HashSet<String>,
    ) -> CandidateBuckets {
        let episode_word_freq =
            Self::count_word_frequencies_from_tokens(tokenized, known_words, ignored_words);
        let mut best_i1 = std::collections::HashMap::new();
        let mut best_single = std::collections::HashMap::new();

        for (idx, (sub, tokens)) in sentences.iter().zip(tokenized.iter()).enumerate() {
            let ctx = CandidateBuildCtx {
                sentences,
                idx,
                known_words,
                ignored_words,
                episode_word_freq: &episode_word_freq,
            };
            if let Some((candidate, is_sentence_i1)) = Self::build_line_candidate(sub, tokens, &ctx)
            {
                let target_map = if is_sentence_i1 {
                    &mut best_i1
                } else {
                    &mut best_single
                };
                insert_best_candidate(target_map, candidate);
            }
        }

        best_single.retain(|word, _| !best_i1.contains_key(word));
        CandidateBuckets {
            sentence_i1: sort_candidates(best_i1.into_values().collect()),
            single_word_unknowns: sort_candidates(best_single.into_values().collect()),
        }
    }

    fn count_word_frequencies_from_tokens(
        tokenized: &[Vec<crate::nlp::TokenInfo>],
        known_words: &HashSet<String>,
        ignored_words: &HashSet<String>,
    ) -> std::collections::HashMap<String, usize> {
        let mut word_freq = std::collections::HashMap::new();
        for tokens in tokenized {
            for t in tokens {
                let is_unknown = t.is_content_word
                    && !known_words.contains(&t.dictionary_form)
                    && !ignored_words.contains(&t.dictionary_form);
                if is_unknown {
                    *word_freq.entry(t.dictionary_form.clone()).or_insert(0) += 1;
                }
            }
        }
        word_freq
    }

    fn push_unique(list: &mut Vec<String>, value: String) {
        if !list.contains(&value) {
            list.push(value);
        }
    }

    fn classify_tokens(
        tokens: &[crate::nlp::TokenInfo],
        known_words: &HashSet<String>,
        ignored_words: &HashSet<String>,
    ) -> (
        Vec<String>,
        Vec<String>,
        Vec<String>,
        std::collections::HashMap<String, String>,
    ) {
        let mut unknown_words = Vec::new();
        let mut known_context = Vec::new();
        let mut ignored_context = Vec::new();
        let mut readings = std::collections::HashMap::new();

        for t in tokens {
            let dict_form = &t.dictionary_form;
            readings.insert(dict_form.clone(), t.reading.clone());
            if ignored_words.contains(dict_form) {
                let tag = if t.is_proper_noun { "Name" } else { "Ignored" };
                Self::push_unique(&mut ignored_context, format!("{dict_form} ({tag})"));
                continue;
            }
            if !t.is_content_word && is_honorific_suffix(dict_form) {
                Self::push_unique(&mut ignored_context, format!("{dict_form} (Suffix)"));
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

    pub fn build_candidate(p: BuildCandidateParams<'_>) -> CandidateSentence {
        let (unknown_words, known_context, ignored_context, readings) =
            Self::classify_tokens(p.tokens, p.known_words, p.ignored_words);
        let target_surface = crate::nlp::find_surface_for_lemma(p.tokens, p.target_word)
            .unwrap_or_else(|| p.target_word.to_string());
        let target_reading = readings
            .get(p.target_word)
            .cloned()
            .unwrap_or_else(|| p.target_word.to_string());
        let density_tier = compute_density_tier(known_context.len());
        let quality_score = QualityScorer::score(&p.sentence.text, p.target_word, p.tokens);
        let other_unknowns: Vec<String> = unknown_words
            .into_iter()
            .filter(|w| w != p.target_word)
            .collect();
        CandidateSentence {
            sentence: p.sentence.clone(),
            target_word: p.target_word.to_string(),
            target_surface,
            target_reading,
            known_context_words: known_context,
            unknown_context_words: other_unknowns,
            ignored_context_words: ignored_context,
            episode_freq: 1,
            density_tier,
            quality_score,
            video_path: p.sentence.video_path.clone().unwrap_or_default(),
            before_context: p.before_context,
            after_context: p.after_context,
            series_title: p.series_title,
        }
    }
}

struct CandidateBuildCtx<'a> {
    sentences: &'a [SubtitleSentence],
    idx: usize,
    known_words: &'a HashSet<String>,
    ignored_words: &'a HashSet<String>,
    episode_word_freq: &'a std::collections::HashMap<String, usize>,
}

fn is_honorific_suffix(word: &str) -> bool {
    matches!(
        word,
        "ちゃん" | "さん" | "君" | "様" | "殿" | "氏" | "たん" | "先輩"
    )
}

pub struct BuildCandidateParams<'a> {
    pub sentence: &'a SubtitleSentence,
    pub target_word: &'a str,
    pub tokens: &'a [crate::nlp::TokenInfo],
    pub known_words: &'a HashSet<String>,
    pub ignored_words: &'a HashSet<String>,
    pub before_context: Vec<String>,
    pub after_context: Vec<String>,
    pub series_title: Option<String>,
}

#[cfg(test)]
mod alternatives_tests;
#[cfg(test)]
mod bucket_tests;
#[cfg(test)]
mod tests;
