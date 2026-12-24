mod cache;
mod codex;
mod progress;
mod provider;
mod review;
mod season;

#[cfg(test)]
mod tests;

use cache::Progress;
pub(crate) use provider::Provider;
pub(crate) use review::Decision;
use season::{Episode, Plan};

use crate::{config, nlp::JapaneseTokenizer, srt::SubtitleSentence};
use anyhow::{ensure, Context, Result};
use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const BATCH: usize = 100;
const MIN_BATCH: usize = 24;
const PLAN: &str = "plan.json";
pub const WORKER: &str = "--kotonoha-season-worker";

pub fn reuse(input: &Path, cues: &mut [SubtitleSentence]) {
    if let Some(ep) = Episode::detect(input) {
        if let Err(err) = Progress::load(&ep, cues) {
            eprintln!(" Could not load corrections: {err:#}");
        }
    }
}

pub async fn open_batch(items: &mut [(PathBuf, Vec<SubtitleSentence>)], client: &reqwest::Client) {
    let force = std::env::args().any(|arg| arg == "--prepare");
    let (episodes, groups) = collect_seasons(items, force);
    let mut ctx = BatchCtx {
        items,
        episodes: &episodes,
        client,
        force,
        reviewer: std::cell::OnceCell::new(),
    };
    for (folder, indices) in groups {
        if let Err(err) = ctx.run_season(&folder, &indices).await {
            eprintln!(" Preparation paused: {err:#}. Continuing with available vocabulary.");
        }
    }
}

fn collect_seasons(
    items: &mut [(PathBuf, Vec<SubtitleSentence>)],
    force: bool,
) -> (Vec<Option<Episode>>, BTreeMap<PathBuf, Vec<usize>>) {
    let mut episodes = Vec::with_capacity(items.len());
    let mut groups: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
    for (idx, (input, cues)) in items.iter_mut().enumerate() {
        let Some(ep) = Episode::detect(input) else {
            if force {
                eprintln!(
                    " Could not identify an episode number in {}",
                    input.display()
                );
            }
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

struct BatchCtx<'a> {
    items: &'a mut [(PathBuf, Vec<SubtitleSentence>)],
    episodes: &'a [Option<Episode>],
    client: &'a reqwest::Client,
    force: bool,
    reviewer: std::cell::OnceCell<Option<Provider>>,
}

impl BatchCtx<'_> {
    async fn run_season(&mut self, folder: &Path, indices: &[usize]) -> Result<()> {
        let path = folder.join(PLAN);
        if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
            return Ok(());
        }
        let guard = cache::lock(folder)?;
        let selected: Vec<_> = indices
            .iter()
            .filter_map(|&i| self.episodes[i].as_ref())
            .collect();
        let mut plan = if self.force || !path.exists() {
            Plan::choose(&selected)?
        } else {
            cache::read::<Plan>(&path)?.context("Missing preparation plan")?
        };
        for ep in selected {
            ensure!(!plan.pending.contains(&ep.number) || plan.includes(ep),
                "Saved preparation uses another version of episode {}. Use --prepare to choose again", ep.number);
        }
        self.refresh_pending(indices, &mut plan);
        if plan.pending.is_empty() {
            return cache::save(&path, &plan);
        }
        let Some(provider) = *self
            .reviewer
            .get_or_init(|| crate::ui::prompts::choose_provider(&plan.pending))
        else {
            return Ok(());
        };
        plan.provider = Some(provider);
        cache::save(&path, &plan)?;
        self.run_selected(indices, &mut plan, provider).await?;
        if !plan.pending.is_empty() {
            drop(guard);
            launch(folder)?;
            let count = plan.pending.len();
            let noun = if count == 1 { "episode" } else { "episodes" };
            println!(" Preparing {count} remaining {noun} in the background with {provider}.");
        }
        Ok(())
    }

    fn refresh_pending(&self, indices: &[usize], plan: &mut Plan) {
        for &idx in indices {
            let Some(ep) = &self.episodes[idx] else {
                continue;
            };
            if !plan.includes(ep) {
                continue;
            }
            plan.pending.retain(|n| *n != ep.number);
            if self.items[idx].1.iter().any(|cue| cue.review.is_none()) {
                plan.pending.push(ep.number);
            }
        }
        plan.pending.sort_unstable();
    }

    async fn run_selected(
        &mut self,
        indices: &[usize],
        plan: &mut Plan,
        provider: Provider,
    ) -> Result<()> {
        for &idx in indices {
            let Some(ep) = self.episodes[idx].as_ref() else {
                continue;
            };
            if !plan.includes(ep) {
                continue;
            }
            run_episode(ep, &mut self.items[idx].1, self.client, provider).await?;
            finish(plan, ep)?;
        }
        Ok(())
    }
}

fn finish(plan: &mut Plan, ep: &Episode) -> Result<()> {
    if plan.pending.contains(&ep.number) {
        plan.pending.retain(|n| *n != ep.number);
        cache::save(&ep.folder.join(PLAN), plan)?;
    }
    Ok(())
}

async fn run_episode(
    ep: &Episode,
    cues: &mut [SubtitleSentence],
    client: &reqwest::Client,
    provider: Provider,
) -> Result<()> {
    let progress = Progress::load(ep, cues)?;
    if progress.count() == cues.len() {
        return Ok(());
    }
    let dict = crate::session::resolve_show_user_dict(client, cues).await;
    let tokenizer = JapaneseTokenizer::new_without_normalizer_for_show(dict.as_deref())?;
    let reporter = progress::Reporter::new(ep, provider, cues.len(), progress.count());
    let mut runner = Runner {
        ep,
        tokenizer: &tokenizer,
        provider,
        progress,
        reporter,
    };
    runner.run(cues).await
}

struct Runner<'a> {
    ep: &'a Episode,
    tokenizer: &'a JapaneseTokenizer,
    provider: Provider,
    progress: Progress,
    reporter: progress::Reporter,
}

impl Runner<'_> {
    async fn run(&mut self, cues: &mut [SubtitleSentence]) -> Result<()> {
        while self.progress.count() < cues.len() {
            let start = self.progress.count();
            let end = cues.len().min(start + BATCH);
            if let Err(err) = self.review_range(cues, (start, end)).await {
                self.reporter.finish_paused();
                return Err(err);
            }
        }
        self.reporter.finish_ok(self.progress.count());
        Ok(())
    }

    async fn review_range(
        &mut self,
        cues: &mut [SubtitleSentence],
        range: (usize, usize),
    ) -> Result<()> {
        let mut pending = vec![range];
        while let Some((lo, hi)) = pending.pop() {
            self.reporter.begin_batch(lo, hi);
            let prompt = review::prompt(&self.ep.title, cues, (lo, hi), self.tokenizer)?;
            let batch = &mut cues[lo..hi];
            let outcome = match self.provider.review(prompt).await {
                Ok(decisions) => self.progress.commit(batch, decisions, self.provider),
                Err(err) => Err(err),
            };
            match outcome {
                Ok(()) => self.reporter.finish_batch(self.progress.count()),
                Err(err) if can_split(hi - lo, &err) => {
                    let mid = lo + (hi - lo) / 2;
                    self.reporter.log_split((lo, hi), mid, &err);
                    pending.push((mid, hi));
                    pending.push((lo, mid));
                }
                Err(err) => return Err(err),
            }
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

fn launch(folder: &Path) -> Result<()> {
    let log = std::fs::File::create(folder.join("background.log"))?;
    let mut child = Command::new(std::env::current_exe()?)
        .arg(WORKER)
        .arg(folder.file_name().context("Missing season key")?)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .process_group(0)
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub async fn background(key: &str) -> Result<()> {
    ensure!(
        key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid season key"
    );
    let folder = config::default_data_dir().join("corrections").join(key);
    let _guard = cache::lock(&folder)?;
    let mut plan: Plan = cache::read(&folder.join(PLAN))?.context("Missing preparation plan")?;
    let provider = plan.provider.context("Preparation was skipped")?;
    let client = crate::ai::build_http_client();
    for number in plan.pending.clone() {
        let input = plan.approved.get(&number).context("Unapproved episode")?;
        let ep = Episode::detect(input).context("Invalid episode path")?;
        ensure!(
            ep.number == number && ep.folder == folder && !input.is_symlink(),
            "Episode identity changed"
        );
        let Some(mut cues) = crate::load_single_input(input).filter(|c| !c.is_empty()) else {
            if number == 1 {
                anyhow::bail!("Episode 1 is unavailable")
            }
            continue;
        };
        run_episode(&ep, &mut cues, &client, provider).await?;
        finish(&mut plan, &ep)?;
    }
    Ok(())
}
