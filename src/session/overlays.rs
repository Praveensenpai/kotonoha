mod audio;
mod grammar;
mod online;

use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;

pub type DashboardTerminal = Terminal<CrosstermBackend<io::Stdout>>;

pub use audio::run_audio_editor_overlay;
pub use grammar::run_grammar_overlay;
pub use online::{run_online_browser_overlay, OnlineOverlayDeps, OnlineOverlayResult};
