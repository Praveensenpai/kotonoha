use anyhow::Result;
use inquire::Select;

use super::SessionMode;

pub fn select_session_mode(
    i1_count: usize,
    single_word_count: usize,
    known_lines_count: usize,
) -> Result<SessionMode> {
    let options = vec![
        format!("🎯  Mine i+1 Candidate Cards ({} candidates)", i1_count),
        format!("Single-Word Unknowns ({} words)", single_word_count),
        "🧭  Explore Subtitles by Difficulty (i+0 → i+n Browser)".to_string(),
        format!(
            "🔍  Review & Verify Known Sentences ({} lines)",
            known_lines_count
        ),
        "🚪  Exit".to_string(),
    ];

    let choice = Select::new("Select session mode:", options).prompt()?;
    if choice.contains("Mine i+1 Candidate") {
        Ok(SessionMode::MineI1Candidates)
    } else if choice.contains("Single-Word Unknowns") {
        Ok(SessionMode::SingleWordUnknowns)
    } else if choice.contains("Explore Subtitles") {
        Ok(SessionMode::Explore)
    } else if choice.contains("Review & Verify Known") {
        Ok(SessionMode::ReviewKnownLines)
    } else {
        Ok(SessionMode::Exit)
    }
}

pub fn ask_next_batch(
    next_batch: usize,
    total_batches: usize,
    remaining_lines: usize,
) -> Result<bool> {
    let prompt = format!(
        "Proceed to Batch {}/{} ({} candidate lines remaining)?",
        next_batch, total_batches, remaining_lines
    );
    let options = vec![
        format!(
            "🚀  Continue to Batch {}/{} ({} remaining)",
            next_batch, total_batches, remaining_lines
        ),
        "🚪  Finish & Exit mining session".to_string(),
    ];
    let choice = Select::new(&prompt, options).prompt()?;
    Ok(choice.contains("Continue"))
}

fn parse_sense_choice(ans_str: &str, senses: &[String]) -> Option<String> {
    if ans_str.contains("Cancel / Go back") {
        return None;
    }
    let parsed_idx = ans_str
        .split_whitespace()
        .next()
        .and_then(|s| s.strip_prefix('#'))
        .and_then(|s| s.parse::<usize>().ok());
    if let Some(sense) = parsed_idx.and_then(|num| senses.get(num.saturating_sub(1))) {
        return Some(sense.clone());
    }
    senses.first().cloned()
}

pub fn select_sense(senses: &[String], target_word: &str) -> Result<Option<String>> {
    if senses.len() <= 1 {
        return Ok(senses.first().cloned());
    }
    let mut options: Vec<String> = senses
        .iter()
        .enumerate()
        .map(|(idx, s)| format!("#{:<2} {}", idx + 1, s))
        .collect();
    options.push("🔙 Cancel / Go back to card menu".to_string());
    let prompt = format!("Select sense for 【{}】:", target_word);
    Ok(Select::new(&prompt, options)
        .prompt()
        .ok()
        .and_then(|ans| parse_sense_choice(&ans, senses)))
}

pub enum Preparation {
    Season,
    Selected,
    Skip,
}

pub fn choose_preparation(title: &str, count: usize, selected_count: usize) -> Result<Preparation> {
    let noun = if count == 1 { "episode" } else { "episodes" };
    println!("\n {title}\n {count} {noun} detected\n");
    let second = if selected_count > 1 {
        format!("2. Prepare selected episodes only ({selected_count})")
    } else {
        "2. Prepare this episode only".to_owned()
    };
    let options = vec![
        "1. Prepare entire season",
        second.as_str(),
        "3. Skip preparation",
    ];
    let selected = Select::new(
        "Prepare this season for improved vocabulary extraction?",
        options,
    )
    .with_help_message(
        "Review sends dialogue and Sudachi tokens to your chosen provider. Esc cancels.",
    )
    .prompt()?;
    Ok(match selected.as_bytes().first() {
        Some(b'1') => Preparation::Season,
        Some(b'2') => Preparation::Selected,
        _ => Preparation::Skip,
    })
}

pub fn choose_provider(pending: &[u32]) -> Option<crate::preparation::Provider> {
    use crate::preparation::Provider;
    let episodes = pending
        .iter()
        .map(|n| format!("E{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let noun = if pending.len() == 1 {
        "episode"
    } else {
        "episodes"
    };
    println!("\n {} {noun} remaining ({episodes})", pending.len());
    let options = vec![
        format!("1. {}", Provider::Codex),
        format!("2. {}", Provider::Agy),
        "3. Skip preparation this time".to_owned(),
    ];
    let selection = Select::new("Which provider should review the subtitles?", options)
        .with_help_message(
            "Applies to all reviews this launch. Esc skips. Codex pauses at 10% quota.",
        )
        .prompt_skippable();
    match selection {
        Ok(Some(choice)) if choice.starts_with("1.") => Some(Provider::Codex),
        Ok(Some(choice)) if choice.starts_with("2.") => Some(Provider::Agy),
        Ok(_) => None,
        Err(err) => {
            eprintln!(" Skipping review: {err}");
            None
        }
    }
}
