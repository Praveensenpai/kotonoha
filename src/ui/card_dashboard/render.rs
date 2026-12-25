use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use super::editor::render_card_editor;
use super::help::render_help_modal;
use super::modal::{render_candidate_modal, render_edit_reading_modal, ActiveModal};
use super::panes::{render_footer_toolbar, render_sentence_box, render_split_panes};
use super::theme::Theme;
use super::ReportStatus;
use crate::dict::LookupResult;
use crate::miner::CandidateSentence;
use crate::ui::kit::render_too_small;

#[derive(Debug, Clone, Default)]
pub struct ExampleViewMeta {
    pub example_pos: usize,
    pub example_total: usize,
    pub source_label: String,
    pub difficulty_label: String,
    pub is_online: bool,
    pub from_stale_cache: bool,
    pub has_manual_edits: bool,
    pub has_custom_audio: bool,
    pub undo_available: usize,
    pub status_notice: Option<String>,
    pub at_session_end: bool,
    pub audio_duration_label: Option<String>,
}

pub struct DashboardRenderContext<'a> {
    pub card_index: usize,
    pub total_cards: usize,
    pub mined_count: usize,
    pub known_count: usize,
    pub skipped_count: usize,
    pub ignored_count: usize,
    pub cand: &'a CandidateSentence,
    pub dict_info: &'a LookupResult,
    pub ai_suggestion: Option<&'a str>,
    pub ai_parsing_warning: Option<&'a str>,
    pub is_ai_selected: bool,
    pub ai_translation_natural: Option<&'a str>,
    pub ai_translation_literal: Option<&'a str>,
    pub audio_playing: bool,
    pub report_status: Option<&'a ReportStatus>,
    pub example_meta: &'a ExampleViewMeta,
    pub modal: &'a ActiveModal,
}

pub fn render_dashboard(f: &mut Frame<'_>, ctx: &DashboardRenderContext<'_>) {
    let background = Block::default().style(Style::default().bg(Theme::BG));
    f.render_widget(background, f.area());

    if render_too_small(f, f.area()) {
        return;
    }

    let sentence_height = if f.area().height < 22 { 6 } else { 9 };
    let main_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(sentence_height),
            Constraint::Min(4),
            Constraint::Length(3),
        ])
        .split(f.area());

    render_header(f, main_layout[0], ctx);
    render_sentence_box(f, main_layout[1], ctx);
    render_split_panes(f, main_layout[2], ctx);
    render_footer_toolbar(f, main_layout[3], ctx.example_meta);

    match ctx.modal {
        ActiveModal::SelectCandidate {
            candidates,
            selected_index,
        } => {
            render_candidate_modal(f, f.area(), candidates, *selected_index);
        }
        ActiveModal::EditReading { buffer } => {
            render_edit_reading_modal(f, f.area(), buffer);
        }
        ActiveModal::EditCard { editor } => {
            render_card_editor(
                f,
                f.area(),
                &ctx.cand.target_word,
                &ctx.cand.sentence.text,
                editor,
            );
        }
        ActiveModal::Help => {
            render_help_modal(f, f.area(), "Card Mining Dashboard");
        }
        ActiveModal::None => {}
    }
}

fn build_header_title(ctx: &DashboardRenderContext<'_>) -> Line<'static> {
    let percent = ((ctx.card_index + 1) * 100)
        .checked_div(ctx.total_cards)
        .unwrap_or(0);
    let mut spans = vec![
        Span::styled(
            " 言の葉 ",
            Style::default()
                .fg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("Mining ", Style::default().fg(Theme::TEXT)),
        Span::styled(
            format!(
                "[{}/{} · {}%]",
                ctx.card_index + 1,
                ctx.total_cards,
                percent
            ),
            Style::default()
                .fg(Theme::CYAN)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    let ex = ctx.example_meta;
    if ex.example_total > 0 {
        let label = if ex.is_online {
            "Online".to_string()
        } else {
            format!("Ex {}/{}", ex.example_pos + 1, ex.example_total)
        };
        spans.push(Span::styled(
            format!("  [{label}]"),
            Style::default().fg(if ex.is_online {
                Theme::LAVENDER
            } else {
                Theme::GREEN
            }),
        ));
    }
    if ex.has_manual_edits {
        spans.push(Span::styled(
            " [Edited]",
            Style::default().fg(Theme::YELLOW),
        ));
    }
    if ex.has_custom_audio {
        spans.push(Span::styled(" [Trimmed]", Style::default().fg(Theme::PINK)));
    }
    Line::from(spans)
}

fn build_header_badges(ctx: &DashboardRenderContext<'_>, compact: bool) -> Line<'static> {
    if compact {
        Line::from(vec![
            Span::styled(
                format!(" M:{} ", ctx.mined_count),
                Style::default().fg(Theme::GREEN),
            ),
            Span::styled(
                format!("K:{} ", ctx.known_count),
                Style::default().fg(Theme::CYAN),
            ),
            Span::styled(
                format!("S:{} ", ctx.skipped_count),
                Style::default().fg(Theme::YELLOW),
            ),
            Span::styled(
                format!("I:{} ", ctx.ignored_count),
                Style::default().fg(Theme::RED),
            ),
        ])
    } else {
        let undo_hint = if ctx.example_meta.undo_available > 0 {
            format!("  Z:{} undo ", ctx.example_meta.undo_available)
        } else {
            String::new()
        };
        Line::from(vec![
            Span::styled(
                format!(" {} mined  ", ctx.mined_count),
                Style::default().fg(Theme::GREEN),
            ),
            Span::styled(
                format!("{} known  ", ctx.known_count),
                Style::default().fg(Theme::CYAN),
            ),
            Span::styled(
                format!("{} skip  ", ctx.skipped_count),
                Style::default().fg(Theme::YELLOW),
            ),
            Span::styled(
                format!("{} ign ", ctx.ignored_count),
                Style::default().fg(Theme::RED),
            ),
            Span::styled(undo_hint, Style::default().fg(Theme::SUBTEXT)),
        ])
    }
}

fn render_header(f: &mut Frame<'_>, area: Rect, ctx: &DashboardRenderContext<'_>) {
    let is_compact = area.width < 105;
    let right_width = if is_compact { 22 } else { 44 };

    let header_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(28), Constraint::Length(right_width)])
        .split(area);

    let border = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(Style::default().fg(Theme::BORDER));

    let p_left = Paragraph::new(build_header_title(ctx)).block(border.clone());
    let p_right = Paragraph::new(build_header_badges(ctx, is_compact))
        .alignment(ratatui::layout::Alignment::Right)
        .block(border);

    f.render_widget(p_left, header_layout[0]);
    f.render_widget(p_right, header_layout[1]);
}
