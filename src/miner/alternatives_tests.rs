use std::collections::HashSet;
use std::path::PathBuf;

use super::*;
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;

fn cue(idx: usize, start_ms: u64, text: &str, video: &str) -> SubtitleSentence {
    SubtitleSentence {
        index: idx,
        start_ms,
        end_ms: start_ms + 2000,
        text: text.to_string(),
        actor: None,
        video_path: Some(PathBuf::from(video)),
        review: None,
    }
}

#[test]
fn retains_bounded_deduped_alternatives_without_multiplying_card_count() {
    let tokenizer = JapaneseTokenizer::new_without_normalizer().expect("tokenizer");
    let sentences = vec![
        cue(1, 1000, "今日は諦める。", "/anime/ep01.mkv"),
        cue(2, 20000, "今日は諦める！", "/anime/ep01.mkv"),
        cue(3, 40000, "明日も諦めない。", "/anime/ep01.mkv"),
        cue(4, 60000, "もう諦めたよ。", "/anime/ep01.mkv"),
        cue(5, 80000, "絶対に諦めないよ。", "/anime/ep01.mkv"),
        cue(6, 100000, "ここで諦めるな。", "/anime/ep01.mkv"),
        cue(7, 120000, "今は諦めよう。", "/anime/ep01.mkv"),
        cue(8, 140000, "いつか諦めるかも。", "/anime/ep01.mkv"),
    ];
    let tokenized: Vec<_> = sentences
        .iter()
        .map(|s| tokenizer.tokenize_cue(s).expect("tokens"))
        .collect();
    let known: HashSet<String> = ["今日", "明日", "もう", "絶対", "ここ", "今", "いつか"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let ignored = HashSet::new();

    let (groups, _singles) = MiningEngine::find_candidate_groups_from_tokens(
        &sentences, &tokenized, &known, &ignored, 5,
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].primary_candidate().target_word, "諦める");
    assert_eq!(groups[0].local_count(), 5);

    let keys: HashSet<_> = groups[0]
        .local_examples
        .iter()
        .map(|c| normalize_sentence_key(&c.sentence.text))
        .collect();
    assert_eq!(keys.len(), 5, "duplicates must be collapsed");
}

#[test]
fn isolates_episode_context_when_timestamps_overlap() {
    let tokenizer = JapaneseTokenizer::new_without_normalizer().expect("tokenizer");
    let sentences = vec![
        cue(1, 1000, "前のセリフA。", "/anime/ep01.mkv"),
        cue(2, 3500, "今日は諦める。", "/anime/ep01.mkv"),
        cue(1, 1000, "前のセリフB。", "/anime/ep02.mkv"),
        cue(2, 3500, "明日は諦める。", "/anime/ep02.mkv"),
    ];
    let tokenized: Vec<_> = sentences
        .iter()
        .map(|s| tokenizer.tokenize_cue(s).expect("tokens"))
        .collect();
    let known: HashSet<String> = ["今日", "明日"].into_iter().map(str::to_string).collect();
    let ignored = HashSet::new();

    let (groups, _) = MiningEngine::find_candidate_groups_from_tokens(
        &sentences, &tokenized, &known, &ignored, 5,
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].local_count(), 2);
    for ex in &groups[0].local_examples {
        if ex.video_path == std::path::Path::new("/anime/ep01.mkv") {
            assert!(ex.before_context.iter().all(|l| !l.contains('B')));
        } else {
            assert!(ex.before_context.iter().all(|l| !l.contains('A')));
        }
    }
}
