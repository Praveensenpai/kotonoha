use super::{cache, codex, Provider, BATCH};
use anyhow::{Context, Result};
use std::{
    fs::File,
    path::{Path, PathBuf},
};

pub(super) const INITIAL_COST: f64 = 3.0;
pub(super) const RESERVE: f64 = 12.0;
const SMOOTHING_OLD: f64 = 0.75;
const SMOOTHING_NEW: f64 = 0.25;
pub(super) const LOCK_FILE: &str = "codex.lock";
pub(super) const COST_FILE: &str = "codex-cost.json";

pub(super) trait Quota {
    fn limit(&self) -> Result<usize>;
    async fn completed(&mut self, lines: usize, drained: bool) -> Result<()>;
}

pub(super) enum Schedule {
    Agy(usize),
    Codex {
        budget: Budget,
        path: PathBuf,
        _guard: File,
    },
}

impl Schedule {
    pub async fn start(provider: Provider, parallelism: usize) -> Result<Self> {
        if provider == Provider::Agy {
            return Ok(Self::Agy(parallelism));
        }
        let dir = crate::config::default_data_dir().join("corrections");
        let guard = acquire_lock(&dir).await?;
        let quota = codex::status().await?;
        Self::start_with_guard(&dir, guard, quota)
    }

    fn start_with_guard(dir: &Path, guard: File, quota: codex::CodexQuotaStatus) -> Result<Self> {
        let path = dir.join(COST_FILE);
        let cost = read_cost(&path)?;
        let mut budget = Budget::new(quota.remaining, cost);
        budget.resets_at = quota.resets_at;
        budget.limit()?;
        Ok(Self::Codex {
            budget,
            path,
            _guard: guard,
        })
    }

    pub(super) fn limit(&self) -> Result<usize> {
        match self {
            Self::Agy(n) => Ok(*n),
            Self::Codex { budget, .. } => budget.limit(),
        }
    }

    pub(super) async fn completed(&mut self, lines: usize, drained: bool) -> Result<()> {
        let Self::Codex { budget, path, .. } = self else {
            return Ok(());
        };
        let quota = codex::status().await?;
        budget.resets_at = quota.resets_at;
        budget.observe(quota.remaining, lines);
        if drained && budget.should_persist() {
            cache::save(path, &budget.estimate()).context("Could not save Codex cost estimate")?;
        }
        Ok(())
    }
}

impl Quota for Schedule {
    fn limit(&self) -> Result<usize> {
        Schedule::limit(self)
    }

    async fn completed(&mut self, lines: usize, drained: bool) -> Result<()> {
        Schedule::completed(self, lines, drained).await
    }
}

pub(super) async fn acquire_lock(dir: &Path) -> Result<File> {
    std::fs::create_dir_all(dir)?;
    // Serialize concurrent Codex episodes across processes.
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))?;
    let guard = tokio::task::spawn_blocking(move || {
        file.lock()?;
        Ok::<_, std::io::Error>(file)
    })
    .await??;
    Ok(guard)
}

pub(super) fn read_cost(path: &Path) -> Result<f64> {
    let raw = cache::read::<f64>(path)?;
    Ok(raw
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value.max(INITIAL_COST))
        .unwrap_or(INITIAL_COST))
}

pub(super) struct Budget {
    initial: f64,
    remaining: f64,
    completed: usize,
    cost: f64,
    resets_at: Option<i64>,
}

impl Budget {
    pub(super) fn new(remaining: f64, cost: f64) -> Self {
        let sanitized = if cost.is_finite() && cost > 0.0 {
            cost.max(INITIAL_COST)
        } else {
            INITIAL_COST
        };
        Self {
            initial: remaining,
            remaining,
            completed: 0,
            cost: sanitized,
            resets_at: None,
        }
    }

    pub(super) fn observe(&mut self, remaining: f64, lines: usize) {
        if remaining > self.remaining {
            // Discard the partial sample across a quota reset.
            *self = Self::new(remaining, self.cost);
            return;
        }
        self.completed += lines;
        self.remaining = remaining;
    }

    pub(super) fn should_persist(&self) -> bool {
        self.completed >= BATCH && self.remaining < self.initial
    }

    pub(super) fn estimate(&self) -> f64 {
        if !self.should_persist() {
            return self.cost;
        }
        // Concurrent calls can be billed together. Use the whole episode's delta.
        let observed = (self.initial - self.remaining) * (BATCH as f64) / self.completed as f64;
        (SMOOTHING_OLD * self.cost + SMOOTHING_NEW * observed).max(INITIAL_COST)
    }

    pub(super) fn limit(&self) -> Result<usize> {
        // Option A: base concurrency & pause threshold on live reported quota
        // rather than subtracting cumulative 3% per completed batch across the episode.
        let available = self.remaining;
        let tier = quota_tier(available);
        // Never shrink per-slot reserve mid-episode from a partially billed snapshot.
        let cost = self.estimate().max(self.cost);
        let slots = if available > RESERVE {
            ((available - RESERVE) / cost).floor() as usize
        } else {
            0
        };
        let limit = tier.min(slots);
        if limit == 0 {
            return Err(anyhow::Error::new(codex::CodexQuotaExhausted {
                remaining: self.remaining,
                resets_at: self.resets_at,
                message: format!(
                    "Codex quota too low ({:.1}% reported). Need at least 18% and room for a {cost:.1}% batch plus a 12% reserve",
                    self.remaining
                ),
            }));
        }
        Ok(limit)
    }
}

fn quota_tier(available: f64) -> usize {
    if !available.is_finite() {
        return 0;
    }
    if available >= 50.0 {
        4
    } else if available >= 35.0 {
        3
    } else if available >= 25.0 {
        2
    } else if available >= 18.0 {
        1
    } else {
        0
    }
}
