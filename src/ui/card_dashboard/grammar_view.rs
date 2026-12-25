use crossterm::event::KeyCode;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use super::theme::Theme;
use crate::ai::grammar::GrammarBreakdown;
use crate::ui::kit::centered_rect;

#[derive(Debug, Clone)]
pub struct GrammarViewState {
    pub sentence: String,
    pub target_word: String,
    pub explanation: Option<GrammarBreakdown>,
    pub model_used: Option<String>,
    pub from_cache: bool,
    pub loading: bool,
    pub refreshing: bool,
    pub error_msg: Option<String>,
    pub scroll: u16,
}

impl GrammarViewState {
    pub fn loading(sentence: String, target_word: String, refreshing: bool) -> Self {
        Self {
            sentence,
            target_word,
            explanation: None,
            model_used: None,
            from_cache: false,
            loading: true,
            refreshing,
            error_msg: None,
            scroll: 0,
        }
    }
}

pub enum GrammarViewOutcome {
    Continue,
    Regenerate,
    Close,
}

pub fn handle_grammar_key(state: &mut GrammarViewState, code: KeyCode) -> GrammarViewOutcome {
    match code {
        KeyCode::Esc => GrammarViewOutcome::Close,
        KeyCode::Up | KeyCode::Char('k') => {
            state.scroll = state.scroll.saturating_sub(1);
            GrammarViewOutcome::Continue
        }
        KeyCode::Down | KeyCode::Char('j') => {
            state.scroll = state.scroll.saturating_add(1);
            GrammarViewOutcome::Continue
        }
        KeyCode::PageUp => {
            state.scroll = state.scroll.saturating_sub(10);
            GrammarViewOutcome::Continue
        }
        KeyCode::PageDown => {
            state.scroll = state.scroll.saturating_add(10);
            GrammarViewOutcome::Continue
        }
        KeyCode::Char('r') | KeyCode::Char('R') if !state.loading => GrammarViewOutcome::Regenerate,
        _ => GrammarViewOutcome::Continue,
    }
}

fn build_explanation_lines(state: &GrammarViewState) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(vec![
        Span::styled("Sentence: ", Style::default().fg(Theme::SUBTEXT)),
        Span::styled(
            state.sentence.clone(),
            Style::default()
                .fg(Theme::TEXT)
                .add_modifier(Modifier::BOLD),
        ),
    ])];

    if state.loading {
        lines.push(Line::raw(""));
        let msg = if state.refreshing {
            "Regenerating grammar breakdown (making a new AI request)..."
        } else {
            "Analyzing grammar breakdown..."
        };
        lines.push(Line::styled(msg, Style::default().fg(Theme::CYAN)));
        return lines;
    }

    if let Some(ref err) = state.error_msg {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!("! {err}"),
            Style::default().fg(Theme::RED),
        ));
    }

    let Some(ref g) = state.explanation else {
        return lines;
    };

    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("Natural:  ", Style::default().fg(Theme::GREEN)),
        Span::styled(
            g.natural_translation.clone(),
            Style::default().fg(Theme::TEXT),
        ),
    ]));
    if !g.literal_translation.trim().is_empty() {
        lines.push(Line::from(vec![
            Span::styled("Literal:  ", Style::default().fg(Theme::CYAN)),
            Span::styled(
                g.literal_translation.clone(),
                Style::default().fg(Theme::SUBTEXT),
            ),
        ]));
    }
    if !g.register.trim().is_empty() {
        lines.push(Line::from(vec![
            Span::styled("Register: ", Style::default().fg(Theme::LAVENDER)),
            Span::styled(g.register.clone(), Style::default().fg(Theme::TEXT)),
        ]));
    }
    if !g.breakdown.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "Breakdown",
            Style::default()
                .fg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        ));
        for tok in &g.breakdown {
            let role = if tok.role.is_empty() {
                String::new()
            } else {
                format!(" [{}]", tok.role)
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {} ({})", tok.surface, tok.reading),
                    Style::default().fg(Theme::CYAN),
                ),
                Span::styled(
                    format!("  {}{role}", tok.meaning),
                    Style::default().fg(Theme::TEXT),
                ),
            ]));
        }
    }
    if !g.patterns.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "Grammar Patterns",
            Style::default()
                .fg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        ));
        for pat in &g.patterns {
            let jlpt = pat
                .jlpt
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|s| format!(" [{s}]"))
                .unwrap_or_default();
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {}{jlpt}: ", pat.pattern),
                    Style::default()
                        .fg(Theme::YELLOW)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(pat.meaning.clone(), Style::default().fg(Theme::TEXT)),
            ]));
            if !pat.explanation.trim().is_empty() {
                lines.push(Line::styled(
                    format!("    {}", pat.explanation),
                    Style::default().fg(Theme::SUBTEXT),
                ));
            }
        }
    }
    if !g.conjugations.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "Conjugations",
            Style::default()
                .fg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        ));
        for conj in &g.conjugations {
            lines.push(Line::styled(
                format!("  {} <- {} ({})", conj.surface, conj.base_form, conj.form),
                Style::default().fg(Theme::TEXT),
            ));
        }
    }
    if !g.nuance.trim().is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "Nuance",
            Style::default()
                .fg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::styled(
            format!("  {}", g.nuance),
            Style::default().fg(Theme::TEXT),
        ));
    }
    if !g.uncertainties.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "Notes / Uncertainties",
            Style::default()
                .fg(Theme::YELLOW)
                .add_modifier(Modifier::BOLD),
        ));
        for note in &g.uncertainties {
            lines.push(Line::styled(
                format!("  - {note}"),
                Style::default().fg(Theme::SUBTEXT),
            ));
        }
    }
    lines
}

pub fn render_grammar_view(f: &mut Frame<'_>, area: Rect, state: &GrammarViewState) {
    let height = area.height.saturating_sub(2).clamp(12, 34);
    let popup = centered_rect(area, 88, 104, height);
    f.render_widget(Clear, popup);

    let source_tag = if state.from_cache {
        " [cached offline]"
    } else if let Some(ref model) = state.model_used {
        model.as_str()
    } else {
        ""
    };
    let title = format!(" Grammar · {} {} ", state.target_word, source_tag);
    let outer = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Theme::BORDER_FOCUSED))
        .style(Style::default().bg(Theme::CARD_BG));
    let inner = outer.inner(popup);
    f.render_widget(outer, popup);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(4), Constraint::Length(1)])
        .split(inner);

    let lines = build_explanation_lines(state);
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((state.scroll, 0)),
        rows[0],
    );
    f.render_widget(
        Paragraph::new(Line::styled(
            "↑/↓ or j/k Scroll   PgUp/PgDn Page   R Regenerate (uses AI)   Esc Return",
            Style::default().fg(Theme::SUBTEXT),
        ))
        .alignment(Alignment::Center),
        rows[1],
    );
}
