use super::provider::Provider;
use std::io::{self, IsTerminal, Write};

pub struct CodexDisabledInfo {
    pub remaining: f64,
    pub resets_at: Option<i64>,
}

pub fn choose_provider(
    numbers: &[u32],
    codex_disabled: Option<&CodexDisabledInfo>,
) -> Option<Provider> {
    if !io::stdin().is_terminal() {
        return None;
    }
    let label = if numbers.len() == 1 {
        format!("Episode {}", numbers[0])
    } else {
        format!("{} episodes", numbers.len())
    };
    if let Some(info) = codex_disabled {
        let reset = info
            .resets_at
            .map(|t| format!("epoch {t}"))
            .unwrap_or_else(|| "later".to_string());
        eprintln!(
            " Codex quota low ({:.0}% remaining, resets {reset}).",
            info.remaining
        );
    }
    println!(" Review {label}: [1] agy  [2] codex  [Enter] skip");
    print!(" Choice: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() {
        return None;
    }
    match line.trim() {
        "1" => Some(Provider::Agy),
        "2" if codex_disabled.is_none() => Some(Provider::Codex),
        _ => None,
    }
}
