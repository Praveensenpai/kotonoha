use super::*;
use crate::srt::SubtitleSentence;
use std::path::PathBuf;

fn dummy_candidate() -> CandidateSentence {
    CandidateSentence {
        sentence: SubtitleSentence {
            index: 1,
            start_ms: 1000,
            end_ms: 3000,
            text: "テスト文".to_string(),
            video_path: Some(PathBuf::from("/anime/test.mkv")),
            actor: None,
            review: None,
        },
        target_word: "テスト".to_string(),
        target_surface: "テスト".to_string(),
        target_reading: "てすと".to_string(),
        known_context_words: Vec::new(),
        unknown_context_words: Vec::new(),
        ignored_context_words: Vec::new(),
        episode_freq: 1,
        density_tier: 1,
        quality_score: 4.5,
        video_path: PathBuf::from("/anime/test.mkv"),
        before_context: Vec::new(),
        after_context: Vec::new(),
        series_title: Some("Test Show".to_string()),
    }
}

fn dummy_dict_info() -> LookupResult {
    LookupResult {
        expression: "テスト".to_string(),
        reading: "てすと".to_string(),
        definition: "1. [Noun] test; trial".to_string(),
        pitch_accent: "1".to_string(),
    }
}

#[test]
fn test_theme_colors() {
    use theme::Theme;
    assert_ne!(Theme::BG, Theme::TEXT);
    assert_ne!(Theme::PINK, Theme::CYAN);
}

fn default_test_meta() -> ExampleViewMeta {
    ExampleViewMeta::default()
}

fn build_test_params<'a>(
    cand: &'a CandidateSentence,
    dict_info: &'a mut LookupResult,
    all_candidates: Vec<LookupResult>,
) -> DashboardParams<'a> {
    DashboardParams {
        card_index: 0,
        total_cards: 10,
        mined_count: 0,
        known_count: 0,
        skipped_count: 0,
        ignored_count: 0,
        cand,
        dict_info,
        ai_suggestion: None,
        ai_parsing_warning: None,
        is_ai_selected: false,
        ai_translation_natural: None,
        ai_translation_literal: None,
        audio_path: None,
        report_path: None,
        all_candidates,
        example_meta: default_test_meta(),
        report_example: None,
        editable_current: None,
        editable_baseline: None,
        updated_reading: None,
        selected_candidate: None,
    }
}

#[test]
fn test_handle_main_dashboard_keys() {
    let cand = dummy_candidate();
    let mut dict_info = dummy_dict_info();
    let mut p = build_test_params(&cand, &mut dict_info, Vec::new());

    let mut state = DashboardState {
        modal: ActiveModal::None,
        audio_child: None,
        audio_playing: false,
        report_status: None,
        dirty: false,
    };

    // Shift+M -> Mine
    assert!(matches!(
        handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('M')),
        Some(DashboardAction::Mine)
    ));

    // 'n' -> Skip
    assert!(matches!(
        handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('n')),
        Some(DashboardAction::Skip)
    ));

    // Space -> Skip
    assert!(matches!(
        handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char(' ')),
        Some(DashboardAction::Skip)
    ));

    // 'k' -> Known
    assert!(matches!(
        handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('k')),
        Some(DashboardAction::Known)
    ));

    // 'q' -> Quit
    assert!(matches!(
        handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('q')),
        Some(DashboardAction::Quit)
    ));
}

#[test]
fn test_modal_transitions() {
    let cand = dummy_candidate();
    let mut dict_info = dummy_dict_info();
    let cand_list = vec![dummy_dict_info()];

    let mut p = build_test_params(&cand, &mut dict_info, cand_list);

    let mut state = DashboardState {
        modal: ActiveModal::None,
        audio_child: None,
        audio_playing: false,
        report_status: None,
        dirty: false,
    };

    // Press 'c' opens candidate modal
    let _ = handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('c'));
    assert!(matches!(state.modal, ActiveModal::SelectCandidate { .. }));

    // Press Esc in modal closes it
    let _ = handle_dashboard_key(&mut p, &mut state, KeyCode::Esc, KeyModifiers::empty());
    assert!(matches!(state.modal, ActiveModal::None));

    // Press 'f' opens reading modal
    let _ = handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('f'));
    assert!(matches!(state.modal, ActiveModal::EditReading { .. }));
}

fn render_to_buffer(ctx: &DashboardRenderContext<'_>, w: u16, h: u16) -> String {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| render_dashboard(f, ctx)).unwrap();
    format!("{:?}", terminal.backend().buffer())
}

#[test]
fn test_render_dashboard_visual_layout() {
    let cand = dummy_candidate();
    let dict_info = dummy_dict_info();
    let modal = ActiveModal::None;
    let meta = default_test_meta();
    let ctx = DashboardRenderContext {
        card_index: 0,
        total_cards: 10,
        mined_count: 2,
        known_count: 1,
        skipped_count: 0,
        ignored_count: 0,
        cand: &cand,
        dict_info: &dict_info,
        ai_suggestion: Some("Contextual nuance for test"),
        ai_parsing_warning: Some("Clipped fragment misparsed"),
        is_ai_selected: true,
        ai_translation_natural: Some("Natural test translation"),
        ai_translation_literal: Some("Literal test translation"),
        audio_playing: false,
        report_status: Some(&ReportStatus::Saved),
        example_meta: &meta,
        modal: &modal,
    };
    let output = render_to_buffer(&ctx, 120, 32);
    for needle in [
        "言の葉",
        "Mining",
        "1/10",
        "2 mined",
        "Sentence",
        "テスト",
        "[AI]",
        "Natural test translation",
        "Literal test translation",
        "4.50",
        "Context & Audio",
        "Test Show",
        "Dictionary & AI",
        "Tokenizer Warning",
        "Clipped fragment misparsed",
        "[1] HLL",
        "[Shift+M]",
        "[N]",
        "[Tab]",
        "[S]",
        "[E]",
        "[A]",
        "[G]",
        "[Z]",
        "[?]",
        "[Reported]",
    ] {
        assert!(output.contains(needle), "Missing dashboard text: {needle}");
    }
}

#[test]
fn test_render_dashboard_modal_overlays() {
    let cand = dummy_candidate();
    let dict_info = dummy_dict_info();
    let candidate_modal = ActiveModal::SelectCandidate {
        candidates: vec![dummy_dict_info()],
        selected_index: 0,
    };
    let meta = default_test_meta();
    let ctx = DashboardRenderContext {
        card_index: 0,
        total_cards: 10,
        mined_count: 0,
        known_count: 0,
        skipped_count: 0,
        ignored_count: 0,
        cand: &cand,
        dict_info: &dict_info,
        ai_suggestion: None,
        ai_parsing_warning: None,
        is_ai_selected: false,
        ai_translation_natural: None,
        ai_translation_literal: None,
        audio_playing: false,
        report_status: None,
        example_meta: &meta,
        modal: &candidate_modal,
    };
    assert!(render_to_buffer(&ctx, 100, 30).contains("Dictionary Candidates"));

    let edit_modal = ActiveModal::EditReading {
        buffer: "てすと".to_string(),
    };
    let ctx_edit = DashboardRenderContext {
        modal: &edit_modal,
        ..ctx
    };
    assert!(render_to_buffer(&ctx_edit, 100, 30).contains("Edit Reading"));
}

#[test]
fn test_report_key_saves_without_skipping_and_deduplicates() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let report_path = dir.path().join("reports.jsonl");
    let cand = dummy_candidate();
    let mut dict_info = dummy_dict_info();
    let mut p = DashboardParams {
        card_index: 0,
        total_cards: 10,
        mined_count: 0,
        known_count: 0,
        skipped_count: 0,
        ignored_count: 0,
        cand: &cand,
        dict_info: &mut dict_info,
        ai_suggestion: Some("Suggested gloss"),
        ai_parsing_warning: Some("Clipped fragment misparsed"),
        is_ai_selected: true,
        ai_translation_natural: Some("Natural"),
        ai_translation_literal: Some("Literal"),
        audio_path: None,
        report_path: Some(&report_path),
        all_candidates: Vec::new(),
        example_meta: default_test_meta(),
        report_example: None,
        editable_current: None,
        editable_baseline: None,
        updated_reading: None,
        selected_candidate: None,
    };
    let mut state = DashboardState {
        modal: ActiveModal::None,
        audio_child: None,
        audio_playing: false,
        report_status: None,
        dirty: false,
    };

    assert!(handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('b')).is_none());
    assert_eq!(state.report_status, Some(ReportStatus::Saved));
    assert!(handle_main_dashboard_key(&mut p, &mut state, KeyCode::Char('B')).is_none());
    assert_eq!(state.report_status, Some(ReportStatus::AlreadyReported));

    let entries = crate::reports::read_reports(&report_path)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].sentence, "テスト文");
    assert_eq!(
        entries[0].tokenizer_warning.as_deref(),
        Some("Clipped fragment misparsed")
    );
    Ok(())
}
