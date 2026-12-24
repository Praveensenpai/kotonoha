pub mod chrome;
pub mod input;
pub mod multi;
pub mod select;

use anyhow::Result;
use crossterm::{
    cursor::Show,
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io;

pub use chrome::{
    pad_width, render_footer, render_header, render_too_small, truncate_width, HeaderPill,
};
pub use input::{run_confirm, run_text_input, ConfirmSpec, TextSpec};
pub use multi::{run_multi_select, MultiSelectItem, MultiSelectSpec};
pub use select::{run_select, SelectItem, SelectSpec};

pub struct TerminalGuard;

impl TerminalGuard {
    pub fn new() -> Result<Self> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
    }
}
