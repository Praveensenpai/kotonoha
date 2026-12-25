use super::runner::Runner;
use super::schedule::{
    acquire_lock, read_cost, Budget, Quota, Schedule, COST_FILE, INITIAL_COST, RESERVE,
};
use super::{cache, progress, Episode, InvalidBatch, Progress, Provider};
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;
use anyhow::{anyhow, Result};
use serde_json::json;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::Duration;

fn cues(count: usize) -> Vec<SubtitleSentence> {
    (0..count)
        .map(|i| SubtitleSentence {
            index: i + 1,
            text: "本".to_owned(),
            start_ms: (i as u64) * 1000,
            end_ms: (i as u64) * 1000 + 800,
            actor: None,
            review: None,
            video_path: None,
        })
        .collect()
}

fn accept_ids(prompt: &str) -> Vec<super::Decision> {
    let payload: serde_json::Value =
        serde_json::from_str(prompt.lines().last().expect("prompt payload")).expect("json");
    payload["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| {
            let id = line["id"].as_u64().expect("id") as usize;
            serde_json::from_value(json!({"id": id, "tokens": []})).expect("decision")
        })
        .collect()
}

fn prompt_range(prompt: &str) -> (usize, usize) {
    let payload: serde_json::Value =
        serde_json::from_str(prompt.lines().last().expect("prompt payload")).expect("json");
    let lines = payload["lines"].as_array().expect("lines");
    let lo = lines.first().expect("first")["id"].as_u64().expect("lo") as usize;
    let hi = lines.last().expect("last")["id"].as_u64().expect("hi") as usize + 1;
    (lo, hi)
}

fn test_runner<'a>(
    ep: &'a Episode,
    tokenizer: &'a JapaneseTokenizer,
    cues: &mut [SubtitleSentence],
    provider: Provider,
) -> Result<Runner<'a>> {
    let progress = Progress::load(ep, cues)?;
    let reporter = progress::Reporter::new(ep, provider, cues.len(), progress.count());
    Ok(Runner {
        ep,
        tokenizer,
        provider,
        progress,
        reporter,
    })
}

struct MockQuota {
    budget: Budget,
    reports: VecDeque<Result<f64>>,
    checks: Arc<AtomicUsize>,
    drained_seen: Arc<AtomicUsize>,
}

impl MockQuota {
    fn new(initial: f64, cost: f64, reports: impl IntoIterator<Item = Result<f64>>) -> Self {
        Self {
            budget: Budget::new(initial, cost),
            reports: reports.into_iter().collect(),
            checks: Arc::new(AtomicUsize::new(0)),
            drained_seen: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl Quota for MockQuota {
    fn limit(&self) -> Result<usize> {
        self.budget.limit()
    }

    async fn completed(&mut self, lines: usize, drained: bool) -> Result<()> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        if drained {
            self.drained_seen.fetch_add(1, Ordering::SeqCst);
        }
        let next = self
            .reports
            .pop_front()
            .unwrap_or_else(|| Err(anyhow!("Quota unavailable")))?;
        self.budget.observe(next, lines);
        Ok(())
    }
}

#[test]
fn adaptive_concurrency_matches_all_quota_tiers() {
    for (remaining, expected) in [
        (100.0, 4),
        (50.0, 4),
        (49.9, 3),
        (35.0, 3),
        (34.9, 2),
        (25.0, 2),
        (24.9, 1),
        (18.0, 1),
    ] {
        let budget = Budget::new(remaining, INITIAL_COST);
        assert_eq!(budget.limit().expect("allowed"), expected, "{remaining}%");
    }
    for remaining in [17.9, 15.0, 12.0, 10.1, 10.0, 0.0, f64::NAN] {
        let budget = Budget::new(remaining, INITIAL_COST);
        assert!(budget.limit().is_err(), "{remaining}% should pause");
    }
}

#[test]
fn reserve_and_learned_cost_cap_concurrency_and_account_for_lag() {
    // 25% with 7% learned cost leaves 13% over the 12% reserve -> only 1 slot.
    let capped = Budget::new(25.0, 7.0);
    assert_eq!(capped.limit().expect("one slot"), 1);

    // 18% with 6.5% learned cost cannot fit even one batch above 12% reserve.
    let blocked = Budget::new(18.0, 6.5);
    assert!(blocked.limit().is_err());

    // Option A: trust live reported quota across batches instead of deducting cumulative 3% per batch.
    let mut steady = Budget::new(22.0, INITIAL_COST);
    assert_eq!(steady.limit().expect("one slot at 22%"), 1);
    for _ in 0..8 {
        steady.observe(22.0, 50);
        assert_eq!(
            steady
                .limit()
                .expect("keeps running while meter reports 22%"),
            1
        );
    }
    steady.observe(17.9, 50);
    assert!(steady.limit().is_err(), "real 17.9% must pause");

    // Partial billing mid-episode must not shrink per-slot reserve below prior cost.
    // With live remaining 29% and prior 6% cost: floor((29 - 12) / 6) = 2 (tier 2).
    let mut high_prior = Budget::new(30.0, 6.0);
    high_prior.observe(29.0, 50);
    assert_eq!(high_prior.limit().expect("uses prior 6% cost"), 2);
    assert!(high_prior.estimate() < 6.0);
}

#[test]
fn learned_cost_smooths_persists_resets_and_sanitizes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(COST_FILE);
    assert_eq!(read_cost(&path)?, INITIAL_COST);

    let mut budget = Budget::new(60.0, INITIAL_COST);
    budget.observe(55.0, 50);
    assert!(budget.should_persist());
    let learned = budget.estimate();
    assert!((learned - 3.5).abs() < 1e-9);
    cache::save(&path, &learned)?;
    assert!((read_cost(&path)? - 3.5).abs() < 1e-9);

    // Flat delayed report must not decay a learned higher cost.
    let mut flat = Budget::new(60.0, 5.0);
    flat.observe(60.0, 50);
    assert!(!flat.should_persist());
    assert_eq!(flat.estimate(), 5.0);

    // Quota reset discards the partial sample while keeping learned cost.
    let mut reset = Budget::new(40.0, 5.0);
    reset.observe(30.0, 50);
    reset.observe(95.0, 50);
    assert!(!reset.should_persist());
    assert_eq!(reset.estimate(), 5.0);

    // Floor prevents shrinking below INITIAL_COST.
    let mut cheap = Budget::new(60.0, INITIAL_COST);
    cheap.observe(59.0, 50);
    assert_eq!(cheap.estimate(), INITIAL_COST);

    // Invalid persisted values fall back to INITIAL_COST.
    cache::save(&path, &-2.0)?;
    assert_eq!(read_cost(&path)?, INITIAL_COST);
    assert_eq!(RESERVE, 12.0);
    Ok(())
}

#[tokio::test]
async fn codex_lock_serializes_access_and_agy_stays_independent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let lock_dir = dir.path().join("corrections");
    let first = acquire_lock(&lock_dir).await?;
    let acquired = Arc::new(AtomicUsize::new(0));
    let flag = Arc::clone(&acquired);
    let second_dir = lock_dir.clone();
    let waiter = tokio::spawn(async move {
        let _guard = acquire_lock(&second_dir).await.expect("second lock");
        flag.store(1, Ordering::SeqCst);
    });
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert_eq!(acquired.load(Ordering::SeqCst), 0);
    drop(first);
    waiter.await?;
    assert_eq!(acquired.load(Ordering::SeqCst), 1);

    let agy = Schedule::start(Provider::Agy, 3).await?;
    assert_eq!(agy.limit()?, 3);
    Ok(())
}

#[tokio::test]
async fn runner_completes_out_of_order_and_splits_fifty_to_twenty_five() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut ep = Episode::detect(Path::new("Show - 01.mkv")).expect("episode");
    ep.folder = dir.path().to_owned();
    let mut lines = cues(100);
    let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
    let mut runner = test_runner(&ep, &tokenizer, &mut lines, Provider::Codex)?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_ref = Arc::clone(&seen);
    let fail_once = Arc::new(AtomicUsize::new(0));
    let fail_ref = Arc::clone(&fail_once);

    let quota = MockQuota::new(55.0, INITIAL_COST, [Ok(52.0), Ok(49.0), Ok(46.0), Ok(43.0)]);
    let checks = Arc::clone(&quota.checks);
    let drained = Arc::clone(&quota.drained_seen);
    runner
        .run_with(&mut lines, quota, move |prompt| {
            let range = prompt_range(&prompt);
            seen_ref.lock().expect("lock").push(range);
            let fail = Arc::clone(&fail_ref);
            async move {
                if range == (0, 50) && fail.fetch_add(1, Ordering::SeqCst) == 0 {
                    tokio::time::sleep(Duration::from_millis(40)).await;
                    return Err(anyhow!("Codex review timed out").context(InvalidBatch));
                }
                if range == (0, 50) {
                    tokio::time::sleep(Duration::from_millis(40)).await;
                } else {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                Ok(accept_ids(&prompt))
            }
        })
        .await?;

    let calls = seen.lock().expect("lock").clone();
    assert!(calls.contains(&(0, 25)) && calls.contains(&(25, 50)));
    assert_eq!(checks.load(Ordering::SeqCst), 4);
    assert!(drained.load(Ordering::SeqCst) >= 1);
    assert_eq!(lines.iter().filter(|c| c.review.is_some()).count(), 100);
    let mut fresh = cues(100);
    assert_eq!(Progress::load(&ep, &mut fresh)?.count(), 100);
    Ok(())
}

#[tokio::test]
async fn runner_drains_inflight_and_saves_results_when_quota_pauses_or_fails() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut ep = Episode::detect(Path::new("Show - 01.mkv")).expect("episode");
    ep.folder = dir.path().to_owned();
    let mut lines = cues(200);
    let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
    let mut runner = test_runner(&ep, &tokenizer, &mut lines, Provider::Codex)?;
    let dispatched = Arc::new(Mutex::new(Vec::new()));
    let dispatched_ref = Arc::clone(&dispatched);

    let quota = MockQuota::new(30.0, INITIAL_COST, [Ok(17.0), Ok(17.0)]);
    let err = runner
        .run_with(&mut lines, quota, move |prompt| {
            let range = prompt_range(&prompt);
            dispatched_ref.lock().expect("lock").push(range);
            async move {
                let delay = if range == (0, 50) { 10 } else { 50 };
                tokio::time::sleep(Duration::from_millis(delay)).await;
                Ok(accept_ids(&prompt))
            }
        })
        .await
        .expect_err("pause below 18%");
    assert!(err.to_string().contains("quota too low"));
    assert_eq!(dispatched.lock().expect("lock").len(), 2);

    let mut fresh = cues(200);
    assert_eq!(Progress::load(&ep, &mut fresh)?.count(), 100);

    // Unavailable quota after first completion stops new dispatch while saving active work.
    let mut ep2 = Episode::detect(Path::new("Show - 02.mkv")).expect("episode");
    ep2.folder = dir.path().to_owned();
    let mut lines2 = cues(150);
    let mut runner2 = test_runner(&ep2, &tokenizer, &mut lines2, Provider::Codex)?;
    let dispatched2 = Arc::new(AtomicUsize::new(0));
    let count_ref = Arc::clone(&dispatched2);
    let quota2 = MockQuota::new(30.0, INITIAL_COST, [Err(anyhow!("Quota unavailable"))]);
    let err2 = runner2
        .run_with(&mut lines2, quota2, move |prompt| {
            count_ref.fetch_add(1, Ordering::SeqCst);
            let range = prompt_range(&prompt);
            async move {
                let delay = if range == (0, 50) { 10 } else { 40 };
                tokio::time::sleep(Duration::from_millis(delay)).await;
                Ok(accept_ids(&prompt))
            }
        })
        .await
        .expect_err("unavailable quota stops dispatch");
    assert!(err2.to_string().contains("Quota unavailable"));
    assert_eq!(dispatched2.load(Ordering::SeqCst), 2);
    let mut fresh2 = cues(150);
    assert_eq!(Progress::load(&ep2, &mut fresh2)?.count(), 100);
    Ok(())
}
