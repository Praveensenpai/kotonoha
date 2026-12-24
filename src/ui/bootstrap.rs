use anyhow::Result;

use super::helpers::format_word_with_reading;
use super::kit::{run_multi_select, MultiSelectItem, MultiSelectSpec};
use super::theme::Theme;

fn select_vocab_words(
    title: &str,
    subtitle: &str,
    vocab_items: &[(String, usize, String)],
) -> Result<Vec<String>> {
    if vocab_items.is_empty() {
        return Ok(Vec::new());
    }
    let mut items: Vec<MultiSelectItem> = vocab_items
        .iter()
        .map(|(word, count, reading)| {
            let has_kanji = word.chars().any(|c| matches!(c, '\u{4E00}'..='\u{9FFF}'));
            let label = if has_kanji && word != reading && !reading.is_empty() {
                format!("{word} ({reading})")
            } else {
                word.clone()
            };
            MultiSelectItem::new(label, format!("{count}x"), Theme::CYAN)
        })
        .collect();
    let mut spec = MultiSelectSpec {
        title,
        subtitle,
        items: &mut items,
    };
    let Some(indices) = run_multi_select(&mut spec)? else {
        return Ok(Vec::new());
    };
    Ok(indices
        .into_iter()
        .filter_map(|i| vocab_items.get(i).map(|(w, _, _)| w.clone()))
        .collect())
}

fn manage_word_list(
    title: &str,
    subtitle: &str,
    empty_msg: &str,
    words: &[(String, String)],
) -> Result<Vec<String>> {
    if words.is_empty() {
        println!(" {empty_msg}");
        return Ok(Vec::new());
    }
    let mut items: Vec<MultiSelectItem> = words
        .iter()
        .map(|(w, r)| MultiSelectItem::new(format_word_with_reading(w, r), "", Theme::SUBTEXT))
        .collect();
    let mut spec = MultiSelectSpec {
        title,
        subtitle,
        items: &mut items,
    };
    let Some(indices) = run_multi_select(&mut spec)? else {
        return Ok(Vec::new());
    };
    Ok(indices
        .into_iter()
        .filter_map(|i| words.get(i).map(|(w, _)| w.clone()))
        .collect())
}

pub fn bootstrap_known_words(vocab_items: &[(String, usize, String)]) -> Result<Vec<String>> {
    let sub = format!("Select words you already know (top {})", vocab_items.len());
    select_vocab_words("Bootstrap Known Words", &sub, vocab_items)
}

pub fn bootstrap_ignored_names(vocab_items: &[(String, usize, String)]) -> Result<Vec<String>> {
    let sub = format!(
        "Select character names / proper nouns to ignore (top {})",
        vocab_items.len()
    );
    select_vocab_words("Bootstrap Ignored Names", &sub, vocab_items)
}

pub fn manage_known_words(words: &[(String, String)]) -> Result<Vec<String>> {
    manage_word_list(
        "Known Words",
        "Check words to REMOVE from your known list",
        "No words currently marked as known.",
        words,
    )
}

pub fn manage_ignored_words(words: &[(String, String)]) -> Result<Vec<String>> {
    manage_word_list(
        "Ignored Words",
        "Check words to REMOVE from your ignore list",
        "No words currently ignored.",
        words,
    )
}

pub fn manage_mined_words(words: &[(String, String)]) -> Result<Vec<String>> {
    manage_word_list(
        "Mined Words",
        "Check words to REMOVE from your mined list",
        "No words currently marked as mined.",
        words,
    )
}
