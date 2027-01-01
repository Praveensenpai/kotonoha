use super::schedule::{Quota, Schedule};
use super::{can_split, progress, review, Episode, Progress, Provider, BATCH};
use crate::{nlp::JapaneseTokenizer, srt::SubtitleSentence};
use anyhow::Result;
use futures::{stream::FuturesUnordered, StreamExt};
use std::collections::VecDeque;
use std::future::Future;

pub(super) async fn run_episode(
    ep: &Episode,
    cues: &mut [SubtitleSentence],
    client: &reqwest::Client,
    (provider, parallelism): (Provider, usize),
    on_status: Option<progress::StatusCb>,
) -> Result<()> {
    let progress = Progress::load(ep, cues)?;
    if progress.count() == cues.len() {
        return Ok(());
    }
    if let Some(cb) = &on_status {
        cb(
            &format!(
                "Ep {} · checking {provider} & show dictionary...",
                ep.number
            ),
            -1.0,
        );
    }
    let schedule = Schedule::start(provider, parallelism).await?;
    let dict = crate::session::resolve_show_user_dict(client, cues).await;
    let tokenizer = JapaneseTokenizer::new_without_normalizer_for_show(dict.as_deref())?;
    let reporter =
        progress::Reporter::new_with_status(ep, provider, cues.len(), progress.count(), on_status);
    let mut runner = Runner {
        ep,
        tokenizer: &tokenizer,
        provider,
        progress,
        reporter,
    };
    runner.run(cues, schedule).await
}

pub(super) struct Runner<'a> {
    pub(super) ep: &'a Episode,
    pub(super) tokenizer: &'a JapaneseTokenizer,
    pub(super) provider: Provider,
    pub(super) progress: Progress,
    pub(super) reporter: progress::Reporter,
}

type Batch = (usize, usize);

pub(super) fn pending_batches(cues: &[SubtitleSentence]) -> VecDeque<Batch> {
    let mut pending = VecDeque::new();
    let mut start = 0;
    while start < cues.len() {
        if cues[start].review.is_some() {
            start += 1;
            continue;
        }
        let limit = cues.len().min(start + BATCH);
        let end = (start..limit)
            .find(|&i| cues[i].review.is_some())
            .unwrap_or(limit);
        pending.push_back((start, end));
        start = end;
    }
    pending
}

async fn dispatch<F, Fut>(
    range: Batch,
    review: &F,
    prompt: String,
) -> (Batch, Result<Vec<review::Decision>>)
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = Result<Vec<review::Decision>>>,
{
    (range, review(prompt).await)
}

fn update_limit(
    refresh: Result<()>,
    schedule: &impl Quota,
    limit: &mut usize,
    failure: &mut Option<anyhow::Error>,
) {
    match refresh.and_then(|()| schedule.limit()) {
        Ok(n) => *limit = n,
        Err(err) => {
            failure.get_or_insert(err);
        }
    }
}

impl Runner<'_> {
    fn prepare(&mut self, cues: &[SubtitleSentence], range: Batch) -> Result<String> {
        let prompt = review::prompt(&self.ep.title, cues, range, self.tokenizer)?;
        self.reporter.begin_batch(range);
        Ok(prompt)
    }

    async fn run(&mut self, cues: &mut [SubtitleSentence], schedule: Schedule) -> Result<()> {
        let provider = self.provider;
        self.run_with(cues, schedule, move |prompt| provider.review(prompt))
            .await
    }

    pub(super) async fn run_with<Q, F, Fut>(
        &mut self,
        cues: &mut [SubtitleSentence],
        mut schedule: Q,
        review: F,
    ) -> Result<()>
    where
        Q: Quota,
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<Vec<review::Decision>>>,
    {
        let mut pending = pending_batches(cues);
        let mut active = FuturesUnordered::new();
        let mut failure = None;
        let mut limit = schedule.limit()?;
        loop {
            let ready = failure.is_none() && active.len() < limit;
            if let Some(range) = pending.pop_front_if(|_| ready) {
                match self.prepare(cues, range) {
                    Ok(prompt) => active.push(dispatch(range, &review, prompt)),
                    Err(err) => failure = Some(err),
                }
                continue;
            }
            let Some((range, result)) = active.next().await else {
                break;
            };
            self.finish_batch(range, result, cues, (&mut pending, &mut failure));
            if failure.is_some() {
                continue;
            }
            // Save the result before checking quota. A pause still drains active requests.
            let refresh = schedule
                .completed(range.1 - range.0, active.is_empty())
                .await;
            if !pending.is_empty() {
                update_limit(refresh, &schedule, &mut limit, &mut failure);
            }
        }
        if let Some(err) = failure {
            self.reporter.finish_paused();
            return Err(err);
        }
        self.reporter.finish_ok(self.progress.count());
        Ok(())
    }

    fn finish_batch(
        &mut self,
        range: Batch,
        result: Result<Vec<review::Decision>>,
        cues: &mut [SubtitleSentence],
        (pending, failure): (&mut VecDeque<Batch>, &mut Option<anyhow::Error>),
    ) {
        let provider = self.provider;
        let outcome = result.and_then(|decisions| {
            self.progress
                .commit((range.0, &mut cues[range.0..range.1]), decisions, provider)
        });
        self.reporter.finish_batch(range, self.progress.count());
        if let Err(err) = outcome {
            self.handle_error(range, err, (pending, failure));
        }
    }

    fn handle_error(
        &self,
        (lo, hi): Batch,
        err: anyhow::Error,
        (pending, failure): (&mut VecDeque<Batch>, &mut Option<anyhow::Error>),
    ) {
        if failure.is_some() || !can_split(hi - lo, &err) {
            failure.get_or_insert(err);
            return;
        }
        let mid = lo + (hi - lo) / 2;
        self.reporter.log_split((lo, hi), mid, &err);
        pending.push_front((mid, hi));
        pending.push_front((lo, mid));
    }
}
