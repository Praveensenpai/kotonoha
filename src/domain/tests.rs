use std::path::PathBuf;

use super::*;
use crate::ai::AiAnalysisResult;
use crate::dict::LookupResult;
use crate::domain::draft::TranslationField;
use crate::miner::CandidateSentence;
use crate::srt::SubtitleSentence;

fn make_cand(text: &str, word: &str, start_ms: u64, ep: &str) -> CandidateSentence {
    CandidateSentence {
        sentence: SubtitleSentence {
            index: 1,
            start_ms,
            end_ms: start_ms + 2000,
            text: text.to_string(),
            actor: None,
            video_path: Some(PathBuf::from(format!("/shows/{ep}.mkv"))),
            review: None,
        },
        target_word: word.to_string(),
        target_surface: word.to_string(),
        target_reading: "あきらめる".to_string(),
        known_context_words: vec!["まだ".to_string()],
        unknown_context_words: Vec::new(),
        ignored_context_words: Vec::new(),
        episode_freq: 1,
        density_tier: 2,
        quality_score: 0.9,
        video_path: PathBuf::from(format!("/shows/{ep}.mkv")),
        before_context: Vec::new(),
        after_context: Vec::new(),
        series_title: Some(ep.to_string()),
    }
}

fn sample_dict(def: &str) -> LookupResult {
    LookupResult {
        expression: "諦める".to_string(),
        reading: "あきらめる".to_string(),
        definition: def.to_string(),
        pitch_accent: "4".to_string(),
    }
}

#[test]
fn audio_boundaries_enforce_limits_and_no_double_padding() {
    let mut bounds = AudioBoundaries::for_local_cue(100, 1100, 0.25);
    assert_eq!(bounds.start_ms, 0);
    assert_eq!(bounds.end_ms, 1350);
    assert!(!bounds.is_custom());

    bounds.adjust_start(-500, 300);
    assert_eq!(bounds.start_ms, 0);

    bounds.adjust_start(2000, 300);
    assert_eq!(bounds.start_ms, 1050);
    assert_eq!(bounds.duration_ms(), 300);
    assert!(bounds.is_custom());

    let stem_a = bounds.media_stem("base");
    bounds.adjust_end(200, 300);
    let stem_b = bounds.media_stem("base");
    assert_ne!(stem_a, stem_b);

    bounds.reset();
    assert!(!bounds.is_custom());

    let short = AudioBoundaries::for_sentence_clip(180);
    let mut short_b = short.clone();
    short_b.adjust_start(500, 300);
    assert_eq!(short_b.start_ms, 0);
    short_b.adjust_end(500, 300);
    assert_eq!(short_b.end_ms, 180);
}

#[test]
fn candidate_group_cycles_and_restores_local_after_online() {
    let c1 = make_cand("まだ諦めるには早いよ。", "諦める", 1000, "ep01");
    let c2 = make_cand("絶対に諦めない。", "諦める", 5000, "ep01");
    let mut group = CandidateGroup::from_local_examples(vec![c1, c2]).expect("non-empty");
    assert_eq!(group.active_local_index(), 0);
    assert!(group.cycle_next());
    assert_eq!(group.active_local_index(), 1);
    assert!(group.cycle_next());
    assert_eq!(group.active_local_index(), 0);
    assert!(group.cycle_prev());
    assert_eq!(group.active_local_index(), 1);

    let online = SentenceExample {
        identity: ExampleIdentity::Online {
            provider: SentenceSource::Nadeshiko,
            segment_id: "seg123456789".to_string(),
            target_word: "諦める".to_string(),
        },
        sentence: "もう諦めたの？".to_string(),
        target_word: "諦める".to_string(),
        target_surface: "諦めた".to_string(),
        target_reading: "あきらめた".to_string(),
        translation_en: Some("Did you give up already?".to_string()),
        translation_is_mt: false,
        source_title: Some("Show".to_string()),
        episode_label: Some("Episode 02".to_string()),
        speaker: None,
        cue_index: 5,
        start_ms: 1000,
        end_ms: 2500,
        before_context: Vec::new(),
        after_context: Vec::new(),
        local_video_path: None,
        audio_url: None,
        image_url: None,
        known_words: Vec::new(),
        unknown_words: vec!["諦める".to_string()],
        ignored_words: Vec::new(),
        density_tier: 2,
        quality_score: 0.9,
        episode_freq: 1,
        from_stale_cache: false,
    };
    assert_eq!(online.identity.target_word(), "諦める");
    group.select_online(online);
    assert_eq!(group.selected, SelectedExample::Online);
    assert!(group.active_local_candidate().is_none());
    assert_eq!(group.active_identity().source(), SentenceSource::Nadeshiko);
    group.restore_local();
    assert_eq!(group.selected, SelectedExample::Local(1));
    assert!(group.active_local_candidate().is_some());
}

#[test]
fn card_draft_enforces_precedence_and_protects_manual_edits() {
    let cand = make_cand("まだ諦めるには早いよ。", "諦める", 1000, "ep01");
    let mut ex = SentenceExample::from_local_candidate(&cand);
    ex.translation_en = Some("Provider translation".to_string());
    let mut draft = CardDraft::new(&ex, sample_dict("1. give up"), 0.25);

    assert_eq!(draft.effective_definition(), "1. give up");
    assert_eq!(
        draft.effective_eng_natural().as_deref(),
        Some("Provider translation")
    );

    let mut edited = draft.editable_snapshot();
    edited.definition = "To abandon a goal".to_string();
    edited.english_natural = "".to_string();
    draft.apply_edited_fields(&edited);
    assert!(draft.has_manual_definition());
    assert_eq!(draft.effective_eng_natural(), None);

    // Late AI response must NEVER overwrite manual edits or intentional clears.
    draft.set_ai_analysis(AiAnalysisResult {
        custom_definition_suggestion: Some("AI suggestion".to_string()),
        english_natural: Some("Late AI translation".to_string()),
        ..Default::default()
    });
    assert_eq!(draft.effective_definition(), "To abandon a goal");
    assert_eq!(draft.effective_eng_natural(), None);

    draft.reset_field(TranslationField::Definition);
    assert_eq!(draft.effective_definition(), "AI suggestion");
    draft.reset_field(TranslationField::EnglishNatural);
    assert_eq!(
        draft.effective_eng_natural().as_deref(),
        Some("Late AI translation")
    );
}
