use std::cmp::Ordering;
use std::collections::HashSet;

use crate::domain::SentenceExample;
use crate::miner::normalize_sentence_key;
use crate::miner::quality::QualityScorer;
use crate::nlp::{self, JapaneseTokenizer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlineFilter {
    Recommended,
    I1,
    I2,
    I3Plus,
    All,
}

impl OnlineFilter {
    pub fn next(self) -> Self {
        match self {
            Self::Recommended => Self::I1,
            Self::I1 => Self::I2,
            Self::I2 => Self::I3Plus,
            Self::I3Plus => Self::All,
            Self::All => Self::Recommended,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Recommended => "Recommended",
            Self::I1 => "i+1",
            Self::I2 => "i+2",
            Self::I3Plus => "i+3+",
            Self::All => "All",
        }
    }

    pub fn matches(self, ex: &SentenceExample) -> bool {
        let unknowns = ex.unknown_words.len();
        match self {
            Self::Recommended => (1..=2).contains(&unknowns),
            Self::I1 => unknowns == 1,
            Self::I2 => unknowns == 2,
            Self::I3Plus => unknowns >= 3,
            Self::All => true,
        }
    }
}

pub struct RankContext<'a> {
    pub tokenizer: &'a JapaneseTokenizer,
    pub known_words: &'a HashSet<String>,
    pub ignored_words: &'a HashSet<String>,
    pub prefer_i1: bool,
}

/// Analyze, strictly verify lemma presence, deduplicate, and rank online examples
/// against the learner's local vocabulary database.
pub fn analyze_and_rank_examples(
    raw: Vec<SentenceExample>,
    target_word: &str,
    ctx: &RankContext<'_>,
) -> Vec<SentenceExample> {
    let mut seen_sentences = HashSet::new();
    let mut scored = Vec::new();

    for mut ex in raw {
        let norm_key = normalize_sentence_key(&ex.sentence);
        if norm_key.is_empty() || !seen_sentences.insert(norm_key) {
            continue;
        }
        let Ok(tokens) = ctx.tokenizer.tokenize(&ex.sentence) else {
            continue;
        };
        let has_target_lemma = tokens.iter().any(|t| t.dictionary_form == target_word);
        if !has_target_lemma {
            continue;
        }
        classify_online_example(&mut ex, target_word, &tokens, ctx);
        scored.push(ex);
    }

    scored.sort_by(|a, b| compare_online_examples(a, b, ctx.prefer_i1));
    scored
}

fn classify_online_example(
    ex: &mut SentenceExample,
    target_word: &str,
    tokens: &[nlp::TokenInfo],
    ctx: &RankContext<'_>,
) {
    ex.target_surface =
        nlp::find_surface_for_lemma(tokens, target_word).unwrap_or_else(|| target_word.to_string());
    if let Some(tok) = tokens.iter().find(|t| t.dictionary_form == target_word) {
        ex.target_reading = tok.reading.clone();
    }

    let mut known = Vec::new();
    let mut unknown = Vec::new();
    let mut ignored = Vec::new();
    let mut seen_lemmas = HashSet::new();

    for t in tokens {
        if ctx.ignored_words.contains(&t.dictionary_form) {
            if seen_lemmas.insert(t.dictionary_form.clone()) {
                ignored.push(t.dictionary_form.clone());
            }
            continue;
        }
        if !t.is_content_word {
            continue;
        }
        if !seen_lemmas.insert(t.dictionary_form.clone()) {
            continue;
        }
        if ctx.known_words.contains(&t.dictionary_form) {
            known.push(t.dictionary_form.clone());
        } else {
            unknown.push(t.dictionary_form.clone());
        }
    }

    ex.density_tier = match known.len() {
        0 => 4,
        1 => 3,
        2 | 3 => 2,
        _ => 1,
    };
    ex.quality_score = QualityScorer::score(&ex.sentence, target_word, tokens);
    ex.known_words = known;
    ex.unknown_words = unknown;
    ex.ignored_words = ignored;
}

fn difficulty_rank(ex: &SentenceExample, prefer_i1: bool) -> u8 {
    let unknowns = ex.unknown_words.len();
    if !prefer_i1 {
        return 0;
    }
    match unknowns {
        1 => 0,
        2 => 1,
        3.. => 2,
        0 => 3,
    }
}

fn compare_online_examples(a: &SentenceExample, b: &SentenceExample, prefer_i1: bool) -> Ordering {
    difficulty_rank(a, prefer_i1)
        .cmp(&difficulty_rank(b, prefer_i1))
        .then_with(|| {
            let media_a = u8::from(a.audio_url.is_some()) + u8::from(a.image_url.is_some());
            let media_b = u8::from(b.audio_url.is_some()) + u8::from(b.image_url.is_some());
            media_b.cmp(&media_a)
        })
        .then_with(|| {
            let ctx_a = !a.before_context.is_empty() || !a.after_context.is_empty();
            let ctx_b = !b.before_context.is_empty() || !b.after_context.is_empty();
            ctx_b.cmp(&ctx_a)
        })
        .then_with(|| {
            b.quality_score
                .partial_cmp(&a.quality_score)
                .unwrap_or(Ordering::Equal)
        })
        .then_with(|| a.sentence.chars().count().cmp(&b.sentence.chars().count()))
}
