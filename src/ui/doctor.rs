use super::{kit, theme::Theme};
use crate::doctor::{self, Report, Status};
use anyhow::Result;
use crossterm::event::KeyCode;
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Layout},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame, Terminal,
};

pub async fn run() -> Result<()> {
    let _guard = kit::TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    let mut scroll = kit::Scroll::default();
    loop {
        terminal.draw(|f| {
            f.render_widget(
                Paragraph::new(" Checking local setup and AnkiConnect...")
                    .style(Theme::title(true)),
                f.area(),
            )
        })?;
        let report = doctor::inspect().await;
        if !show(&mut terminal, &report, &mut scroll)? {
            return Ok(());
        }
    }
}
fn show(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    report: &Report,
    scroll: &mut kit::Scroll,
) -> Result<bool> {
    loop {
        terminal.draw(|f| draw(f, report, scroll))?;
        let Some(key) = kit::read_key()? else {
            continue;
        };
        match key {
            KeyCode::Char('q') | KeyCode::Esc => return Ok(false),
            KeyCode::Char('R' | 'r') => return Ok(true),
            KeyCode::Down | KeyCode::Char('j') => scroll.move_by(true, false),
            KeyCode::Up | KeyCode::Char('k') => scroll.move_by(false, false),
            KeyCode::PageDown => scroll.move_by(true, true),
            KeyCode::PageUp => scroll.move_by(false, true),
            _ => {}
        }
    }
}

fn draw(frame: &mut Frame<'_>, report: &Report, scroll: &mut kit::Scroll) {
    if kit::render_too_small(frame, frame.area()) {
        return;
    }
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(4),
        Constraint::Length(2),
    ])
    .areas(frame.area());
    kit::render_header(frame, header, "Doctor", "Setup checks", &[]);
    let mut lines = vec![];
    for check in &report.checks {
        let color = match check.status {
            Status::Ok => Theme::GREEN,
            Status::Warning => Theme::YELLOW,
            Status::Error => Theme::RED,
            Status::Skipped => Theme::SUBTEXT,
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:<6} ", check.status.label()),
                Style::default().fg(color),
            ),
            Span::raw(check.message),
        ]));
        if let Some(fix) = check.fix {
            lines.push(Line::styled(
                format!("        {fix}"),
                Style::default().fg(Theme::SUBTEXT),
            ));
        }
    }
    scroll.draw(
        frame,
        body,
        Paragraph::new(lines)
            .block(kit::panel("Checks", true))
            .wrap(Wrap { trim: false }),
    );
    kit::render_footer(
        frame,
        footer,
        &report.summary(),
        if report.ready {
            Theme::GREEN
        } else {
            Theme::RED
        },
        &[
            ("j/k", "scroll"),
            ("PgUp/Dn", "page"),
            ("R", "refresh"),
            ("Esc", "home"),
        ],
    );
}
