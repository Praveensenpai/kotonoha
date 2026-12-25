use super::*;
use crate::ui::queue::render::render_queue_browser;
use crate::ui::queue::state::{
    filter_window_lines, format_offset, pick_initial_line, QueueFocus, WordStatus,
};
use crate::ui::queue::words::cue_offset_ms;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};

fn sub(index: usize, start_ms: u64, end_ms: u64, text: &str) -> SubtitleSentence {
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

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn offsets_and_initial_selection_prefer_active_or_previous_line() {
    assert_eq!(cue_offset_ms(10_000, 13_000, 11_500), 0);
    assert_eq!(format_offset(0), "NOW");
    assert_eq!(cue_offset_ms(10_000, 12_000, 14_700), -2_700);
    assert_eq!(format_offset(-2_700), "-2.7s");
    assert_eq!(cue_offset_ms(16_000, 18_000, 14_100), 1_900);
    assert_eq!(format_offset(1_900), "+1.9s");

    // Mirrors real K-ON!! E22 @ 15:52.577 (952_577ms)
    let e22 = vec![
        sub(387, 942_861, 945_655, "卒業しちゃうんだなって"),
        sub(388, 946_948, 949_909, "みんな いなくなっちゃうんだなって…"),
        sub(389, 954_497, 956_791, "よしよし"),
        sub(390, 970_930, 972_891, "じゃあ 私 部活行くね"),
    ];
    let window = filter_window_lines(&e22, 952_577, 10_000);
    assert_eq!(window.len(), 3);
    let initial = pick_initial_line(&window);
    assert_eq!(window[initial].text, "みんな いなくなっちゃうんだなって…");
    assert_eq!(window[2].text, "よしよし");
}

#[test]
fn window_resize_and_e23_lines_show_surrounding_dialogue() {
    // Mirrors real K-ON!! E23 @ 22:08.660 (1_328_660ms)
    let e23 = vec![
        sub(
            563,
            1_318_239,
            1_321_158,
            "あれ？ 部室 なんか きれいになってませんか？",
        ),
        sub(
            564,
            1_321_242,
            1_323_953,
            "あずにゃん やっと気づいてくれた！",
        ),
        sub(565, 1_324_036, 1_325_579, "制服 汚れてます"),
        sub(566, 1_325_663, 1_326_831, "えっ うわ～"),
    ];
    let tight = filter_window_lines(&e23, 1_328_660, 5_000);
    assert_eq!(tight.len(), 3);
    assert_eq!(tight[0].text, "あずにゃん やっと気づいてくれた！");
    assert_eq!(tight[1].text, "制服 汚れてます");
    assert_eq!(tight[2].text, "えっ うわ～");

    let wide = filter_window_lines(&e23, 1_328_660, 15_000);
    assert_eq!(wide.len(), 4);
}

#[test]
fn word_pane_includes_unknown_known_and_optional_non_content_tokens() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let subs = vec![sub(1, 10_000, 12_000, "明日新しい本を読む。")];
    let known = HashSet::from(["明日".to_string()]);
    let ignored = HashSet::new();
    let mined = HashSet::new();
    let filters = WordFilterContext {
        known: &known,
        ignored: &ignored,
        mined: &mined,
    };
    let meta = QueueViewMeta {
        entry_idx: 0,
        total_entries: 1,
        title: "Show E01".to_string(),
        file_name: "Show E01.mkv".to_string(),
        timestamp_ms: 11_000,
        has_subtitle: true,
        banner: None,
    };
    let mut state = QueueBrowserState::build_with_cursor(
        meta,
        &subs,
        &tokenizer,
        &filters,
        &QueueCursor::default(),
    );
    let content_words = state.current_words();
    assert!(content_words
        .iter()
        .any(|w| w.lemma == "明日" && w.status == WordStatus::Known));
    assert!(content_words[0].status == WordStatus::Unknown);
    let content_len = content_words.len();

    assert!(matches!(
        state.handle_key(press(KeyCode::Char('t'))),
        QueueAction::Continue
    ));
    assert!(state.current_words().len() >= content_len);

    // Selecting line -> Enter moves to Words -> Enter emits Mine action without removing entry
    assert!(matches!(
        state.handle_key(press(KeyCode::Enter)),
        QueueAction::Continue
    ));
    assert_eq!(state.focus, QueueFocus::Words);
    let action = state.handle_key(press(KeyCode::Enter));
    assert!(matches!(action, QueueAction::Mine { sub_index: 0, .. }));
}

#[test]
fn headless_render_displays_layout_and_handles_small_terminals() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let subs = vec![
        sub(1, 946_948, 949_909, "みんな いなくなっちゃうんだなって…"),
        sub(2, 954_497, 956_791, "よしよし"),
    ];
    let known = HashSet::from(["みんな".to_string()]);
    let ignored = HashSet::new();
    let mined = HashSet::new();
    let filters = WordFilterContext {
        known: &known,
        ignored: &ignored,
        mined: &mined,
    };
    let meta = QueueViewMeta {
        entry_idx: 0,
        total_entries: 2,
        title: "K-ON!! E22".to_string(),
        file_name: "K-ON!! - E22.mkv".to_string(),
        timestamp_ms: 952_577,
        has_subtitle: true,
        banner: Some("Done with \"いなくなる\". Mine more?".to_string()),
    };
    let mut state = QueueBrowserState::build_with_cursor(
        meta,
        &subs,
        &tokenizer,
        &filters,
        &QueueCursor::default(),
    );

    let backend = TestBackend::new(100, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            let _ = render_queue_browser(frame, &mut state);
        })
        .expect("draw");
    let rendered: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .filter(|s| !s.is_empty())
        .collect();
    let normalized = rendered.replace("  ", " ");
    assert!(normalized.contains("Queue 1/2"));
    assert!(normalized.contains("±10s"));
    assert!(normalized.contains("Done with"));
    assert!(normalized.contains("Mine more?"));

    check_small_queue(&mut state);
}
fn check_small_queue(state: &mut QueueBrowserState) {
    let tiny = TestBackend::new(50, 10);
    let mut tiny_term = Terminal::new(tiny).expect("tiny terminal");
    tiny_term
        .draw(|frame| {
            let _ = render_queue_browser(frame, state);
        })
        .expect("tiny draw");
    let tiny_text: String = tiny_term
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(tiny_text.contains("Terminal too small"));
}

#[test]
fn build_queue_candidate_preserves_video_path_and_target() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let subs = vec![
        sub(1, 1_000, 3_000, "明日新しい本を読む。"),
        sub(2, 3100, 4000, "本当？"),
    ];
    let known = HashSet::from(["明日".to_string()]);
    let ignored = HashSet::new();
    let video = PathBuf::from("/anime/test.mkv");

    let cand = build_queue_candidate(&subs, 0, &video, ("本", &tokenizer, &known, &ignored))
        .expect("candidate");
    assert_eq!(cand.target_word, "本");
    assert_eq!(cand.sentence.text, "明日新しい本を読む。");
    assert_eq!(cand.video_path, video);
    assert_eq!(cand.after_context, vec!["本当？"]);
}
