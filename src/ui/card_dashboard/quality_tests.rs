use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};

use super::audio_editor::{
    handle_audio_editor_key, render_audio_editor, AudioEditorOutcome, AudioEditorState,
};
use super::editor::{handle_editor_key, render_card_editor, CardEditorState, EditorOutcome};
use super::grammar_view::{
    handle_grammar_key, render_grammar_view, GrammarViewOutcome, GrammarViewState,
};
use super::help::render_help_modal;
use super::online_browser::{
    handle_online_browser_key, render_online_browser, OnlineBrowserOutcome, OnlineBrowserState,
};
use super::render::{render_dashboard, DashboardRenderContext, ExampleViewMeta};
use super::*;
use crate::ai::grammar::{GrammarBreakdown, GrammarPattern, GrammarToken};
use crate::config::AudioEditorSettings;
use crate::dict::LookupResult;
use crate::domain::{AudioBoundaries, DraftEditableFields};
use crate::miner::CandidateSentence;
use crate::srt::SubtitleSentence;
use std::path::PathBuf;

fn sample_cand() -> CandidateSentence {
    CandidateSentence {
        sentence: SubtitleSentence {
            index: 1,
            start_ms: 1000,
            end_ms: 3500,
            text: "まだ諦めるには早いよ。".to_string(),
            actor: Some("ヒロイン".to_string()),
            video_path: Some(PathBuf::from("/anime/ep04.mkv")),
            review: None,
        },
        target_word: "諦める".to_string(),
        target_surface: "諦める".to_string(),
        target_reading: "あきらめる".to_string(),
        known_context_words: vec!["まだ".to_string(), "早い".to_string()],
        unknown_context_words: Vec::new(),
        ignored_context_words: Vec::new(),
        episode_freq: 2,
        density_tier: 2,
        quality_score: 0.92,
        video_path: PathBuf::from("/anime/ep04.mkv"),
        before_context: vec!["大丈夫？".to_string()],
        after_context: vec!["そうだね。".to_string()],
        series_title: Some("Sample Ep 04".to_string()),
    }
}

#[test]
fn card_editor_supports_unicode_japanese_kannada_paste_and_reset() {
    let base = DraftEditableFields {
        definition: "give up".to_string(),
        english_natural: "Too early to give up.".to_string(),
        english_literal: String::new(),
        kannada_natural: "ಬಿಟ್ಟುಕೊಡಲು ಬೇಗ".to_string(),
        kannada_literal: String::new(),
    };
    let mut ed = CardEditorState::new(base.clone(), base);
    assert_eq!(
        ed.active_field(),
        crate::domain::TranslationField::Definition
    );
    ed.insert_str(" / 諦める");
    ed.move_left();
    ed.backspace();
    assert!(ed.is_modified(0));
    assert!(matches!(
        handle_editor_key(&mut ed, KeyCode::Char('m'), KeyModifiers::SHIFT),
        EditorOutcome::Continue
    ));
    assert!(matches!(
        handle_editor_key(&mut ed, KeyCode::Tab, KeyModifiers::NONE),
        EditorOutcome::Continue
    ));
    assert_eq!(
        ed.active_field(),
        crate::domain::TranslationField::EnglishNatural
    );
    assert!(matches!(
        handle_editor_key(&mut ed, KeyCode::Char('r'), KeyModifiers::CONTROL),
        EditorOutcome::Continue
    ));
    assert!(!ed.is_modified(1));
    match handle_editor_key(&mut ed, KeyCode::Char('s'), KeyModifiers::CONTROL) {
        EditorOutcome::Apply(fields) => assert!(fields.kannada_natural.contains("ಬಿಟ್ಟು")),
        _ => panic!("expected Apply"),
    }
}

#[test]
fn audio_editor_and_grammar_and_online_controls() {
    let bounds = AudioBoundaries::for_local_cue(1000, 3000, 0.25);
    let mut ae = AudioEditorState::new(bounds, &AudioEditorSettings::default());
    handle_audio_editor_key(&mut ae, KeyCode::Left, KeyModifiers::SHIFT);
    assert_eq!(ae.working.start_offset_ms(), -500);
    handle_audio_editor_key(&mut ae, KeyCode::Tab, KeyModifiers::NONE);
    handle_audio_editor_key(&mut ae, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(ae.working.end_offset_ms(), 100);
    assert!(matches!(
        handle_audio_editor_key(&mut ae, KeyCode::Enter, KeyModifiers::NONE),
        AudioEditorOutcome::Apply(_)
    ));

    let mut gv = GrammarViewState::loading(
        "まだ諦めるには早いよ。".to_string(),
        "諦める".to_string(),
        false,
    );
    gv.loading = false;
    handle_grammar_key(&mut gv, KeyCode::Down);
    assert_eq!(gv.scroll, 1);
    assert!(matches!(
        handle_grammar_key(&mut gv, KeyCode::Char('r')),
        GrammarViewOutcome::Regenerate
    ));

    let mut ob = OnlineBrowserState::new(
        "諦める".to_string(),
        "あきらめる".to_string(),
        "諦める".to_string(),
    );
    ob.loading = false;
    ob.has_more = true;
    assert!(matches!(
        handle_online_browser_key(&mut ob, KeyCode::Char('l')),
        OnlineBrowserOutcome::LoadMore
    ));
    assert!(matches!(
        handle_online_browser_key(&mut ob, KeyCode::Esc),
        OnlineBrowserOutcome::Close
    ));
}

fn render_all_views_once(
    w: u16,
    h: u16,
    cand: &CandidateSentence,
    ctx: &DashboardRenderContext<'_>,
) {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("terminal");
    terminal
        .draw(|f| render_dashboard(f, ctx))
        .expect("draw dashboard");
    let base = DraftEditableFields {
        definition: "give up".to_string(),
        ..DraftEditableFields::default()
    };
    let ed = CardEditorState::new(base.clone(), base);
    terminal
        .draw(|f| render_card_editor(f, f.area(), "諦める", &cand.sentence.text, &ed))
        .expect("draw editor");
    let ae = AudioEditorState::new(
        AudioBoundaries::for_local_cue(1000, 3000, 0.25),
        &AudioEditorSettings::default(),
    );
    terminal
        .draw(|f| render_audio_editor(f, f.area(), "諦める", &cand.sentence.text, &ae))
        .expect("draw audio");
    let ob = OnlineBrowserState::new(
        "諦める".to_string(),
        "あきらめる".to_string(),
        "諦める".to_string(),
    );
    terminal
        .draw(|f| render_online_browser(f, f.area(), &ob))
        .expect("draw online");
    let mut gv = GrammarViewState::loading(cand.sentence.text.clone(), "諦める".to_string(), false);
    gv.loading = false;
    gv.explanation = Some(sample_grammar());
    terminal
        .draw(|f| render_grammar_view(f, f.area(), &gv))
        .expect("draw grammar");
    terminal
        .draw(|f| render_help_modal(f, f.area(), "Dashboard"))
        .expect("draw help");
}

fn sample_grammar() -> GrammarBreakdown {
    GrammarBreakdown {
        natural_translation: "It's still too early to give up.".to_string(),
        literal_translation: "As for giving up, it is still early.".to_string(),
        breakdown: vec![GrammarToken {
            surface: "まだ".to_string(),
            reading: "まだ".to_string(),
            meaning: "still".to_string(),
            role: "adverb".to_string(),
        }],
        patterns: vec![GrammarPattern {
            pattern: "には早い".to_string(),
            meaning: "too early to".to_string(),
            explanation: "evaluates timing".to_string(),
            jlpt: None,
        }],
        conjugations: Vec::new(),
        nuance: "Encouraging.".to_string(),
        register: "casual".to_string(),
        uncertainties: Vec::new(),
    }
}

#[test]
fn responsive_rendering_across_all_terminal_sizes_never_panics() {
    let cand = sample_cand();
    let dict = LookupResult {
        expression: "諦める".to_string(),
        reading: "あきらめる".to_string(),
        definition: "1. to give up; to abandon".to_string(),
        pitch_accent: "4".to_string(),
    };
    let meta = ExampleViewMeta {
        example_pos: 0,
        example_total: 3,
        source_label: "Sample Ep 04".to_string(),
        difficulty_label: "i+1".to_string(),
        undo_available: 2,
        audio_duration_label: Some("2.50s".to_string()),
        ..ExampleViewMeta::default()
    };
    let modal = ActiveModal::None;
    let ctx = DashboardRenderContext {
        card_index: 0,
        total_cards: 25,
        mined_count: 1,
        known_count: 2,
        skipped_count: 0,
        ignored_count: 0,
        cand: &cand,
        dict_info: &dict,
        ai_suggestion: None,
        ai_parsing_warning: None,
        is_ai_selected: false,
        ai_translation_natural: Some("It's still too early to give up."),
        ai_translation_literal: None,
        audio_playing: false,
        report_status: None,
        example_meta: &meta,
        modal: &modal,
    };

    for (w, h) in [
        (140, 42),
        (120, 32),
        (100, 28),
        (90, 24),
        (80, 20),
        (60, 14),
        (45, 10),
    ] {
        render_all_views_once(w, h, &cand, &ctx);
    }
}
