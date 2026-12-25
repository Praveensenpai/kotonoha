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
    centered_rect, pad_width, render_footer, render_header, render_too_small, truncate_width,
    HeaderPill,
};
pub use input::{run_confirm, run_text_input, ConfirmSpec, TextSpec};
pub use multi::{run_multi_select, MultiSelectItem, MultiSelectSpec};
pub use select::{run_select, run_select_live, SelectItem, SelectSpec};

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

#[derive(Default)]
pub struct Scroll {
    offset: u16,
    page: u16,
}

impl Scroll {
    pub fn move_by(&mut self, forward: bool, page: bool) {
        let distance = if page { self.page.max(1) } else { 1 };
        self.offset = if forward {
            self.offset.saturating_add(distance)
        } else {
            self.offset.saturating_sub(distance)
        };
    }

    pub fn draw(
        &mut self,
        frame: &mut ratatui::Frame<'_>,
        area: ratatui::layout::Rect,
        body: ratatui::widgets::Paragraph<'_>,
    ) {
        let height = body.line_count(area.width);
        self.page = area.height.saturating_sub(2);
        self.offset = self.offset.min(
            height
                .saturating_sub(area.height as usize)
                .min(u16::MAX as usize) as u16,
        );
        frame.render_widget(body.scroll((self.offset, 0)), area);
    }
}

pub fn panel(title: impl Into<String>, active: bool) -> ratatui::widgets::Block<'static> {
    use super::theme::Theme;
    ratatui::widgets::Block::bordered()
        .border_type(ratatui::widgets::BorderType::Rounded)
        .title(ratatui::text::Span::styled(
            format!(" {} ", title.into()),
            Theme::title(active),
        ))
        .border_style(Theme::border(active))
        .style(
            ratatui::style::Style::default()
                .bg(Theme::CARD_BG)
                .fg(Theme::TEXT),
        )
}

pub fn read_key() -> Result<Option<crossterm::event::KeyCode>> {
    use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
    loop {
        match event::read()? {
            Event::Resize(_, _) => return Ok(None),
            Event::Key(key)
                if key.kind == KeyEventKind::Press
                    && key.modifiers.contains(KeyModifiers::CONTROL)
                    && key.code == KeyCode::Char('c') =>
            {
                return Ok(Some(KeyCode::Esc))
            }
            Event::Key(key) if key.kind == KeyEventKind::Press => return Ok(Some(key.code)),
            _ => {}
        }
    }
}
