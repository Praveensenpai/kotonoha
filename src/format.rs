use std::cmp::Ordering;
use std::io::{self, IsTerminal, Write};
use std::time::Duration;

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

/// Compare strings naturally, treating consecutive ASCII digits as numbers.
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

pub fn format_ms_precise(ms: u64) -> String {
    let total_secs = ms / 1000;
    let millis = ms % 1000;
    let mins = (total_secs / 60) % 60;
    let hours = total_secs / 3600;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}.{millis:03}")
    } else {
        format!("{mins:02}:{secs:02}.{millis:03}")
    }
}

pub fn format_duration(d: Duration) -> String {
    let total_secs = d.as_secs_f64();
    if total_secs < 60.0 {
        format!("{total_secs:.1}s")
    } else {
        let mins = d.as_secs() / 60;
        let secs = total_secs % 60.0;
        format!("{mins}m {secs:.1}s")
    }
}

/// Read a simple yes/no confirmation from stdin when running interactively.
pub fn confirm_cli(message: &str, default_yes: bool) -> io::Result<bool> {
    if !io::stdin().is_terminal() {
        return Ok(false);
    }
    let hint = if default_yes { "[Y/n]" } else { "[y/N]" };
    print!(" {message} {hint} ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let trimmed = input.trim().to_ascii_lowercase();
    Ok(match trimmed.as_str() {
        "" => default_yes,
        "y" | "yes" => true,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_cmp_orders_numeric_suffixes() {
        assert_eq!(natural_cmp("ep2.srt", "ep10.srt"), Ordering::Less);
        assert_eq!(natural_cmp("ep01", "ep1"), Ordering::Less);
        assert_eq!(natural_cmp("ep01", "ep01"), Ordering::Equal);
    }

    #[test]
    fn format_timestamp_handles_hours_and_minutes() {
        assert_eq!(format_timestamp(65_000), "01:05");
        assert_eq!(format_timestamp(3_665_000), "01:01:05");
        assert_eq!(format_ms_precise(251_800), "04:11.800");
    }
}
