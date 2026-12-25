use super::*;
use crate::srt::SubtitleSentence;

fn sample_candidate(cue_index: usize, target_word: &str) -> CandidateSentence {
    CandidateSentence {
        sentence: SubtitleSentence {
            index: cue_index,
            start_ms: 1_039_000,
            end_ms: 1_041_500,
            text: "いってらっしゃいませ！".to_string(),
            actor: Some("Azusa".to_string()),
            review: None,
            video_path: Some(PathBuf::from("/anime/K-ON!! - 18.mkv")),
        },
        target_word: target_word.to_string(),
        target_surface: "いってらっしゃい".to_string(),
        target_reading: "いってらっしゃい".to_string(),
        known_context_words: Vec::new(),
        unknown_context_words: Vec::new(),
        ignored_context_words: Vec::new(),
        episode_freq: 1,
        density_tier: 4,
        quality_score: 0.39,
        video_path: PathBuf::from("/anime/K-ON!! - 18.mkv"),
        before_context: vec!["あっ…".to_string()],
        after_context: vec!["えっ？".to_string()],
        series_title: Some("K-ON!! - Episode 18".to_string()),
    }
}

fn sample_dict() -> LookupResult {
    LookupResult {
        expression: "行ってらっしゃい".to_string(),
        reading: "いってらっしゃい".to_string(),
        definition: "1. [AI Suggestion] have a good day".to_string(),
        pitch_accent: "LH".to_string(),
    }
}

#[test]
fn missing_file_returns_empty_reports() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("reports.jsonl");
    assert!(read_reports(&path)?.is_empty());
    assert!(!is_reported(&path, Path::new("/a.mkv"), 1, "猫"));
    assert_eq!(clear_reports(&path)?, 0);
    Ok(())
}

#[test]
fn append_persists_deduplicates_and_clears() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("nested/reports.jsonl");
    let cand = sample_candidate(42, "行ってらっしゃい");
    let dict = sample_dict();
    let entry = ReportEntry::from_card(
        &cand,
        &dict,
        ReportAiMeta {
            tokenizer_warning: Some("Extracted without polite suffix ませ"),
            ai_suggestion: Some("have a good day"),
            ai_translation_natural: Some("Have a nice day!"),
            ai_translation_literal: Some("Please go and come back!"),
        },
    );

    assert!(append_report(&path, &entry)?);
    assert!(!append_report(&path, &entry)?);
    assert!(is_reported(
        &path,
        Path::new("/anime/K-ON!! - 18.mkv"),
        42,
        "行ってらっしゃい"
    ));

    let other = ReportEntry::from_card(
        &sample_candidate(43, "行ってらっしゃい"),
        &dict,
        ReportAiMeta {
            tokenizer_warning: None,
            ai_suggestion: None,
            ai_translation_natural: None,
            ai_translation_literal: None,
        },
    );
    assert!(append_report(&path, &other)?);

    let loaded = read_reports(&path)?;
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].sentence, "いってらっしゃいませ！");
    assert_eq!(
        loaded[0].tokenizer_warning.as_deref(),
        Some("Extracted without polite suffix ませ")
    );
    assert_eq!(loaded[0].speaker.as_deref(), Some("Azusa"));

    assert_eq!(clear_reports(&path)?, 2);
    assert!(read_reports(&path)?.is_empty());
    Ok(())
}

#[test]
fn invalid_lines_are_skipped_gracefully() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("reports.jsonl");
    let entry = ReportEntry::from_card(
        &sample_candidate(1, "本"),
        &sample_dict(),
        ReportAiMeta {
            tokenizer_warning: None,
            ai_suggestion: None,
            ai_translation_natural: None,
            ai_translation_literal: None,
        },
    );
    let content = format!("not-json\n\n{}\n", serde_json::to_string(&entry)?);
    std::fs::write(&path, content)?;
    assert_eq!(read_reports(&path)?.len(), 1);
    Ok(())
}

#[test]
fn deleting_exact_report_preserves_concurrent_appends_and_malformed_rows() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("reports.jsonl");
    let damaged = b"broken\r\n\xff\n";
    std::fs::write(&path, damaged)?;
    let entry = ReportEntry::from_card(
        &sample_candidate(1, "猫"),
        &sample_dict(),
        ReportAiMeta {
            tokenizer_warning: None,
            ai_suggestion: None,
            ai_translation_natural: None,
            ai_translation_literal: None,
        },
    );
    assert!(append_report(&path, &entry)?);
    let mut stale = entry.clone();
    stale.reported_at = "old".into();
    assert!(!delete_report(&path, &stale)?);
    let mut other = entry.clone();
    other.cue_index = 2;
    std::thread::scope(|scope| -> Result<()> {
        let append = scope.spawn(|| append_report(&path, &other));
        assert!(delete_report(&path, &entry)?);
        assert!(append.join().unwrap()?);
        Ok(())
    })?;
    assert!(std::fs::read(&path)?.starts_with(damaged));
    assert_eq!(read_reports(&path)?.len(), 1);
    assert!(delete_report(&path, &other)?);
    assert_eq!(std::fs::read(&path)?, damaged);
    Ok(())
}
