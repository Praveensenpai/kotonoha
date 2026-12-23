use console::measure_text_width;
use crossterm::terminal;
use std::cmp::Ordering;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Return a responsive terminal width clamped between 60 and 110 columns.
pub fn box_width() -> usize {
    terminal::size()
        .map(|(w, _)| w as usize)
        .unwrap_or(80)
        .clamp(60, 110)
}

/// Calculate the visible display width of a string ignoring ANSI escape codes.
pub fn visual_width(s: &str) -> usize {
    let plain = console::strip_ansi_codes(s);
    plain
        .as_ref()
        .graphemes(true)
        .map(|g| UnicodeWidthStr::width(g).clamp(1, 2))
        .sum()
}

fn consume_digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut num = String::new();
    while let Some(&c) = chars.peek() {
        if !c.is_ascii_digit() {
            break;
        }
        num.push(c);
        chars.next();
    }
    num
}

fn compare_digit_runs(
    left_chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    right_chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Ordering {
    let left_number = consume_digits(left_chars);
    let right_number = consume_digits(right_chars);
    let left_trimmed = left_number.trim_start_matches('0');
    let right_trimmed = right_number.trim_start_matches('0');
    left_trimmed
        .len()
        .cmp(&right_trimmed.len())
        .then_with(|| left_trimmed.cmp(right_trimmed))
}

fn compare_next_token(
    left_chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    right_chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Option<Ordering> {
    match (left_chars.peek(), right_chars.peek()) {
        (Some(l), Some(r)) if l.is_ascii_digit() && r.is_ascii_digit() => {
            let ord = compare_digit_runs(left_chars, right_chars);
            (ord != Ordering::Equal).then_some(ord)
        }
        (Some(l), Some(r)) => {
            let ord = l.cmp(r);
            left_chars.next();
            right_chars.next();
            (ord != Ordering::Equal).then_some(ord)
        }
        (None, Some(_)) => Some(Ordering::Less),
        (Some(_), None) => Some(Ordering::Greater),
        (None, None) => None,
    }
}

/// Compare strings naturally, treating consecutive ASCII digits as a number.
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let mut left_chars = left.chars().peekable();
    let mut right_chars = right.chars().peekable();
    while left_chars.peek().is_some() || right_chars.peek().is_some() {
        if let Some(ord) = compare_next_token(&mut left_chars, &mut right_chars) {
            return ord;
        }
    }
    left.cmp(right)
}

pub fn format_word_with_reading(word: &str, reading: &str) -> String {
    if reading.is_empty() || reading == word {
        word.to_string()
    } else {
        format!("{} ({})", word, reading)
    }
}

pub fn format_timestamp(start_ms: u64) -> String {
    let total_minutes = start_ms / 60_000;
    let seconds = (start_ms % 60_000) / 1_000;
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn format_duration(d: std::time::Duration) -> String {
    let total_secs = d.as_secs_f64();
    if total_secs < 60.0 {
        format!("{:.1}s", total_secs)
    } else {
        let mins = d.as_secs() / 60;
        let secs = total_secs % 60.0;
        format!("{}m {:.1}s", mins, secs)
    }
}

/// Prints a full-width box with the app title centered inside.
pub fn print_banner() {
    let bw = box_width();
    let iw = bw - 4;

    let title = "🌸  K O T O N O H A  ──  Japanese $i+1$ Sentence Miner";
    let title_vis = measure_text_width(title);

    let total_pad = iw.saturating_sub(title_vis);
    let left_pad = total_pad / 2;
    let right_pad = total_pad - left_pad;

    let top = format!("┌{}┐", "─".repeat(bw - 2));
    let middle = format!(
        "│ {}{}{} │",
        " ".repeat(left_pad),
        title,
        " ".repeat(right_pad)
    );
    let bottom = format!("└{}┘", "─".repeat(bw - 2));

    println!("\n{}", top);
    println!("{}", middle);
    println!("{}\n", bottom);
}
