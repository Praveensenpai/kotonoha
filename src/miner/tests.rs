use super::*;
use crate::srt::SubtitleSentence;

#[test]
fn unignored_name_is_counted_as_unknown_and_mineable() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let sentence = SubtitleSentence {
        index: 1,
        start_ms: 0,
        end_ms: 1000,
        text: "東京へ行く".to_string(),
        video_path: None,
        actor: None,
    };

    let mut known = HashSet::new();
    known.insert("行く".to_string());
    let ignored = HashSet::new();

    let candidates = engine.find_candidates(&[sentence], &known, &ignored);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].target_word, "東京");
}

#[test]
fn ignored_name_is_skipped_and_not_counted_as_unknown() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let sentence = SubtitleSentence {
        index: 1,
        start_ms: 0,
        end_ms: 1000,
        text: "東京へ行く".to_string(),
        video_path: None,
        actor: None,
    };

    let mut known = HashSet::new();
    known.insert("行く".to_string());
    let mut ignored = HashSet::new();
    ignored.insert("東京".to_string());

    let candidates = engine.find_candidates(&[sentence], &known, &ignored);
    // All words are known or ignored -> 0 unknowns, not i+1
    assert_eq!(candidates.len(), 0);
}

#[test]
fn katakana_loanword_is_mineable_as_i1_candidate() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let sentence = SubtitleSentence {
        index: 1,
        start_ms: 0,
        end_ms: 1000,
        text: "温かいコーヒーを飲む".to_string(),
        video_path: None,
        actor: None,
    };

    let mut known = HashSet::new();
    known.insert("温かい".to_string());
    known.insert("飲む".to_string());
    let ignored = HashSet::new();

    let candidates = engine.find_candidates(&[sentence], &known, &ignored);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].target_word, "コーヒー");
}

#[test]
fn complete_sentence_preferred_over_fragment_for_same_target() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let fragment = SubtitleSentence {
        index: 1,
        start_ms: 0,
        end_ms: 1000,
        text: "そうか、コーヒー。".to_string(),
        video_path: None,
        actor: None,
    };

    let rich = SubtitleSentence {
        index: 2,
        start_ms: 2000,
        end_ms: 4000,
        text: "温かいコーヒーを飲むよ。".to_string(),
        video_path: None,
        actor: None,
    };

    let mut known = HashSet::new();
    known.insert("温かい".to_string());
    known.insert("飲む".to_string());
    let ignored = HashSet::new();

    let candidates = engine.find_candidates(&[fragment, rich], &known, &ignored);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].target_word, "コーヒー");
    assert_eq!(
        candidates[0].sentence.text, "温かいコーヒーを飲むよ。",
        "MiningEngine must pick the complete context sentence over the fragment"
    );
    assert!(candidates[0].quality_score > 0.70);
}

#[test]
fn verbs_like_machigau_affect_i1_candidate_generation() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let sentence = SubtitleSentence {
        index: 1,
        start_ms: 0,
        end_ms: 1000,
        text: "なでしこ 私が間違ってたぞ！".to_string(),
        video_path: None,
        actor: None,
    };

    // Scenario 1: Only "私" is known -> sentence has 2 unknowns ("なでしこ", "間違う")
    // It is i+2, so it MUST NOT be yielded as an i+1 candidate!
    let mut known = HashSet::new();
    known.insert("私".to_string());
    let ignored = HashSet::new();
    let candidates = engine.find_candidates(std::slice::from_ref(&sentence), &known, &ignored);
    assert_eq!(
        candidates.len(),
        0,
        "When 間違う is unknown, sentence has 2 unknowns and must NOT be an i+1 candidate"
    );

    // Scenario 2: Both "私" and "間違う" are known -> sentence has 1 unknown ("なでしこ")
    known.insert("間違う".to_string());
    let candidates = engine.find_candidates(std::slice::from_ref(&sentence), &known, &ignored);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].target_word, "なでしこ");
    assert!(candidates[0]
        .known_context_words
        .contains(&"間違う".to_string()));
    assert!(candidates[0]
        .known_context_words
        .contains(&"私".to_string()));

    // Scenario 3: "私" and "なでしこ" are known -> "間違う" is the single unknown target!
    let mut known3 = HashSet::new();
    known3.insert("私".to_string());
    known3.insert("なでしこ".to_string());
    let candidates = engine.find_candidates(std::slice::from_ref(&sentence), &known3, &ignored);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].target_word, "間違う");
    assert!(candidates[0]
        .known_context_words
        .contains(&"なでしこ".to_string()));
    assert!(candidates[0]
        .known_context_words
        .contains(&"私".to_string()));
}

#[test]
fn test_extract_dialogue_context_with_temporal_cutoff_and_actor() {
    use crate::miner::context::extract_dialogue_context;

    let sentences = vec![
        SubtitleSentence {
            index: 1,
            start_ms: 0,
            end_ms: 2000,
            text: "オープニング前のシーン。".to_string(),
            video_path: None,
            actor: None,
        },
        // 90 second gap (OP song) -> should be cut off!
        SubtitleSentence {
            index: 2,
            start_ms: 92_000,
            end_ms: 95_000,
            text: "前の前の台詞。".to_string(),
            video_path: None,
            actor: Some("フリーレン".to_string()),
        },
        // 2 second gap -> included
        SubtitleSentence {
            index: 3,
            start_ms: 97_000,
            end_ms: 99_000,
            text: "直前の台詞。".to_string(),
            video_path: None,
            actor: Some("フェルン".to_string()),
        },
        // Target at index 3 (starts at 100_000)
        SubtitleSentence {
            index: 4,
            start_ms: 100_000,
            end_ms: 102_000,
            text: "ターゲット台詞。".to_string(),
            video_path: None,
            actor: Some("シュタルク".to_string()),
        },
        // 1 second gap -> included
        SubtitleSentence {
            index: 5,
            start_ms: 103_000,
            end_ms: 105_000,
            text: "直後の台詞。".to_string(),
            video_path: None,
            actor: None,
        },
        // 15 second gap -> cut off!
        SubtitleSentence {
            index: 6,
            start_ms: 120_000,
            end_ms: 122_000,
            text: "遠い後の台詞。".to_string(),
            video_path: None,
            actor: None,
        },
    ];

    let (before, after) = extract_dialogue_context(&sentences, 3, 2, 2, 10_000);

    // Index 1 is cut off by the 90s gap; index 2 and 3 are within 10s
    assert_eq!(before.len(), 2);
    assert_eq!(before[0], "フリーレン: 前の前の台詞。");
    assert_eq!(before[1], "フェルン: 直前の台詞。");

    // Index 5 is within 1s; index 6 is cut off by the 15s gap
    assert_eq!(after.len(), 1);
    assert_eq!(after[0], "直後の台詞。");
}

#[test]
fn i1_candidate_tracks_surface_and_excludes_self_from_other_unknowns() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let sentence = SubtitleSentence {
        index: 1,
        start_ms: 0,
        end_ms: 1000,
        text: "私が間違ってたぞ！".to_string(),
        video_path: None,
        actor: None,
    };

    let mut known = HashSet::new();
    known.insert("私".to_string());
    let ignored = HashSet::new();

    let candidates = engine.find_candidates(&[sentence], &known, &ignored);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].target_word, "間違う");
    assert_eq!(candidates[0].target_surface, "間違っ");
    assert!(candidates[0].unknown_context_words.is_empty());
    assert_eq!(candidates[0].density_tier, 3);
}

#[test]
fn density_tier_ranks_rich_context_better_than_isolated() {
    assert_eq!(compute_density_tier(4), 1);
    assert_eq!(compute_density_tier(2), 2);
    assert_eq!(compute_density_tier(1), 3);
    assert_eq!(compute_density_tier(0), 4);
}

#[test]
fn test_extract_dialogue_context_preserves_overlapping_lines() {
    use crate::miner::context::extract_dialogue_context;

    let sentences = vec![
        SubtitleSentence {
            index: 372,
            start_ms: 1_275_740,
            end_ms: 1_277_100,
            text: "さわ子先生！？".to_string(),
            video_path: None,
            actor: None,
        },
        SubtitleSentence {
            index: 373,
            start_ms: 1_279_160,
            end_ms: 1_279_910,
            text: "ほら 見て".to_string(),
            video_path: None,
            actor: None,
        },
        SubtitleSentence {
            index: 374,
            start_ms: 1_279_240,
            end_ms: 1_281_590,
            text: "さわ子先生も 相変わらずで".to_string(),
            video_path: None,
            actor: None,
        },
        SubtitleSentence {
            index: 376,
            start_ms: 1_281_750,
            end_ms: 1_282_320,
            text: "ケッ".to_string(),
            video_path: None,
            actor: None,
        },
    ];

    let (before, after) = extract_dialogue_context(&sentences, 2, 2, 2, 10_000);
    assert_eq!(before, vec!["さわ子先生！？", "ほら 見て"]);
    assert_eq!(after, vec!["ケッ"]);
}

#[test]
fn separates_single_word_unknowns_from_sentence_i1() {
    let tokenizer = JapaneseTokenizer::new().unwrap();
    let engine = MiningEngine::new(tokenizer);

    let sentences = vec![
        SubtitleSentence {
            index: 1,
            start_ms: 0,
            end_ms: 1000,
            text: "猫".to_string(),
            video_path: None,
            actor: None,
        },
        SubtitleSentence {
            index: 2,
            start_ms: 1500,
            end_ms: 2500,
            text: "コアラ！".to_string(),
            video_path: None,
            actor: None,
        },
        SubtitleSentence {
            index: 5,
            start_ms: 6500,
            end_ms: 7500,
            text: "おいし…".to_string(),
            video_path: None,
            actor: None,
        },
        SubtitleSentence {
            index: 3,
            start_ms: 3000,
            end_ms: 4000,
            text: "コーヒー".to_string(),
            video_path: None,
            actor: None,
        },
        SubtitleSentence {
            index: 4,
            start_ms: 4500,
            end_ms: 6000,
            text: "温かいコーヒーを飲むよ。".to_string(),
            video_path: None,
            actor: None,
        },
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
        sentence: SubtitleSentence {
            index: 1,
            start_ms: 0,
            end_ms: 1000,
            text: format!("{target_word}を飲むよ。"),
            video_path: None,
            actor: None,
        },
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
