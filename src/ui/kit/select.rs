use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
    Frame, Terminal,
};
use std::io;
use std::time::Duration;

use super::chrome::{centered_rect, pad_width, render_too_small, truncate_width};
use super::TerminalGuard;
use crate::ui::theme::Theme;

#[derive(Debug, Clone)]
pub struct SelectItem {
    pub label: String,
    pub detail: String,
    pub badge: String,
    pub badge_color: Color,
    pub disabled: bool,
}

impl SelectItem {
    pub fn simple(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: String::new(),
            badge: String::new(),
            badge_color: Theme::SUBTEXT,
            disabled: false,
        }
    }

    pub fn with_badge(mut self, badge: impl Into<String>, color: Color) -> Self {
        self.badge = badge.into();
        self.badge_color = color;
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

pub struct SelectSpec<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub help: &'a str,
    pub items: &'a [SelectItem],
    pub default_idx: usize,
}

pub fn run_select(spec: &SelectSpec<'_>) -> Result<Option<usize>> {
    run_select_with_tick(spec, None)
}

enum SelectKeyAction {
    Continue,
    Pick(Option<usize>),
}

fn handle_select_key(
    key: crossterm::event::KeyEvent,
    items: &[SelectItem],
    selected: &mut usize,
) -> SelectKeyAction {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return SelectKeyAction::Pick(None);
    }
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => SelectKeyAction::Pick(None),
        KeyCode::Enter if !items[*selected].disabled => SelectKeyAction::Pick(Some(*selected)),
        KeyCode::Up | KeyCode::Char('k') => {
            *selected = selected.saturating_sub(1);
            SelectKeyAction::Continue
        }
        KeyCode::Down | KeyCode::Char('j') => {
            *selected = (*selected + 1).min(items.len() - 1);
            SelectKeyAction::Continue
        }
        KeyCode::Char(c @ '1'..='9') => {
            let idx = c as usize - '1' as usize;
            if idx < items.len() && !items[idx].disabled {
                SelectKeyAction::Pick(Some(idx))
            } else {
                SelectKeyAction::Continue
            }
        }
        _ => SelectKeyAction::Continue,
    }
}

pub fn run_select_live<F>(spec: &SelectSpec<'_>, mut on_tick: F) -> Result<Option<usize>>
where
    F: FnMut(&mut SelectItem),
{
    if spec.items.is_empty() {
        return Ok(None);
    }
    let mut items = spec.items.to_vec();
    let _guard = TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut selected = spec.default_idx.min(items.len() - 1);
    let mut scroll = 0usize;
    let mut dirty = true;
    let mut last_tick = std::time::Instant::now();

    loop {
        if last_tick.elapsed() >= Duration::from_secs(1) {
            items.iter_mut().for_each(&mut on_tick);
            last_tick = std::time::Instant::now();
            dirty = true;
        }
        if dirty {
            let live_spec = SelectSpec {
                items: &items,
                ..*spec
            };
            terminal.draw(|frame| render_select(frame, &live_spec, selected, &mut scroll))?;
            dirty = false;
        }
        if !event::poll(Duration::from_millis(120))? {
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
        if let SelectKeyAction::Pick(res) = handle_select_key(key, &items, &mut selected) {
            return Ok(res);
        }
    }
}

fn run_select_with_tick(spec: &SelectSpec<'_>, _unused: Option<()>) -> Result<Option<usize>> {
    if spec.items.is_empty() {
        return Ok(None);
    }
    let _guard = TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut selected = spec.default_idx.min(spec.items.len() - 1);
    let mut scroll = 0usize;
    let mut dirty = true;

    loop {
        if dirty {
            terminal.draw(|frame| render_select(frame, spec, selected, &mut scroll))?;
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
        if let SelectKeyAction::Pick(res) = handle_select_key(key, spec.items, &mut selected) {
            return Ok(res);
        }
    }
}

pub fn render_select(
    frame: &mut Frame<'_>,
    spec: &SelectSpec<'_>,
    selected: usize,
    scroll: &mut usize,
) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(Theme::BG)), area);
    if render_too_small(frame, area) {
        return;
    }
    let has_sub = !spec.subtitle.is_empty();
    let height = (spec.items.len() as u16 + if has_sub { 7 } else { 5 }).clamp(9, area.height - 2);
    let modal = centered_rect(area, 78, 86, height);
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
            Constraint::Length(if has_sub { 2 } else { 0 }),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .split(inner);

    if has_sub {
        frame.render_widget(
            Paragraph::new(format!(" {}", spec.subtitle))
                .style(Style::default().fg(Theme::SUBTEXT)),
            chunks[0],
        );
    }

    render_options(frame, chunks[1], spec, (selected, scroll));
    render_selection_help(frame, chunks[2], spec, selected);
}

fn select_row(item: &SelectItem, i: usize, active: bool, row_w: usize) -> Line<'static> {
    let bg = if active {
        Theme::SURFACE
    } else {
        Theme::CARD_BG
    };
    let badge_w = if item.badge.is_empty() {
        0
    } else {
        item.badge.len() + 2
    };
    let label_w = row_w.saturating_sub(8 + badge_w).max(8);
    let label = pad_width(&truncate_width(&item.label, label_w), label_w);
    let num = format!(" {} ", i + 1);
    let mut spans = vec![
        Span::styled(
            if active { "▎" } else { " " },
            Style::default().fg(Theme::PINK).bg(bg),
        ),
        Span::styled(num, Style::default().fg(Theme::MUTED).bg(bg)),
        Span::styled(
            label,
            Style::default()
                .fg(if item.disabled {
                    Theme::MUTED
                } else if active {
                    Theme::TEXT
                } else {
                    Theme::SUBTEXT
                })
                .bg(bg)
                .add_modifier(if active && !item.disabled {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ),
    ];
    if !item.badge.is_empty() {
        spans.push(Span::styled(
            format!(" {} ", item.badge),
            Style::default().fg(item.badge_color).bg(bg),
        ));
    }
    Line::from(spans)
}

fn render_selection_help(
    frame: &mut Frame<'_>,
    area: ratatui::layout::Rect,
    spec: &SelectSpec<'_>,
    selected: usize,
) {
    let row_w = area.width as usize;
    let detail = spec
        .items
        .get(selected)
        .map(|i| i.detail.as_str())
        .filter(|d| !d.is_empty())
        .unwrap_or(spec.help);
    let foot = vec![
        Line::from(Span::styled(
            format!(" {}", truncate_width(detail, row_w.saturating_sub(2))),
            Style::default().fg(Theme::CYAN),
        )),
        Line::from(vec![
            Span::styled(" j/k", Theme::key_style()),
            Span::styled(" move  ", Theme::desc_style()),
            Span::styled("1-9", Theme::key_style()),
            Span::styled(" jump  ", Theme::desc_style()),
            Span::styled("Enter", Theme::key_style()),
            Span::styled(" select  ", Theme::desc_style()),
            Span::styled("Esc", Theme::key_style()),
            Span::styled(" cancel", Theme::desc_style()),
        ]),
    ];
    frame.render_widget(Paragraph::new(foot), area);
}

fn render_options(
    frame: &mut Frame<'_>,
    area: ratatui::layout::Rect,
    spec: &SelectSpec<'_>,
    (selected, scroll): (usize, &mut usize),
) {
    let visible = area.height as usize;
    if selected < *scroll {
        *scroll = selected;
    } else if selected >= *scroll + visible.max(1) {
        *scroll = selected + 1 - visible.max(1);
    }

    let row_w = area.width as usize;
    let rows: Vec<Line<'_>> = spec
        .items
        .iter()
        .enumerate()
        .skip(*scroll)
        .take(visible)
        .map(|(i, item)| select_row(item, i, i == selected, row_w))
        .collect();
    frame.render_widget(Paragraph::new(rows), area);
}
