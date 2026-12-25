use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

use super::render::{DashboardRenderContext, ExampleViewMeta};
use super::theme::Theme;
use super::ReportStatus;
use crate::miner::CandidateSentence;
use crate::ui::helpers::format_timestamp;

fn build_translation_lines(ctx: &DashboardRenderContext<'_>) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(nat) = ctx.ai_translation_natural {
        lines.push(Line::from(vec![
            Span::styled("   ", Style::default()),
            Span::styled(nat.to_string(), Style::default().fg(Theme::TEXT)),
        ]));
    }
    if let Some(lit) = ctx.ai_translation_literal {
        if ctx
            .ai_translation_natural
            .is_none_or(|n| !n.eq_ignore_ascii_case(lit))
        {
            lines.push(Line::from(vec![
                Span::styled("   Literal: ", Style::default().fg(Theme::CYAN)),
                Span::styled(lit.to_string(), Style::default().fg(Theme::SUBTEXT)),
            ]));
        }
    }
    lines
}

fn density_tier_label(tier: usize) -> &'static str {
    match tier {
        1 => "Rich",
        2 => "Good",
        3 => "Sparse",
        _ => "None",
    }
}

fn build_sentence_meta_spans(ctx: &DashboardRenderContext<'_>) -> Vec<Span<'static>> {
    let bold = Modifier::BOLD;
    let ex = ctx.example_meta;
    let mut spans = vec![
        Span::styled(
            format!(" {:.2} ", ctx.cand.quality_score),
            Style::default().fg(Theme::YELLOW).add_modifier(bold),
        ),
        Span::styled(
            format!(
                "[{}] ",
                if ex.difficulty_label.is_empty() {
                    "i+1"
                } else {
                    &ex.difficulty_label
                }
            ),
            Style::default().fg(Theme::GREEN),
        ),
        Span::styled(
            format!("[Ctx: {}] ", density_tier_label(ctx.cand.density_tier)),
            Style::default().fg(Theme::CYAN),
        ),
        Span::styled(
            format!("[{}] ", format_timestamp(ctx.cand.sentence.start_ms)),
            Style::default().fg(Theme::SUBTEXT),
        ),
    ];

    if !ex.source_label.is_empty() {
        spans.push(Span::styled(
            format!("[{}] ", ex.source_label),
            Style::default().fg(if ex.is_online {
                Theme::LAVENDER
            } else {
                Theme::SUBTEXT
            }),
        ));
    }
    if ex.from_stale_cache {
        spans.push(Span::styled(
            "[cached] ",
            Style::default().fg(Theme::YELLOW),
        ));
    }
    if let Some(ref actor) = ctx.cand.sentence.actor {
        spans.push(Span::styled(
            format!("Speaker: {} ", actor),
            Style::default().fg(Theme::LAVENDER),
        ));
    }
    if ctx.is_ai_selected {
        spans.push(Span::styled(
            "[AI] ",
            Style::default()
                .fg(Theme::CYAN)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if let Some(status) = ctx.report_status {
        let (label, color) = match status {
            ReportStatus::Saved => ("[Reported] ", Theme::GREEN),
            ReportStatus::AlreadyReported => ("[Already Reported] ", Theme::YELLOW),
            ReportStatus::Failed => ("[Report Failed] ", Theme::RED),
        };
        spans.push(Span::styled(
            label,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
    }

    spans
}

pub fn render_sentence_box(f: &mut Frame<'_>, area: Rect, ctx: &DashboardRenderContext<'_>) {
    let surf = &ctx.cand.target_surface;
    let highlight = if !surf.is_empty() && ctx.cand.sentence.text.contains(surf.as_str()) {
        surf
    } else {
        &ctx.cand.target_word
    };
    let highlighted_line = build_highlighted_sentence(&ctx.cand.sentence.text, highlight);
    let mut sentence_lines = if area.height < 8 {
        vec![highlighted_line]
    } else {
        vec![Line::from(""), highlighted_line]
    };
    sentence_lines.extend(build_translation_lines(ctx));
    sentence_lines.push(Line::from(""));
    sentence_lines.push(Line::from(build_sentence_meta_spans(ctx)));

    let title = if ctx.example_meta.is_online {
        " Sentence (Online — Tab returns to local) "
    } else {
        " Sentence "
    };
    let p = Paragraph::new(sentence_lines)
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Theme::BORDER_FOCUSED))
                .style(Style::default().bg(Theme::CARD_BG)),
        );

    f.render_widget(p, area);
}

pub fn build_highlighted_sentence<'a>(text: &'a str, target: &'a str) -> Line<'a> {
    if let Some(pos) = text.find(target) {
        let before = &text[..pos];
        let matched = &text[pos..pos + target.len()];
        let after = &text[pos + target.len()..];
        Line::from(vec![
            Span::styled(format!("   {}", before), Style::default().fg(Theme::TEXT)),
            Span::styled(
                matched,
                Style::default()
                    .fg(Theme::PINK)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            ),
            Span::styled(after, Style::default().fg(Theme::TEXT)),
        ])
    } else {
        Line::from(Span::styled(
            format!("   {}", text),
            Style::default().fg(Theme::TEXT),
        ))
    }
}

pub fn render_split_panes(f: &mut Frame<'_>, area: Rect, ctx: &DashboardRenderContext<'_>) {
    if area.width < 76 {
        render_dict_pane(f, area, ctx);
        return;
    }
    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(area);

    render_context_pane(f, split[0], ctx);
    render_dict_pane(f, split[1], ctx);
}

fn build_dialogue_lines(cand: &CandidateSentence) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if cand.before_context.is_empty() && cand.after_context.is_empty() {
        lines.push(Line::from(Span::styled(
            " (No surrounding dialogue within gap)",
            Style::default().fg(Theme::SUBTEXT),
        )));
        return lines;
    }

    for (idx, prev) in cand.before_context.iter().enumerate() {
        let rel = cand.before_context.len() - idx;
        lines.push(Line::from(vec![
            Span::styled(format!("  -{rel} "), Style::default().fg(Theme::SUBTEXT)),
            Span::styled(prev.clone(), Style::default().fg(Theme::SUBTEXT)),
        ]));
    }
    lines.push(Line::from(vec![
        Span::styled(
            "  > ",
            Style::default()
                .fg(Theme::GREEN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(cand.sentence.text.clone(), Style::default().fg(Theme::TEXT)),
    ]));
    for (idx, next) in cand.after_context.iter().enumerate() {
        lines.push(Line::from(vec![
            Span::styled(
                format!("  +{} ", idx + 1),
                Style::default().fg(Theme::SUBTEXT),
            ),
            Span::styled(next.clone(), Style::default().fg(Theme::SUBTEXT)),
        ]));
    }
    lines
}

fn build_context_meta_lines(
    cand: &CandidateSentence,
    audio_playing: bool,
    duration_label: Option<&str>,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if !cand.unknown_context_words.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled("  Other unknowns: ", Style::default().fg(Theme::YELLOW)),
            Span::styled(
                cand.unknown_context_words.join(", "),
                Style::default().fg(Theme::SUBTEXT),
            ),
        ]));
    }
    if !cand.known_context_words.is_empty() || !cand.ignored_context_words.is_empty() {
        lines.push(Line::from(Span::styled(
            format!(
                "  Context: {} known, {} ignored",
                cand.known_context_words.len(),
                cand.ignored_context_words.len()
            ),
            Style::default().fg(Theme::SUBTEXT),
        )));
    }
    lines.push(Line::from(""));
    let dur = duration_label
        .map(|d| format!(" ({d})"))
        .unwrap_or_default();
    let audio_label = if audio_playing {
        Span::styled(
            format!(" Audio playing{dur} [R replay]"),
            Style::default().fg(Theme::GREEN),
        )
    } else {
        Span::styled(
            format!(" Audio ready{dur} [R play · A trim]"),
            Style::default().fg(Theme::SUBTEXT),
        )
    };
    lines.push(Line::from(audio_label));
    lines
}

fn render_context_pane(f: &mut Frame<'_>, area: Rect, ctx: &DashboardRenderContext<'_>) {
    let mut lines = Vec::new();
    if let Some(ref title) = ctx.cand.series_title {
        lines.push(Line::styled(
            format!(" {title}"),
            Style::default()
                .fg(Theme::CYAN)
                .add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::from(""));
    }

    lines.extend(build_dialogue_lines(ctx.cand));
    lines.extend(build_context_meta_lines(
        ctx.cand,
        ctx.audio_playing,
        ctx.example_meta.audio_duration_label.as_deref(),
    ));

    let p = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(" Context & Audio ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Theme::BORDER))
            .style(Style::default().bg(Theme::CARD_BG)),
    );
    f.render_widget(p, area);
}

fn push_ai_dict_lines(lines: &mut Vec<Line<'static>>, ctx: &DashboardRenderContext<'_>) {
    if let Some(warn) = ctx.ai_parsing_warning.filter(|w| !w.trim().is_empty()) {
        lines.push(Line::from(""));
        lines.push(Line::styled(
            " ! Tokenizer Warning:",
            Style::default()
                .fg(Theme::YELLOW)
                .add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::styled(
            format!("  {}", warn.trim()),
            Style::default().fg(Theme::YELLOW),
        ));
    }
    if let Some(sug) = ctx.ai_suggestion {
        lines.push(Line::from(""));
        lines.push(Line::styled(
            " AI Context Insight:",
            Style::default()
                .fg(Theme::CYAN)
                .add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::styled(
            format!("  {sug}"),
            Style::default().fg(Theme::LAVENDER),
        ));
    }
}

fn render_dict_pane(f: &mut Frame<'_>, area: Rect, ctx: &DashboardRenderContext<'_>) {
    let mut lines = Vec::new();
    let pitch_display = if let Ok(num) = ctx.dict_info.pitch_accent.parse::<usize>() {
        let (_, label, _) = crate::dict::pitch::format_pitch_accent(&ctx.dict_info.reading, num);
        format!(" · {label}")
    } else if !ctx.dict_info.pitch_accent.is_empty() {
        format!(" · [{}]", ctx.dict_info.pitch_accent)
    } else {
        String::new()
    };
    lines.push(Line::from(vec![
        Span::styled(
            format!(" {} ", ctx.dict_info.expression),
            Style::default()
                .fg(Theme::PINK)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("({}){pitch_display}", ctx.dict_info.reading),
            Style::default().fg(Theme::CYAN),
        ),
    ]));
    lines.push(Line::from(""));
    for d_line in ctx.dict_info.definition.lines() {
        lines.push(Line::styled(
            format!("  {d_line}"),
            Style::default().fg(Theme::TEXT),
        ));
    }
    push_ai_dict_lines(&mut lines, ctx);
    let p = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(" Dictionary & AI ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Theme::BORDER))
            .style(Style::default().bg(Theme::CARD_BG)),
    );
    f.render_widget(p, area);
}

const COMPACT_TOOLBAR: &[(&str, &str, ratatui::style::Color)] = &[
    ("M ", "Mine  ", Theme::GREEN),
    ("N ", "Skip  ", Theme::YELLOW),
    ("Tab ", "Ex  ", Theme::CYAN),
    ("S ", "Online  ", Theme::LAVENDER),
    ("E ", "Edit  ", Theme::PINK),
    ("Z ", "Undo  ", Theme::YELLOW),
    ("? ", "Help  ", Theme::CYAN),
    ("Q ", "Quit", Theme::SUBTEXT),
];

const FULL_TOOLBAR: &[(&str, &str, ratatui::style::Color)] = &[
    ("[Shift+M] ", "Mine ", Theme::GREEN),
    ("[N] ", "Skip ", Theme::YELLOW),
    ("[Tab] ", "Ex ", Theme::CYAN),
    ("[S] ", "Online ", Theme::LAVENDER),
    ("[E] ", "Edit ", Theme::PINK),
    ("[A] ", "Audio ", Theme::PINK),
    ("[G] ", "Grammar ", Theme::LAVENDER),
    ("[Z] ", "Undo ", Theme::YELLOW),
    ("[?] ", "Help ", Theme::CYAN),
    ("[Q] ", "Quit", Theme::SUBTEXT),
];

pub fn render_footer_toolbar(f: &mut Frame<'_>, area: Rect, meta: &ExampleViewMeta) {
    let status_line = if let Some(ref notice) = meta.status_notice {
        Line::styled(format!(" {notice}"), Style::default().fg(Theme::YELLOW))
    } else if meta.at_session_end {
        Line::styled(
            " Session complete. Press Z to undo the last action, or Enter/Q to finish & sync.",
            Style::default().fg(Theme::GREEN),
        )
    } else {
        Line::from("")
    };
    let items = if area.width < 108 {
        COMPACT_TOOLBAR
    } else {
        FULL_TOOLBAR
    };
    let mut spans = Vec::with_capacity(items.len() * 2);
    for &(key, label, color) in items {
        spans.push(Span::styled(
            key,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(label, Style::default().fg(Theme::TEXT)));
    }
    let lines = vec![status_line, Line::from(spans)];
    let p = Paragraph::new(lines).alignment(Alignment::Center).block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(Theme::BORDER)),
    );
    f.render_widget(p, area);
}
