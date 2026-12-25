pub mod render;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::time::Duration;

use crate::ui::kit::TerminalGuard;
use render::render_home;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeAction {
    Mine,
    Queue,
    Explore,
    Inspect,
    Bundles,
    Vocabulary,
    Sync,
    Reports,
    Settings,
    Doctor,
    Update,
    Quit,
}

impl HomeAction {
    pub const ALL: [Self; 12] = [
        Self::Mine,
        Self::Queue,
        Self::Explore,
        Self::Inspect,
        Self::Bundles,
        Self::Vocabulary,
        Self::Sync,
        Self::Reports,
        Self::Settings,
        Self::Doctor,
        Self::Update,
        Self::Quit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mine => "Mine Episode",
            Self::Queue => "MPV Queue",
            Self::Explore => "Explore Subtitles",
            Self::Inspect => "Inspect Lines",
            Self::Bundles => "Bundle Manager",
            Self::Vocabulary => "Vocabulary",
            Self::Sync => "Sync to Anki",
            Self::Reports => "Reports",
            Self::Settings => "Settings",
            Self::Doctor => "Doctor",
            Self::Update => "Check Update",
            Self::Quit => "Quit",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Mine => "Pick videos, subtitles, or .koto bundles. Runs episode-only Codex / agy review, then mines i+1 cards.",
            Self::Queue => "Open saved Shift+Q mpv timestamps in the ±10s split-pane browser with audio preview and explicit keep-in-queue mining.",
            Self::Explore => "Browse every subtitle line sorted from i+0 to i+n difficulty and hand-pick words to mine.",
            Self::Inspect => "Search and step through subtitle lines while previewing original audio segments.",
            Self::Bundles => "Inspect recorded .koto archives, reclaim space by cleaning source videos, or prune missing records.",
            Self::Vocabulary => "Review and remove words from your known, mined, or ignored word lists.",
            Self::Sync => "Push locally mined cards and media to Anki via AnkiConnect.",
            Self::Reports => "Browse or delete individual reports created during mining sessions.",
            Self::Settings => "Configure AI provider, AnkiConnect, bundle storage, card limits, and review settings.",
            Self::Doctor => "Check tools, dictionaries, storage and Anki setup. No repairs or AI requests.",Self::Update => "Check GitHub Releases and upgrade kotonoha in place.",
            Self::Quit => "Exit kotonoha cleanly.",
        }
    }

    pub fn badge(self, stats: &HomeStats) -> Option<(String, bool)> {
        match self {
            Self::Queue if stats.queue_count > 0 => {
                Some((format!("{} pending", stats.queue_count), true))
            }
            Self::Sync if stats.unsynced_count > 0 => {
                Some((format!("{} queued", stats.unsynced_count), true))
            }
            Self::Reports if stats.reports_count > 0 => {
                Some((format!("{} flagged", stats.reports_count), true))
            }
            Self::Bundles if stats.bundle_count > 0 => {
                Some((format!("{}", stats.bundle_count), false))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct HomeStats {
    pub version: String,
    pub anki_connected: bool,
    pub ai_label: String,
    pub queue_count: usize,
    pub unsynced_count: usize,
    pub known_count: usize,
    pub mined_count: usize,
    pub ignored_count: usize,
    pub bundle_count: usize,
    pub reports_count: usize,
    pub status_message: Option<String>,
}

pub fn run_home_hub(stats: &HomeStats, initial_idx: usize) -> Result<(HomeAction, usize)> {
    let _guard = TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut selected = initial_idx.min(HomeAction::ALL.len() - 1);
    let mut dirty = true;

    loop {
        if dirty {
            terminal.draw(|frame| render_home(frame, stats, selected))?;
            dirty = false;
        }
        if !event::poll(Duration::from_millis(50))? {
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
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Ok((HomeAction::Quit, selected));
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Ok((HomeAction::Quit, selected)),
            KeyCode::Up | KeyCode::Char('k') => selected = selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                selected = (selected + 1).min(HomeAction::ALL.len() - 1);
            }
            KeyCode::Char('D' | 'd') => return Ok((HomeAction::Doctor, 9)),
            KeyCode::Enter => return Ok((HomeAction::ALL[selected], selected)),
            KeyCode::Char(c) if ('1'..='9').contains(&c) => {
                let idx = (c as usize) - ('1' as usize);
                return Ok((HomeAction::ALL[idx], idx));
            }
            _ => {}
        }
    }
}
