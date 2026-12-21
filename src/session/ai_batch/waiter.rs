use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, size as terminal_size};
use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;
use unicode_width::UnicodeWidthChar;

use crate::ai;

const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const POLL_INTERVAL: Duration = Duration::from_millis(80);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WaitKeyAction {
    Cancel,
    SkipAi,
}

pub(super) enum WaitOutcome {
    Finished(Result<anyhow::Result<ai::BatchAnalysisOutcome>, tokio::task::JoinError>),
    Skipped,
    Cancelled,
}

struct RawModeGuard;

impl RawModeGuard {
    fn enter() -> Option<Self> {
        enable_raw_mode().ok().map(|()| Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

pub(super) fn classify_wait_key(code: KeyCode, modifiers: KeyModifiers) -> Option<WaitKeyAction> {
    if modifiers.contains(KeyModifiers::CONTROL)
        && matches!(code, KeyCode::Char('c') | KeyCode::Char('C'))
    {
        return Some(WaitKeyAction::Cancel);
    }
    match code {
        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => Some(WaitKeyAction::Cancel),
        KeyCode::Char('s') | KeyCode::Char('S') | KeyCode::Enter => Some(WaitKeyAction::SkipAi),
        _ => None,
    }
}

fn poll_wait_key() -> Option<WaitKeyAction> {
    while matches!(event::poll(Duration::ZERO), Ok(true)) {
        let Ok(Event::Key(key)) = event::read() else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if let Some(action) = classify_wait_key(key.code, key.modifiers) {
            return Some(action);
        }
    }
    None
}

fn truncate_to_width(text: &str, max_cols: usize) -> String {
    let mut out = String::new();
    let mut width = 0usize;
    for ch in text.chars() {
        let cw = ch.width().unwrap_or(0);
        if width + cw > max_cols {
            break;
        }
        out.push(ch);
        width += cw;
    }
    out
}

fn render_wait_line(provider_label: &str, prefetched: bool, tick: usize, elapsed_secs: u64) {
    let suffix = if prefetched { ", prefetched" } else { "" };
    let spinner = SPINNER_FRAMES[tick % SPINNER_FRAMES.len()];
    let raw = format!(
        " [4/4] AI ({provider_label}{suffix}) {spinner} {elapsed_secs}s [s:skip q/Esc:cancel]"
    );
    let cols = terminal_size().map(|(c, _)| c as usize).unwrap_or(80);
    let line = truncate_to_width(&raw, cols.saturating_sub(1).max(1));
    print!("\r{line}\x1b[K");
    let _ = std::io::stdout().flush();
}

fn clear_wait_line() {
    print!("\r\x1b[K");
    let _ = std::io::stdout().flush();
}

async fn wait_interactive(
    mut handle: JoinHandle<anyhow::Result<ai::BatchAnalysisOutcome>>,
    provider_label: &str,
    prefetched: bool,
) -> WaitOutcome {
    let _raw_guard = RawModeGuard::enter();
    let start = Instant::now();
    let mut tick = 0usize;
    render_wait_line(provider_label, prefetched, tick, 0);

    loop {
        tokio::select! {
            res = &mut handle => {
                clear_wait_line();
                return WaitOutcome::Finished(res);
            }
            () = tokio::time::sleep(POLL_INTERVAL) => {
                if let Some(action) = poll_wait_key() {
                    handle.abort();
                    clear_wait_line();
                    return match action {
                        WaitKeyAction::Cancel => WaitOutcome::Cancelled,
                        WaitKeyAction::SkipAi => WaitOutcome::Skipped,
                    };
                }
                tick = tick.wrapping_add(1);
                render_wait_line(provider_label, prefetched, tick, start.elapsed().as_secs());
            }
        }
    }
}

pub(super) async fn wait_for_ai_task(
    handle: JoinHandle<anyhow::Result<ai::BatchAnalysisOutcome>>,
    provider_label: &str,
    prefetched: bool,
) -> WaitOutcome {
    if handle.is_finished() {
        return WaitOutcome::Finished(handle.await);
    }
    if !std::io::stdin().is_terminal() {
        let suffix = if prefetched {
            ", prefetched in background"
        } else {
            ""
        };
        println!(" 🤖 [4/4] AI Context Analysis ({provider_label}{suffix}) ...");
        return WaitOutcome::Finished(handle.await);
    }
    wait_interactive(handle, provider_label, prefetched).await
}
