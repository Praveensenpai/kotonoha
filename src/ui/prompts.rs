use anyhow::Result;

use super::kit::{run_select, SelectItem, SelectSpec};
use super::theme::Theme;
use super::SessionMode;

pub fn select_session_mode(
    i1_count: usize,
    single_word_count: usize,
    known_lines_count: usize,
) -> Result<SessionMode> {
    let items = vec![
        SelectItem::simple("Mine i+1 Candidate Cards")
            .with_badge(format!("{i1_count} ready"), Theme::GREEN)
            .with_detail("Mine sentences containing exactly one unknown word."),
        SelectItem::simple("Single-Word Unknowns")
            .with_badge(format!("{single_word_count} words"), Theme::YELLOW)
            .with_detail("Focus on isolated unknown vocabulary terms."),
        SelectItem::simple("Explore Subtitles by Difficulty")
            .with_badge("i+0 -> i+n", Theme::CYAN)
            .with_detail("Browse every subtitle line sorted from easiest to hardest."),
        SelectItem::simple("Review & Verify Known Sentences")
            .with_badge(format!("{known_lines_count} lines"), Theme::LAVENDER)
            .with_detail("Double-check lines kotonoha considers fully known."),
        SelectItem::simple("Exit").with_detail("Close this mining session."),
    ];
    let spec = SelectSpec {
        title: "Session Mode",
        subtitle: "Choose how to mine this episode",
        help: "Use arrows or 1-5 to pick a mode.",
        items: &items,
        default_idx: 0,
    };
    Ok(match run_select(&spec)? {
        Some(0) => SessionMode::MineI1Candidates,
        Some(1) => SessionMode::SingleWordUnknowns,
        Some(2) => SessionMode::Explore,
        Some(3) => SessionMode::ReviewKnownLines,
        _ => SessionMode::Exit,
    })
}

pub fn ask_next_batch(
    next_batch: usize,
    total_batches: usize,
    remaining_lines: usize,
) -> Result<bool> {
    let subtitle =
        format!("Batch {next_batch}/{total_batches} · {remaining_lines} candidate lines remaining");
    let items = vec![
        SelectItem::simple(format!("Continue to Batch {next_batch}/{total_batches}"))
            .with_badge(format!("{remaining_lines} left"), Theme::GREEN)
            .with_detail("Prepare AI analysis for the next batch and keep mining."),
        SelectItem::simple("Finish & Exit")
            .with_detail("Save progress and return to the terminal or Home Hub."),
    ];
    let spec = SelectSpec {
        title: "Next Batch",
        subtitle: &subtitle,
        help: "Continue mining or stop here.",
        items: &items,
        default_idx: 0,
    };
    Ok(matches!(run_select(&spec)?, Some(0)))
}

pub fn select_sense(senses: &[String], target_word: &str) -> Result<Option<String>> {
    if senses.len() <= 1 {
        return Ok(senses.first().cloned());
    }
    let title = format!("Select Sense · {target_word}");
    let mut items: Vec<SelectItem> = senses
        .iter()
        .enumerate()
        .map(|(idx, s)| {
            SelectItem::simple(s.clone()).with_badge(format!("#{}", idx + 1), Theme::CYAN)
        })
        .collect();
    items.push(
        SelectItem::simple("Cancel / Go back")
            .with_detail("Return to the card dashboard without changing sense."),
    );
    let spec = SelectSpec {
        title: &title,
        subtitle: "Pick the dictionary sense that matches this sentence",
        help: "Esc cancels.",
        items: &items,
        default_idx: 0,
    };
    Ok(run_select(&spec)?.and_then(|idx| senses.get(idx).cloned()))
}

pub struct CodexDisabledInfo {
    pub remaining: f64,
    pub resets_at: Option<i64>,
}

pub fn format_reset_countdown(resets_at: Option<i64>) -> String {
    let Some(target) = resets_at else {
        return "quota low".to_string();
    };
    let now = chrono::Utc::now().timestamp();
    let secs = target.saturating_sub(now);
    if secs <= 0 {
        return "reset due".to_string();
    }
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let rem_secs = secs % 60;
    if days > 0 {
        format!("resets in {days}d {hours:02}h {mins:02}m")
    } else if hours > 0 {
        format!("resets in {hours}h {mins:02}m {rem_secs:02}s")
    } else {
        format!("resets in {mins:02}m {rem_secs:02}s")
    }
}

fn build_codex_item(codex_disabled: Option<&CodexDisabledInfo>) -> SelectItem {
    use crate::preparation::Provider;
    match codex_disabled {
        Some(info) => {
            let countdown = format_reset_countdown(info.resets_at);
            SelectItem::simple(format!(
                "{} (paused: {:.1}%)",
                Provider::Codex,
                info.remaining
            ))
            .with_badge(countdown, Theme::RED)
            .with_detail(
                "Codex quota is below the safe review threshold. Choose agy or skip for now.",
            )
            .with_disabled(true)
        }
        None => SelectItem::simple(Provider::Codex.to_string())
            .with_badge("quota-aware", Theme::CYAN)
            .with_detail("Uses 1-4 concurrent batches and pauses below 18% remaining quota."),
    }
}

pub fn choose_provider(
    pending: &[u32],
    codex_disabled: Option<&CodexDisabledInfo>,
) -> Option<crate::preparation::Provider> {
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
    let subtitle = format!("{} {noun} remaining ({episodes})", pending.len());
    let items = vec![
        build_codex_item(codex_disabled),
        SelectItem::simple(Provider::Agy.to_string())
            .with_badge("streaming", Theme::LAVENDER)
            .with_detail("Reviews selected episodes with Gemini Helium High."),
        SelectItem::simple("Skip review this time")
            .with_detail("Continue immediately using Sudachi tokenization and any cached lines."),
    ];
    let spec = SelectSpec {
        title: "Subtitle Review",
        subtitle: &subtitle,
        help: "This launch only. Esc skips.",
        items: &items,
        default_idx: usize::from(codex_disabled.is_some()),
    };
    let resets_at = codex_disabled.and_then(|c| c.resets_at);
    let picked = if codex_disabled.is_some() {
        super::kit::run_select_live(&spec, |item| {
            if item.disabled {
                item.badge = format_reset_countdown(resets_at);
            }
        })
    } else {
        run_select(&spec)
    };
    match picked {
        Ok(Some(0)) => Some(Provider::Codex),
        Ok(Some(1)) => Some(Provider::Agy),
        Ok(_) => None,
        Err(err) => {
            eprintln!(" Skipping review: {err}");
            None
        }
    }
}
