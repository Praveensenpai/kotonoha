use std::collections::HashSet;

use crate::miner::CandidateSentence;
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn classify_review_tokens(
    tokens: &[crate::nlp::TokenInfo],
    known_words: &HashSet<String>,
    ignored_words: &HashSet<String>,
    seen_words: &HashSet<String>,
) -> Option<(Vec<String>, Vec<String>, String, String)> {
    let (mut known_ctx, mut ignored_ctx) = (Vec::new(), Vec::new());
    let mut target: Option<(String, String)> = None;
    for t in tokens {
        let w = &t.dictionary_form;
        if ignored_words.contains(w) {
            let tag = if t.is_proper_noun { "Name" } else { "Ignored" };
            push_unique(&mut ignored_ctx, format!("{w} ({tag})"));
            continue;
        }
        if !t.is_content_word {
            if matches!(
                w.as_str(),
                "ちゃん" | "さん" | "君" | "様" | "殿" | "氏" | "たん" | "先輩"
            ) {
                push_unique(&mut ignored_ctx, format!("{w} (Suffix)"));
            }
            continue;
        }
        if !known_words.contains(w) {
            return None;
        }
        push_unique(&mut known_ctx, w.clone());
        if target.is_none() && !seen_words.contains(w) {
            target = Some((w.clone(), t.reading.clone()));
        }
    }
    let (target_word, target_reading) = target?;
    Some((known_ctx, ignored_ctx, target_word, target_reading))
}

pub fn collect_review_known_candidates(
    sentences: &[SubtitleSentence],
    tokenizer: &JapaneseTokenizer,
    known_words: &HashSet<String>,
    ignored_words: &HashSet<String>,
) -> Vec<CandidateSentence> {
    let mut known_candidates = Vec::new();
    let mut seen_words = HashSet::new();
    for (idx, sub) in sentences.iter().enumerate() {
        if sub.text.chars().count() < 4 {
            continue;
        }
        let Ok(tokens) = tokenizer.tokenize(&sub.text) else {
            continue;
        };
        let Some((known_ctx, ignored_ctx, target_word, target_reading)) =
            classify_review_tokens(&tokens, known_words, ignored_words, &seen_words)
        else {
            continue;
        };
        seen_words.insert(target_word.clone());
        let (before_context, after_context) = crate::miner::context::extract_dialogue_context(
            sentences,
            idx,
            crate::miner::context::DEFAULT_MAX_CONTEXT_LINES,
            crate::miner::context::DEFAULT_MAX_CONTEXT_LINES,
            crate::miner::context::DEFAULT_MAX_DIALOGUE_GAP_MS,
        );
        known_candidates.push(CandidateSentence {
            sentence: sub.clone(),
            target_surface: target_word.clone(),
            target_word,
            target_reading,
            known_context_words: known_ctx,
            unknown_context_words: Vec::new(),
            ignored_context_words: ignored_ctx,
            episode_freq: 1,
            density_tier: 1,
            quality_score: 1.0,
            video_path: sub.video_path.clone().unwrap_or_default(),
            before_context,
            after_context,
            series_title: sub
                .video_path
                .as_deref()
                .map(crate::media::extract_clean_show_context),
        });
    }
    known_candidates
}
