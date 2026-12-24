mod cache;
mod codex;
mod progress;
mod provider;
mod review;
mod runner;
mod schedule;
mod season;

#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod schedule_tests;
#[cfg(test)]
mod tests;

use cache::Progress;
pub(crate) use provider::Provider;
pub(crate) use review::Decision;
use season::Episode;

use crate::{config, srt::SubtitleSentence};
use anyhow::Result;
use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

const BATCH: usize = 50;
const MIN_BATCH: usize = 24;

pub fn reuse(input: &Path, cues: &mut [SubtitleSentence]) {
    if let Some(ep) = Episode::detect(input) {
        if let Err(err) = Progress::load(&ep, cues) {
            eprintln!(" Could not load corrections: {err:#}");
        }
    }
}

pub async fn open_batch(
    items: &mut [(PathBuf, Vec<SubtitleSentence>)],
    client: &reqwest::Client,
    settings: &config::PreparationSettings,
) {
    let (episodes, groups) = collect_seasons(items);
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return;
    }
    let mut ctx = BatchCtx {
        items,
        episodes: &episodes,
        client,
        parallelism: settings.parallelism(),
        reviewer: std::cell::OnceCell::new(),
    };
    for (folder, indices) in groups {
        if let Err(err) = ctx.run_group(&folder, &indices).await {
            eprintln!(" Preparation paused: {err:#}. Continuing with available vocabulary.");
        }
    }
}

fn collect_seasons(
    items: &mut [(PathBuf, Vec<SubtitleSentence>)],
) -> (Vec<Option<Episode>>, BTreeMap<PathBuf, Vec<usize>>) {
    let mut episodes = Vec::with_capacity(items.len());
    let mut groups: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
    for (idx, (input, cues)) in items.iter_mut().enumerate() {
        let Some(ep) = Episode::detect(input) else {
            episodes.push(None);
            continue;
        };
        if cues.is_empty() {
            episodes.push(None);
            continue;
        }
        load_cached_notice(&ep, cues);
        groups.entry(ep.folder.clone()).or_default().push(idx);
        episodes.push(Some(ep));
    }
    for indices in groups.values_mut() {
        indices.sort_by_key(|&i| episodes[i].as_ref().map(|e| e.number).unwrap_or(u32::MAX));
    }
    (episodes, groups)
}

fn load_cached_notice(ep: &Episode, cues: &mut [SubtitleSentence]) {
    match Progress::load(ep, cues) {
        Ok(cached) if cached.count() > 0 => println!(
            " Using {} reviewed lines for episode {}.",
            cached.count(),
            ep.number
        ),
        Ok(_) => {}
        Err(err) => eprintln!(" Could not load corrections: {err:#}"),
    }
}

fn unreviewed_indices(items: &[(PathBuf, Vec<SubtitleSentence>)], indices: &[usize]) -> Vec<usize> {
    indices
        .iter()
        .copied()
        .filter(|&idx| items[idx].1.iter().any(|cue| cue.review.is_none()))
        .collect()
}

fn pending_numbers(episodes: &[Option<Episode>], indices: &[usize]) -> Vec<u32> {
    let mut numbers: Vec<u32> = indices
        .iter()
        .filter_map(|&idx| episodes[idx].as_ref().map(|ep| ep.number))
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

struct BatchCtx<'a> {
    items: &'a mut [(PathBuf, Vec<SubtitleSentence>)],
    episodes: &'a [Option<Episode>],
    client: &'a reqwest::Client,
    parallelism: usize,
    reviewer: std::cell::OnceCell<Option<Provider>>,
}

impl BatchCtx<'_> {
    async fn run_group(&mut self, folder: &Path, indices: &[usize]) -> Result<()> {
        let pending = unreviewed_indices(self.items, indices);
        if pending.is_empty() {
            return Ok(());
        }
        let numbers = pending_numbers(self.episodes, &pending);
        let Some(provider) = *self
            .reviewer
            .get_or_init(|| crate::ui::prompts::choose_provider(&numbers))
        else {
            return Ok(());
        };
        let _guard = cache::lock(folder)?;
        for idx in pending {
            let Some(ep) = self.episodes[idx].as_ref() else {
                continue;
            };
            runner::run_episode(
                ep,
                &mut self.items[idx].1,
                self.client,
                (provider, self.parallelism),
            )
            .await?;
        }
        Ok(())
    }
}

#[derive(Debug)]
struct InvalidBatch;

impl std::fmt::Display for InvalidBatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Invalid review batch")
    }
}

fn can_split(len: usize, err: &anyhow::Error) -> bool {
    len >= 2 * MIN_BATCH && err.is::<InvalidBatch>()
}
