use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame, Terminal,
};
use std::io;
use std::time::Duration;

use super::chrome::{
    pad_width, render_footer, render_header, render_too_small, truncate_width, HeaderPill,
};
use super::TerminalGuard;
use crate::ui::theme::Theme;

#[derive(Debug, Clone)]
pub struct MultiSelectItem {
    pub label: String,
    pub meta: String,
    pub meta_color: Color,
    pub checked: bool,
}

impl MultiSelectItem {
    pub fn new(label: impl Into<String>, meta: impl Into<String>, meta_color: Color) -> Self {
        Self {
            label: label.into(),
            meta: meta.into(),
            meta_color,
            checked: false,
        }
    }
}

pub struct MultiSelectSpec<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub items: &'a mut [MultiSelectItem],
}

pub struct MultiSelectState {
    pub query: String,
    pub cursor: usize,
    pub scroll: usize,
    pub filtered: Vec<usize>,
}

impl MultiSelectState {
    pub fn new(len: usize) -> Self {
        Self {
            query: String::new(),
            cursor: 0,
            scroll: 0,
            filtered: (0..len).collect(),
        }
    }

    pub fn refilter(&mut self, items: &[MultiSelectItem]) {
        let q = self.query.trim().to_lowercase();
        self.filtered = items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                q.is_empty()
                    || item.label.to_lowercase().contains(&q)
                    || item.meta.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        self.cursor = self.cursor.min(self.filtered.len().saturating_sub(1));
        self.scroll = 0;
    }

    pub fn handle_key(&mut self, key: KeyEvent, items: &mut [MultiSelectItem]) -> Option<bool> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Some(false);
        }
        match key.code {
            KeyCode::Esc => return Some(false),
            KeyCode::Enter => return Some(true),
            KeyCode::Up => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Down => {
                self.cursor = (self.cursor + 1).min(self.filtered.len().saturating_sub(1));
            }
            KeyCode::Char(' ') => {
                if let Some(&idx) = self.filtered.get(self.cursor) {
                    items[idx].checked = !items[idx].checked;
                }
            }
            KeyCode::Backspace => {
                self.query.pop();
                self.refilter(items);
            }
            KeyCode::Char('a') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                for &idx in &self.filtered {
                    items[idx].checked = true;
                }
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                for &idx in &self.filtered {
                    items[idx].checked = false;
                }
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.query.push(c);
                self.refilter(items);
            }
            _ => {}
        }
        None
    }
}

pub fn run_multi_select(spec: &mut MultiSelectSpec<'_>) -> Result<Option<Vec<usize>>> {
    if spec.items.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let _guard = TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut state = MultiSelectState::new(spec.items.len());
    let mut dirty = true;

    loop {
        if dirty {
            terminal.draw(|frame| render_multi(frame, spec, &mut state))?;
            dirty = false;
        }
        if !event::poll(Duration::from_millis(50))? {
            continue;
        }
        match event::read()? {
            Event::Resize(_, _) => dirty = true,
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                dirty = true;
                if let Some(confirmed) = state.handle_key(key, spec.items) {
                    if !confirmed {
                        return Ok(None);
                    }
                    let out = spec
                        .items
                        .iter()
                        .enumerate()
                        .filter_map(|(i, it)| it.checked.then_some(i))
                        .collect();
                    return Ok(Some(out));
                }
            }
            _ => {}
        }
    }
}

pub fn render_multi(
    frame: &mut Frame<'_>,
    spec: &MultiSelectSpec<'_>,
    state: &mut MultiSelectState,
) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(Theme::BG)), area);
    if render_too_small(frame, area) {
        return;
    }
    let checked_count = spec.items.iter().filter(|i| i.checked).count();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(4),
            Constraint::Length(2),
        ])
        .split(area);

    let pills = vec![
        HeaderPill::new(
            format!("{checked_count}/{} selected", spec.items.len()),
            if checked_count > 0 {
                Theme::GREEN
            } else {
                Theme::OVERLAY
            },
        ),
        HeaderPill::new(format!("{} shown", state.filtered.len()), Theme::CYAN),
    ];
    render_header(frame, chunks[0], "SELECT", spec.title, &pills);

    let filter_block = Block::default()
        .title(Span::styled(" Filter ", Theme::title(true)))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(true))
        .style(Style::default().bg(Theme::CARD_BG));
    let filter_text = if state.query.is_empty() {
        Span::styled("Type to filter items…", Style::default().fg(Theme::MUTED))
    } else {
        Span::styled(
            format!("{}_", state.query),
            Style::default().fg(Theme::TEXT),
        )
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![Span::raw(" "), filter_text])).block(filter_block),
        chunks[1],
    );

    let list_block = Block::default()
        .title(Span::styled(
            format!(" {} ", spec.subtitle),
            Theme::title(false),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border(false))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = list_block.inner(chunks[2]);
    let visible = inner.height.max(1) as usize;
    if state.cursor < state.scroll {
        state.scroll = state.cursor;
    } else if state.cursor >= state.scroll + visible {
        state.scroll = state.cursor + 1 - visible;
    }

    let width = inner.width as usize;
    let rows: Vec<Line<'_>> = state
        .filtered
        .iter()
        .enumerate()
        .skip(state.scroll)
        .take(visible)
        .map(|(row_i, &item_i)| {
            let item = &spec.items[item_i];
            let active = row_i == state.cursor;
            let bg = if active {
                Theme::SURFACE
            } else {
                Theme::CARD_BG
            };
            let check = if item.checked { "[x]" } else { "[ ]" };
            let meta_w = if item.meta.is_empty() { 0 } else { 18 };
            let label_w = width.saturating_sub(7 + meta_w).max(10);
            let label = pad_width(&truncate_width(&item.label, label_w), label_w);
            let mut spans = vec![
                Span::styled(
                    if active { "▎" } else { " " },
                    Style::default().fg(Theme::PINK).bg(bg),
                ),
                Span::styled(
                    format!(" {check} "),
                    Style::default()
                        .fg(if item.checked {
                            Theme::GREEN
                        } else {
                            Theme::MUTED
                        })
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    label,
                    Style::default()
                        .fg(if active { Theme::TEXT } else { Theme::SUBTEXT })
                        .bg(bg)
                        .add_modifier(if active {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
            ];
            if !item.meta.is_empty() {
                spans.push(Span::styled(
                    format!(" {:>16}", truncate_width(&item.meta, 16)),
                    Style::default().fg(item.meta_color).bg(bg),
                ));
            }
            Line::from(spans)
        })
        .collect();
    frame.render_widget(Paragraph::new(rows).block(list_block), chunks[2]);

    render_footer(
        frame,
        chunks[3],
        spec.subtitle,
        Theme::CYAN,
        &[
            ("↑↓", "move"),
            ("Space", "toggle"),
            ("Ctrl+A", "all"),
            ("Ctrl+U", "clear"),
            ("Enter", "confirm"),
            ("Esc", "cancel"),
        ],
    );
}
