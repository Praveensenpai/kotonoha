pub mod render;
pub mod state;
pub mod words;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::path::Path;
use std::process::Child;
use std::time::Duration;

use crate::media::MediaExtractor;
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;
use crate::ui::kit::TerminalGuard;

use render::render_queue_browser;
pub use state::{QueueAction, QueueBrowserState, QueueCursor, QueueViewMeta, WordFilterContext};

fn stop_audio(child: &mut Option<Child>) {
    if let Some(mut proc) = child.take() {
        let _ = proc.kill();
        let _ = proc.wait();
    }
}

pub struct QueueBrowserContext<'a> {
    pub subs: &'a [SubtitleSentence],
    pub tokenizer: &'a JapaneseTokenizer,
    pub filters: &'a WordFilterContext<'a>,
    pub video_path: Option<&'a Path>,
}

pub fn run_queue_browser(
    state: &mut QueueBrowserState,
    ctx: &QueueBrowserContext<'_>,
) -> Result<QueueAction> {
    let _guard = TerminalGuard::new()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    let mut audio_child: Option<Child> = None;
    let mut dirty = true;

    let action = loop {
        if dirty {
            terminal.draw(|frame| {
                let _ = render_queue_browser(frame, state);
            })?;
            dirty = false;
        }
        if !event::poll(Duration::from_millis(60))? {
            continue;
        }
        let key = match event::read()? {
            Event::Resize(_, _) => {
                dirty = true;
                continue;
            }
            Event::Key(key) if key.kind == KeyEventKind::Press => key,
            _ => continue,
        };

        dirty = true;
        let step = handle_browser_key(state, ctx, key, &mut audio_child);
        if !matches!(step, QueueAction::Continue) {
            break step;
        }
    };

    stop_audio(&mut audio_child);
    Ok(action)
}

fn handle_browser_key(
    state: &mut QueueBrowserState,
    ctx: &QueueBrowserContext<'_>,
    key: crossterm::event::KeyEvent,
    audio_child: &mut Option<Child>,
) -> QueueAction {
    if matches!(key.code, KeyCode::Char('+') | KeyCode::Char('=')) {
        if state.adjust_window(true) {
            let keep = state.current_line().map(|l| l.sub_index);
            state.refresh_lines(ctx.subs, ctx.tokenizer, ctx.filters, keep);
        }
        return QueueAction::Continue;
    }
    if key.code == KeyCode::Char('-') {
        if state.adjust_window(false) {
            let keep = state.current_line().map(|l| l.sub_index);
            state.refresh_lines(ctx.subs, ctx.tokenizer, ctx.filters, keep);
        }
        return QueueAction::Continue;
    }
    match state.handle_key(key) {
        QueueAction::PlayAudio { start_ms, end_ms } => {
            stop_audio(audio_child);
            if let Some(vp) = ctx.video_path {
                *audio_child = MediaExtractor::play_subtitle_segment(vp, start_ms, end_ms);
            }
            QueueAction::Continue
        }
        other => other,
    }
}
