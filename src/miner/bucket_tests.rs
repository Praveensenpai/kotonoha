use super::*;
use crate::srt::SubtitleSentence;

fn make_sentence(index: usize, start_ms: u64, end_ms: u64, text: &str) -> SubtitleSentence {
    SubtitleSentence {
        index,
        start_ms,
        end_ms,
        text: text.to_string(),
        video_path: None,
        actor: None,
        review: None,
    }
}

fn make_actor_sentence(
    index: usize,
    start_ms: u64,
    end_ms: u64,
    text: &str,
    actor: &str,
) -> SubtitleSentence {
    SubtitleSentence {
        actor: Some(actor.to_string()),
        ..make_sentence(index, start_ms, end_ms, text)
    }
}

#[test]
fn test_extract_dialogue_context_with_temporal_cutoff_and_actor() {
    use crate::miner::context::extract_dialogue_context;

    let sentences = vec![
        make_sentence(1, 0, 2000, "オープニング前のシーン。"),
        make_actor_sentence(2, 92_000, 95_000, "前の前の台詞。", "フリーレン"),
        make_actor_sentence(3, 97_000, 99_000, "直前の台詞。", "フェルン"),
        make_actor_sentence(4, 100_000, 102_000, "ターゲット台詞。", "シュタルク"),
        make_sentence(5, 103_000, 105_000, "直後の台詞。"),
        make_sentence(6, 120_000, 122_000, "遠い後の台詞。"),
    ];

    let (before, after) = extract_dialogue_context(&sentences, 3, 2, 2, 10_000);
    assert_eq!(
        before,
        vec!["フリーレン: 前の前の台詞。", "フェルン: 直前の台詞。"]
    );
    assert_eq!(after, vec!["直後の台詞。"]);
}

#[test]
fn separates_single_word_unknowns_from_sentence_i1() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let sentences = vec![
        make_sentence(1, 0, 1000, "猫"),
        make_sentence(2, 1500, 2500, "コアラ！"),
        make_sentence(5, 6500, 7500, "おいし…"),
        make_sentence(3, 3000, 4000, "コーヒー"),
        make_sentence(4, 4500, 6000, "温かいコーヒーを飲むよ。"),
    ];
    let mut known = HashSet::new();
    known.insert("温かい".to_string());
    known.insert("飲む".to_string());
    let ignored = HashSet::new();

    let buckets = engine.find_candidate_buckets(&sentences, &known, &ignored);
    let i1_words: Vec<&str> = buckets
        .sentence_i1
        .iter()
        .map(|c| c.target_word.as_str())
        .collect();
    let single_words: Vec<&str> = buckets
        .single_word_unknowns
        .iter()
        .map(|c| c.target_word.as_str())
        .collect();

    assert_eq!(i1_words, vec!["コーヒー"]);
    assert!(single_words.contains(&"猫"));
    assert!(single_words.contains(&"コアラ"));
    assert!(!single_words.contains(&"意志"));
    assert!(!single_words.contains(&"コーヒー"));
}

#[test]
fn skips_clipped_ellipsis_single_word_fragments() {
    assert!(super::is_clipped_ellipsis_fragment("おいし…"));
    assert!(super::is_clipped_ellipsis_fragment("おいし..."));
    assert!(super::is_clipped_ellipsis_fragment("「おいし…」"));
    assert!(!super::is_clipped_ellipsis_fragment("おいしい！"));
    assert!(!super::is_clipped_ellipsis_fragment("コアラ"));
}

fn candidate_with_ranking(
    target_word: &str,
    quality_score: f32,
    density_tier: usize,
    episode_freq: usize,
) -> CandidateSentence {
    CandidateSentence {
        sentence: make_sentence(1, 0, 1000, &format!("{target_word}を飲むよ。")),
        target_word: target_word.to_string(),
        target_surface: target_word.to_string(),
        target_reading: target_word.to_string(),
        known_context_words: Vec::new(),
        unknown_context_words: Vec::new(),
        ignored_context_words: Vec::new(),
        episode_freq,
        density_tier,
        quality_score,
        video_path: std::path::PathBuf::new(),
        before_context: Vec::new(),
        after_context: Vec::new(),
        series_title: None,
    }
}

#[test]
fn sort_candidates_ranks_quality_before_episode_frequency() {
    let low_quality_high_freq = candidate_with_ranking("低品質", 0.25, 1, 9);
    let high_quality_low_freq = candidate_with_ranking("高品質", 0.92, 4, 1);

    let sorted = sort_candidates(vec![low_quality_high_freq, high_quality_low_freq]);

    assert_eq!(sorted[0].target_word, "高品質");
    assert_eq!(sorted[1].target_word, "低品質");
    assert!(sorted[0].quality_score > sorted[1].quality_score);
    assert!(sorted[0].episode_freq < sorted[1].episode_freq);
}

#[test]
fn episode_boundary_stops_context_even_when_cues_match() {
    let mut first = make_sentence(1, 0, 1000, "おはよう");
    first.video_path = Some("1.mkv".into());
    let mut second = first.clone();
    second.video_path = Some("2.mkv".into());
    let mut next = make_sentence(2, 1200, 1500, "元気？");
    next.video_path = second.video_path.clone();
    let lines = [first, second, next];
    assert_eq!(
        extract_dialogue_context(&lines, 0, 2, 2, 10000),
        (vec![], vec![])
    );
    assert_eq!(
        context::extract_dialogue_context_for_sentence(&lines, &lines[1], 2, 2, 10000),
        (vec![], vec!["元気？".into()])
    );
}
