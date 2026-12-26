use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};

use super::home::{render::render_home, HomeStats};
use super::kit::input::{render_confirm, render_text_input, ConfirmSpec, TextSpec};
use super::kit::multi::{render_multi, MultiSelectItem, MultiSelectSpec, MultiSelectState};
use super::kit::select::{render_select, SelectItem, SelectSpec};
use super::theme::Theme;

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}

#[test]
fn home_hub_renders_status_pills_and_small_fallback() {
    let stats = HomeStats {
        version: "0.6.0".to_string(),
        anki_connected: false,
        ai_label: "AGY gemini-helium-medium".to_string(),
        queue_count: 2,
        unsynced_count: 3,
        known_count: 1500,
        mined_count: 250,
        ignored_count: 42,
        bundle_count: 8,
        reports_count: 1,
        status_message: None,
    };
    let mut term = Terminal::new(TestBackend::new(108, 28)).expect("terminal");
    term.draw(|f| render_home(f, &stats, 0)).expect("draw");
    let text = buffer_text(&term);
    assert!(text.contains("kotonoha v0.6.0"));
    assert!(text.contains("Anki: Offline"));
    assert!(text.contains("Queue: 2"));
    assert!(text.contains("Mine Episode"));
    assert!(text.contains("1500"));

    let mut tiny = Terminal::new(TestBackend::new(50, 10)).expect("tiny");
    tiny.draw(|f| render_home(f, &stats, 0)).expect("tiny draw");
    assert!(buffer_text(&tiny).contains("Terminal too small"));
}

#[test]
fn kit_select_confirm_and_masked_input_render_cleanly() {
    let items = vec![
        SelectItem::simple("Codex").with_badge("quota", Theme::CYAN),
        SelectItem::simple("agy").with_badge("streaming", Theme::LAVENDER),
    ];
    let spec = SelectSpec {
        title: "Subtitle Review",
        subtitle: "2 episodes remaining (E22, E23)",
        help: "Esc skips.",
        items: &items,
        default_idx: 0,
    };
    let mut scroll = 0;
    let mut term = Terminal::new(TestBackend::new(90, 20)).expect("terminal");
    term.draw(|f| render_select(f, &spec, 0, &mut scroll))
        .expect("draw select");
    let text = buffer_text(&term);
    assert!(text.contains("Subtitle Review"));
    assert!(text.contains("Codex"));
    assert!(text.contains("agy"));

    let cspec = ConfirmSpec {
        title: "Confirm",
        message: "Move 2 bundles to trash?",
        default_yes: false,
    };
    term.draw(|f| render_confirm(f, &cspec, false))
        .expect("draw confirm");
    assert!(buffer_text(&term).contains("Move 2 bundles to trash?"));

    let tspec = TextSpec {
        title: "API Key",
        prompt: "Enter key:",
        default_value: "",
        masked: true,
    };
    term.draw(|f| render_text_input(f, &tspec, "secret"))
        .expect("draw input");
    let masked = buffer_text(&term);
    assert!(!masked.contains("secret"));
    assert!(masked.contains("••••••"));
}

#[test]
fn kit_multi_select_filters_toggles_and_renders() {
    let mut items = vec![
        MultiSelectItem::new("alpha", "10x", Theme::CYAN),
        MultiSelectItem::new("beta", "5x", Theme::CYAN),
    ];
    let mut state = MultiSelectState::new(items.len());
    state.handle_key(
        KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE),
        &mut items,
    );
    assert_eq!(state.filtered, vec![1]);
    state.handle_key(
        KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE),
        &mut items,
    );
    assert!(items[1].checked && !items[0].checked);

    let spec = MultiSelectSpec {
        title: "Bootstrap",
        subtitle: "Pick known words",
        items: &mut items,
    };
    let mut term = Terminal::new(TestBackend::new(90, 20)).expect("terminal");
    term.draw(|f| render_multi(f, &spec, &mut state))
        .expect("draw multi");
    let text = buffer_text(&term);
    assert!(text.contains("1/2 selected"));
    assert!(text.contains("beta"));
}
