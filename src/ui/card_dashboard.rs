pub mod audio_editor;
pub mod editor;
pub mod footer;
pub mod grammar_view;
pub mod help;
mod keys;
pub mod modal;
pub mod online_browser;
pub mod panes;
pub mod render;
pub mod theme;

#[cfg(test)]
mod quality_tests;
#[cfg(test)]
mod tests;

use anyhow::Result;
#[cfg(test)]
use crossterm::event::{KeyCode, KeyModifiers};
use crossterm::{
    event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::dict::LookupResult;
use crate::domain::DraftEditableFields;
use crate::media::MediaExtractor;
use crate::miner::CandidateSentence;
use keys::handle_dashboard_key;
#[cfg(test)]
use keys::handle_main_dashboard_key;
use modal::ActiveModal;
pub use render::ExampleViewMeta;
use render::{render_dashboard, DashboardRenderContext};

#[derive(Debug, Clone)]
pub enum DashboardAction {
    Mine,
    Skip,
    Known,
    UnmarkKnown,
    Ignore,
    Undo,
    NextExample,
    PrevExample,
    OpenOnlineSearch,
    OpenAudioEditor,
    OpenGrammar,
    ApplyEdits(DraftEditableFields),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportStatus {
    Saved,
    AlreadyReported,
    Failed,
}

pub struct DashboardParams<'a> {
    pub card_index: usize,
    pub total_cards: usize,
    pub mined_count: usize,
    pub known_count: usize,
    pub skipped_count: usize,
    pub ignored_count: usize,
    pub cand: &'a CandidateSentence,
    pub dict_info: &'a mut LookupResult,
    pub ai_suggestion: Option<&'a str>,
    pub ai_parsing_warning: Option<&'a str>,
    pub is_ai_selected: bool,
    pub ai_translation_natural: Option<&'a str>,
    pub ai_translation_literal: Option<&'a str>,
    pub audio_path: Option<&'a Path>,
    pub report_path: Option<&'a Path>,
    pub all_candidates: Vec<LookupResult>,
    pub example_meta: ExampleViewMeta,
    pub report_example: Option<&'a crate::domain::SentenceExample>,
    pub editable_current: Option<DraftEditableFields>,
    pub editable_baseline: Option<DraftEditableFields>,
    pub updated_reading: Option<String>,
    pub selected_candidate: Option<LookupResult>,
}

struct DashboardState {
    modal: ActiveModal,
    audio_child: Option<std::process::Child>,
    audio_playing: bool,
    report_status: Option<ReportStatus>,
    dirty: bool,
}

impl Drop for DashboardState {
    fn drop(&mut self) {
        kill_and_reap(&mut self.audio_child);
    }
}

pub struct DashboardTerminalGuard;

impl Drop for DashboardTerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableBracketedPaste, LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}

pub fn enter_dashboard_terminal() -> Result<(
    Terminal<CrosstermBackend<io::Stdout>>,
    DashboardTerminalGuard,
)> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    if let Err(err) = execute!(stdout, EnterAlternateScreen, EnableBracketedPaste) {
        let _ = disable_raw_mode();
        return Err(err.into());
    }
    let guard = DashboardTerminalGuard;
    let terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    Ok((terminal, guard))
}

pub fn kill_and_reap(child: &mut Option<std::process::Child>) {
    if let Some(mut proc) = child.take() {
        let _ = proc.kill();
        let _ = proc.wait();
    }
}

fn poll_dashboard_action(
    p: &mut DashboardParams<'_>,
    state: &mut DashboardState,
) -> Result<Option<DashboardAction>> {
    if !event::poll(Duration::from_millis(100))? {
        return Ok(None);
    }
    match event::read()? {
        Event::Resize(_, _) => {
            state.dirty = true;
            Ok(None)
        }
        Event::Paste(text) => {
            if let ActiveModal::EditCard { ref mut editor } = state.modal {
                editor.insert_str(&text);
                state.dirty = true;
            } else if let ActiveModal::EditReading { ref mut buffer } = state.modal {
                buffer.push_str(&text.replace(['\r', '\n'], ""));
                state.dirty = true;
            }
            Ok(None)
        }
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            state.dirty = true;
            Ok(handle_dashboard_key(p, state, key.code, key.modifiers))
        }
        _ => Ok(None),
    }
}

fn build_render_ctx<'a>(
    p: &'a DashboardParams<'a>,
    state: &'a DashboardState,
) -> DashboardRenderContext<'a> {
    DashboardRenderContext {
        card_index: p.card_index,
        total_cards: p.total_cards,
        mined_count: p.mined_count,
        known_count: p.known_count,
        skipped_count: p.skipped_count,
        ignored_count: p.ignored_count,
        cand: p.cand,
        dict_info: p.dict_info,
        ai_suggestion: p.ai_suggestion,
        ai_parsing_warning: p.ai_parsing_warning,
        is_ai_selected: p.is_ai_selected,
        ai_translation_natural: p.ai_translation_natural,
        ai_translation_literal: p.ai_translation_literal,
        audio_playing: state.audio_playing,
        report_status: state.report_status.as_ref(),
        example_meta: &p.example_meta,
        modal: &state.modal,
    }
}

pub fn run_card_dashboard_on(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    p: &mut DashboardParams<'_>,
    autoplay: bool,
) -> Result<DashboardAction> {
    let report_status = p
        .report_path
        .filter(|path| {
            crate::reports::is_reported(
                path,
                &p.cand.video_path,
                p.cand.sentence.index,
                &p.cand.target_word,
            )
        })
        .map(|_| ReportStatus::AlreadyReported);
    let audio_child = if autoplay {
        p.audio_path.and_then(MediaExtractor::play_preview_audio)
    } else {
        None
    };
    let audio_playing = audio_child.is_some();
    let mut state = DashboardState {
        modal: ActiveModal::None,
        audio_child,
        audio_playing,
        report_status,
        dirty: true,
    };

    loop {
        if state.dirty {
            terminal.draw(|f| render_dashboard(f, &build_render_ctx(p, &state)))?;
            state.dirty = false;
        }
        if let Some(action) = poll_dashboard_action(p, &mut state)? {
            kill_and_reap(&mut state.audio_child);
            return Ok(action);
        }
        if state
            .audio_child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            state.audio_child = None;
            state.audio_playing = false;
            state.dirty = true;
        }
    }
}
