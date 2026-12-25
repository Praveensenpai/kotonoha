use super::{helpers::format_timestamp, kit, theme::Theme};
use crate::reports::{self, ReportEntry};
use anyhow::Result;
use crossterm::event::KeyCode;
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame, Terminal,
};

#[derive(Default)]
struct Browser {
    entries: Vec<ReportEntry>,
    visible: Vec<usize>,
    cursor: usize,
    details: bool,
    scroll: kit::Scroll,
    query: String,
    searching: bool,
    confirming: bool,
    yes: bool,
    message: String,
}

impl Browser {
    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(i, e)| {
                let matches = query.is_empty()
                    || [
                        e.target_word.as_str(),
                        &e.target_reading,
                        &e.sentence,
                        &e.dict_definition,
                        &e.video_path.to_string_lossy(),
                        e.series_title.as_deref().unwrap_or_default(),
                    ]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query));
                matches.then_some(i)
            })
            .collect();
        self.cursor = self.cursor.min(self.visible.len().saturating_sub(1));
        self.scroll = kit::Scroll::default();
    }

    fn current(&self) -> Option<&ReportEntry> {
        self.visible
            .get(self.cursor)
            .and_then(|i| self.entries.get(*i))
    }

    fn search(&mut self, key: KeyCode) {
        match key {
            KeyCode::Esc => {
                self.query.clear();
                self.searching = false;
            }
            KeyCode::Enter => self.searching = false,
            KeyCode::Backspace => {
                self.query.pop();
            }
            KeyCode::Char(c) => self.query.push(c),
            _ => return,
        }
        self.cursor = 0;
        self.filter();
    }

    fn confirm(&mut self, key: KeyCode) -> Result<()> {
        if matches!(
            key,
            KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::Char('h' | 'l')
        ) {
            self.yes = !self.yes;
            return Ok(());
        }
        self.confirming = false;
        let yes = std::mem::take(&mut self.yes);
        if !(matches!(key, KeyCode::Char('y' | 'Y')) || (yes && key == KeyCode::Enter)) {
            self.message = "Deletion cancelled.".into();
            return Ok(());
        }
        let Some(entry) = self.current() else {
            return Ok(());
        };
        let path = reports::reports_file_path();
        self.message = if reports::delete_report(&path, entry)? {
            "Report deleted."
        } else {
            "Report already removed."
        }
        .into();
        self.entries = reports::read_reports(&path)?;
        self.filter();
        Ok(())
    }

    fn handle(&mut self, key: KeyCode) -> Result<bool> {
        self.message.clear();
        if self.confirming {
            self.confirm(key)?;
            return Ok(false);
        }
        if self.searching {
            self.search(key);
            return Ok(false);
        }
        match key {
            KeyCode::Esc if !self.query.is_empty() => self.search(key),
            KeyCode::Esc | KeyCode::Char('q') => return Ok(true),
            KeyCode::Char('/') => {
                self.searching = true;
                self.details = false;
            }
            KeyCode::Tab => self.details = !self.details,
            KeyCode::Char('d') if self.current().is_some() => self.confirming = true,
            KeyCode::PageDown => self.scroll.move_by(true, true),
            KeyCode::PageUp => self.scroll.move_by(false, true),
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Down | KeyCode::Char('j') => {
                let down = matches!(key, KeyCode::Down | KeyCode::Char('j'));
                if self.details {
                    self.scroll.move_by(down, false);
                } else {
                    self.cursor = if down {
                        (self.cursor + 1).min(self.visible.len().saturating_sub(1))
                    } else {
                        self.cursor.saturating_sub(1)
                    };
                    self.scroll = kit::Scroll::default();
                }
            }
            _ => {}
        }
        Ok(false)
    }
}

pub fn run() -> Result<()> {
    let mut state = Browser {
        entries: reports::read_reports(&reports::reports_file_path())?,
        ..Browser::default()
    };
    state.filter();
    let _guard = kit::TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    loop {
        let frame = terminal.draw(|frame| draw(frame, &mut state))?;
        let small = frame.area.width < kit::chrome::MIN_WIDTH
            || frame.area.height < kit::chrome::MIN_HEIGHT;
        let Some(key) = kit::read_key()? else {
            continue;
        };
        if small && !matches!(key, KeyCode::Esc | KeyCode::Char('q')) {
            continue;
        }
        if state.handle(key)? {
            return Ok(());
        }
    }
}

fn draw(frame: &mut Frame<'_>, state: &mut Browser) {
    if kit::render_too_small(frame, frame.area()) {
        return;
    }
    if state.confirming {
        let word = state
            .current()
            .map(|e| e.target_word.as_str())
            .unwrap_or_default();
        let prompt = format!(
            "Delete the report for {} permanently? Press y to delete.",
            kit::truncate_width(word, 18)
        );
        kit::input::render_confirm(
            frame,
            &kit::ConfirmSpec {
                title: "Delete report",
                message: &prompt,
                default_yes: false,
            },
            state.yes,
        );
        return;
    }
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(5),
        Constraint::Length(2),
    ])
    .areas(frame.area());
    let title = format!("{} of {} flagged", state.visible.len(), state.entries.len());
    kit::render_header(frame, header, "Reports", &title, &[]);
    let [list, details] =
        Layout::horizontal([Constraint::Percentage(35), Constraint::Percentage(65)]).areas(body);
    draw_list(frame, list, state);
    let lines = state
        .visible
        .get(state.cursor)
        .map(|&i| detail_lines(&state.entries[i]))
        .unwrap_or_default();
    state.scroll.draw(
        frame,
        details,
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(kit::panel("Details", state.details)),
    );
    draw_footer(frame, footer, state);
}

fn draw_list(frame: &mut Frame<'_>, area: Rect, state: &Browser) {
    let count = area.height.saturating_sub(2) as usize;
    let first = (state.cursor + 1).saturating_sub(count);
    let mut rows = vec![];
    for (i, idx) in state.visible.iter().enumerate().skip(first).take(count) {
        let entry = &state.entries[*idx];
        let active = i == state.cursor;
        let label = format!(
            "{} {}  {}",
            if active { "▎" } else { " " },
            entry.target_word,
            format_timestamp(entry.start_ms)
        );
        let style = if active {
            Theme::title(true).bg(Theme::SURFACE)
        } else {
            Style::default().fg(Theme::TEXT)
        };
        rows.push(Line::styled(
            kit::truncate_width(&label, area.width.saturating_sub(2) as usize),
            style,
        ));
    }
    if rows.is_empty() {
        rows.push(Line::raw(if state.entries.is_empty() {
            " No reports yet"
        } else {
            " No matches"
        }));
    }
    frame.render_widget(
        Paragraph::new(rows).block(kit::panel("Reports", !state.details)),
        area,
    );
}

fn detail_lines(e: &ReportEntry) -> Vec<Line<'_>> {
    let source_line = if e.source_provider.as_deref().is_some_and(|p| p != "local") {
        let provider = e.source_provider.as_deref().unwrap_or("online");
        let title = e.series_title.as_deref().unwrap_or("Online");
        let ep = e.episode_label.as_deref().unwrap_or("");
        format!(
            "[{provider}] {title} {ep}   {}",
            format_timestamp(e.start_ms)
        )
    } else {
        format!(
            "{}   {}",
            e.video_path.display(),
            format_timestamp(e.start_ms)
        )
    };
    let mut lines = vec![
        Line::styled(
            format!("{}   {}", e.target_word, e.target_reading),
            Theme::title(true),
        ),
        Line::raw(source_line),
        Line::raw(e.reported_at.as_str()),
        Line::raw(""),
    ];
    if let Some(speaker) = &e.speaker {
        lines.push(Line::raw(speaker.as_str()));
    }
    lines.extend(e.before_context.iter().map(|s| Line::raw(s.as_str())));
    lines.push(Line::styled(
        e.sentence.as_str(),
        Style::default().fg(Theme::CYAN),
    ));
    lines.extend(e.after_context.iter().map(|s| Line::raw(s.as_str())));
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        format!("{}   {}", e.dict_expression, e.dict_reading),
        Theme::title(false),
    ));
    lines.push(Line::raw(e.dict_definition.as_str()));
    for (label, value) in [
        ("Tokenizer", &e.tokenizer_warning),
        ("AI suggestion", &e.ai_suggestion),
        ("Translation", &e.ai_translation_natural),
        ("Literal", &e.ai_translation_literal),
    ] {
        if let Some(s) = value {
            lines.push(Line::styled(label, Theme::title(false)));
            lines.push(Line::raw(s.as_str()));
        }
    }
    lines.push(Line::raw(e.review.as_ref().map_or_else(
        || "Sudachi only".to_owned(),
        |review| review.summary(),
    )));
    lines
}

fn draw_footer(frame: &mut Frame<'_>, footer: Rect, state: &Browser) {
    let status = if state.searching {
        format!("Search   {}_", state.query)
    } else if !state.message.is_empty() {
        state.message.clone()
    } else if !state.query.is_empty() {
        format!("Filter   {}    Esc clears", state.query)
    } else {
        "Review flagged cards. PgUp/PgDn scroll details.".to_owned()
    };
    let keys = if state.searching {
        &[("Enter", "apply"), ("Esc", "clear")][..]
    } else {
        &[
            ("j/k", "move"),
            ("/", "find"),
            ("Tab", "pane"),
            ("d", "delete"),
            ("q", "home"),
        ][..]
    };
    kit::render_footer(frame, footer, &status, Theme::CYAN, keys);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    #[test]
    fn cancel_and_resize() -> Result<()> {
        let mut state = Browser {
            confirming: true,
            ..Browser::default()
        };
        state.handle(KeyCode::Enter)?;
        assert_eq!(state.message, "Deletion cancelled.");
        state.handle(KeyCode::Char('/'))?;
        state.handle(KeyCode::Char('猫'))?;
        state.handle(KeyCode::Esc)?;
        assert!(state.query.is_empty());
        for (width, height, expected) in
            [(100, 24, "No reports yet"), (50, 10, "Terminal too small")]
        {
            let mut terminal = Terminal::new(TestBackend::new(width, height))?;
            terminal.draw(|f| draw(f, &mut state))?;
            let text: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            assert!(text.contains(expected));
        }
        Ok(())
    }
}
