use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame, Terminal,
};
use std::io;
use std::time::Duration;

use super::chrome::{centered_rect, render_too_small};
use super::TerminalGuard;
use crate::ui::theme::Theme;

pub struct ConfirmSpec<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub default_yes: bool,
}

pub struct TextSpec<'a> {
    pub title: &'a str,
    pub prompt: &'a str,
    pub default_value: &'a str,
    pub masked: bool,
}

pub fn run_confirm(spec: &ConfirmSpec<'_>) -> Result<bool> {
    let _guard = TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut yes_selected = spec.default_yes;
    let mut dirty = true;

    loop {
        if dirty {
            terminal.draw(|frame| render_confirm(frame, spec, yes_selected))?;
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
            return Ok(false);
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => return Ok(false),
            KeyCode::Char('y') | KeyCode::Char('Y') => return Ok(true),
            KeyCode::Left
            | KeyCode::Right
            | KeyCode::Tab
            | KeyCode::Char('h')
            | KeyCode::Char('l') => yes_selected = !yes_selected,
            KeyCode::Enter => return Ok(yes_selected),
            _ => {}
        }
    }
}

pub fn render_confirm(frame: &mut Frame<'_>, spec: &ConfirmSpec<'_>, yes_selected: bool) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(Theme::BG)), area);
    if render_too_small(frame, area) {
        return;
    }
    let modal = centered_rect(area, 68, 72, 10);
    frame.render_widget(Clear, modal);
    let block = Block::default()
        .title(Span::styled(
            format!(" {} ", spec.title),
            Theme::title(true),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(true))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(2)])
        .split(inner);
    frame.render_widget(
        Paragraph::new(format!("\n {}", spec.message))
            .style(Style::default().fg(Theme::TEXT))
            .wrap(Wrap { trim: false }),
        chunks[0],
    );
    let yes_style = if yes_selected {
        Theme::pill(Theme::GREEN)
    } else {
        Style::default().fg(Theme::SUBTEXT)
    };
    let no_style = if !yes_selected {
        Theme::pill(Theme::RED)
    } else {
        Style::default().fg(Theme::SUBTEXT)
    };
    let buttons = Line::from(vec![
        Span::styled("  Yes  ", yes_style),
        Span::raw("    "),
        Span::styled("  No  ", no_style),
    ]);
    frame.render_widget(
        Paragraph::new(buttons).alignment(Alignment::Center),
        chunks[1],
    );
}

pub fn run_text_input(spec: &TextSpec<'_>) -> Result<Option<String>> {
    let _guard = TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut value = spec.default_value.to_string();
    let mut dirty = true;

    loop {
        if dirty {
            terminal.draw(|frame| render_text_input(frame, spec, &value))?;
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
            return Ok(None);
        }
        match key.code {
            KeyCode::Esc => return Ok(None),
            KeyCode::Enter => return Ok(Some(value)),
            KeyCode::Backspace => {
                value.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                value.clear();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                value.push(c);
            }
            _ => {}
        }
    }
}

pub fn render_text_input(frame: &mut Frame<'_>, spec: &TextSpec<'_>, value: &str) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(Theme::BG)), area);
    if render_too_small(frame, area) {
        return;
    }
    let modal = centered_rect(area, 72, 76, 10);
    frame.render_widget(Clear, modal);
    let block = Block::default()
        .title(Span::styled(
            format!(" {} ", spec.title),
            Theme::title(true),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(true))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(format!(" {}", spec.prompt)).style(Style::default().fg(Theme::SUBTEXT)),
        chunks[0],
    );
    render_value(frame, chunks[1], value, spec.masked);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Enter", Theme::key_style()),
            Span::styled(" save  ", Theme::desc_style()),
            Span::styled("Ctrl+U", Theme::key_style()),
            Span::styled(" clear  ", Theme::desc_style()),
            Span::styled("Esc", Theme::key_style()),
            Span::styled(" cancel", Theme::desc_style()),
        ])),
        chunks[2],
    );
}

fn render_value(frame: &mut Frame<'_>, area: ratatui::layout::Rect, value: &str, masked: bool) {
    let shown = if masked && !value.is_empty() {
        format!("{}_", "•".repeat(value.chars().count()))
    } else {
        format!("{value}_")
    };
    let input_box = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::CYAN))
        .style(Style::default().bg(Theme::SURFACE));
    frame.render_widget(
        Paragraph::new(format!(" {shown}"))
            .style(
                Style::default()
                    .fg(Theme::TEXT)
                    .add_modifier(Modifier::BOLD),
            )
            .block(input_box),
        area,
    );
}
