mod cache;
mod codex;
mod progress;
mod provider;
mod provider_prompt;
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
pub(crate) use progress::StatusCb;
pub(crate) use provider::Provider;
pub(crate) use provider_prompt::{format_codex_warning, CodexDisabledInfo};
pub(crate) use review::Decision;
use season::Episode;

use crate::{config, srt::SubtitleSentence};
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tokio::sync::oneshot;

const BATCH: usize = 50;
const MIN_BATCH: usize = 24;

pub(crate) struct ReviewPromptInfo {
    pub title: String,
    pub unreviewed_lines: usize,
    pub codex_warning: Option<String>,
    pub codex_available: bool,
    pub agy_available: bool,
}

pub(crate) struct ReviewHooks {
    pub choose: Box<dyn Fn(ReviewPromptInfo) -> oneshot::Receiver<Option<Provider>> + Send + Sync>,
    pub on_status: StatusCb,
}

pub(crate) async fn open_batch_with_hooks(
    items: &mut [(PathBuf, Vec<SubtitleSentence>)],
    client: &reqwest::Client,
    settings: &config::PreparationSettings,
    hooks: &ReviewHooks,
) -> String {
    let (episodes, groups) = collect_seasons(items);
    if groups.is_empty() {
        return "no episode detected".to_string();
    }
    let total_lines: usize = items.iter().map(|(_, cues)| cues.len()).sum();
    let cached_lines: usize = items
        .iter()
        .flat_map(|(_, cues)| cues.iter())
        .filter(|cue| cue.review.is_some())
        .count();
    let mut ctx = BatchCtx {
        items,
        episodes: &episodes,
        client,
        parallelism: settings.parallelism(),
        reviewer: None,
        codex_disabled: None,
        hooks,
        ran_any: false,
        skipped_by_user: false,
        paused_error: None,
        provider_label: None,
    };
    for (folder, indices) in groups {
        if let Err(err) = ctx.run_group(&folder, &indices).await {
            let msg = format!("{err:#}");
            eprintln!(" Preparation paused: {msg}. Continuing with available vocabulary.");
            (hooks.on_status)(&format!("Paused: {msg}"), -1.0);
            ctx.paused_error = Some(msg);
        }
    }
    ctx.summary(total_lines, cached_lines)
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

fn prompt_title(episodes: &[Option<Episode>], pending: &[usize]) -> String {
    let numbers = pending_numbers(episodes, pending);
    let show = pending
        .iter()
        .find_map(|&idx| episodes[idx].as_ref().map(|ep| ep.title.as_str()))
        .unwrap_or("Anime");
    if numbers.len() == 1 {
        format!("{show} · Episode {}", numbers[0])
    } else {
        format!("{show} · {} episodes", numbers.len())
    }
}

struct BatchCtx<'a> {
    items: &'a mut [(PathBuf, Vec<SubtitleSentence>)],
    episodes: &'a [Option<Episode>],
    client: &'a reqwest::Client,
    parallelism: usize,
    reviewer: Option<Option<Provider>>,
    codex_disabled: Option<CodexDisabledInfo>,
    hooks: &'a ReviewHooks,
    ran_any: bool,
    skipped_by_user: bool,
    paused_error: Option<String>,
    provider_label: Option<&'static str>,
}

impl BatchCtx<'_> {
    async fn resolve_reviewer(&mut self, pending: &[usize]) -> Option<Provider> {
        if let Some(choice) = self.reviewer {
            return choice;
        }
        let unreviewed_lines: usize = pending
            .iter()
            .map(|&idx| {
                self.items[idx]
                    .1
                    .iter()
                    .filter(|cue| cue.review.is_none())
                    .count()
            })
            .sum();
        let agy_available = config::cli_in_path("agy");
        let codex_available = self.codex_disabled.is_none() && config::cli_in_path("codex");
        let info = ReviewPromptInfo {
            title: prompt_title(self.episodes, pending),
            unreviewed_lines,
            codex_warning: self.codex_disabled.as_ref().map(format_codex_warning),
            codex_available,
            agy_available,
        };
        (self.hooks.on_status)("Waiting for review provider choice...", -1.0);
        let rx = (self.hooks.choose)(info);
        let choice = rx.await.ok().flatten();
        if choice.is_none() {
            self.skipped_by_user = true;
        }
        self.reviewer = Some(choice);
        choice
    }

    async fn run_pending_episodes(
        &mut self,
        pending: Vec<usize>,
        provider: Provider,
    ) -> Result<Option<CodexDisabledInfo>> {
        self.ran_any = true;
        self.provider_label = Some(match provider {
            Provider::Agy => "agy",
            Provider::Codex => "codex",
        });
        for idx in pending {
            let Some(ep) = self.episodes[idx].as_ref() else {
                continue;
            };
            let res = runner::run_episode(
                ep,
                &mut self.items[idx].1,
                self.client,
                (provider, self.parallelism),
                Some(std::sync::Arc::clone(&self.hooks.on_status)),
            )
            .await;
            let Err(err) = res else {
                continue;
            };
            let Some(q) = err.downcast_ref::<codex::CodexQuotaExhausted>() else {
                return Err(err);
            };
            return Ok(Some(CodexDisabledInfo {
                remaining: q.remaining,
                resets_at: q.resets_at,
            }));
        }
        Ok(None)
    }

    async fn run_group(&mut self, folder: &Path, indices: &[usize]) -> Result<()> {
        let _guard = cache::lock(folder)?;
        loop {
            let pending = unreviewed_indices(self.items, indices);
            if pending.is_empty() {
                return Ok(());
            }
            let Some(provider) = self.resolve_reviewer(&pending).await else {
                return Ok(());
            };
            let Some(info) = self.run_pending_episodes(pending, provider).await? else {
                return Ok(());
            };
            self.codex_disabled = Some(info);
            self.reviewer = None;
        }
    }

    fn summary(&self, total_lines: usize, cached_lines: usize) -> String {
        let reviewed_now: usize = self
            .items
            .iter()
            .flat_map(|(_, cues)| cues.iter())
            .filter(|cue| cue.review.is_some())
            .count();
        if let Some(err) = &self.paused_error {
            return format!("paused ({reviewed_now}/{total_lines}): {err}");
        }
        if self.ran_any {
            let who = self.provider_label.unwrap_or("review");
            return format!("{who} · {reviewed_now}/{total_lines} lines");
        }
        if self.skipped_by_user {
            return if cached_lines > 0 {
                format!("skipped ({cached_lines} cached)")
            } else {
                "skipped by user".to_string()
            };
        }
        format!("cached ({cached_lines}/{total_lines} lines)")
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
