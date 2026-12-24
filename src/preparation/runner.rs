use super::{can_split, progress, review, Episode, Progress, Provider, BATCH};
use crate::{nlp::JapaneseTokenizer, srt::SubtitleSentence};
use anyhow::Result;
use futures::{stream::FuturesUnordered, StreamExt};
use std::collections::VecDeque;

pub(super) async fn run_episode(
    ep: &Episode,
    cues: &mut [SubtitleSentence],
    client: &reqwest::Client,
    (provider, parallelism): (Provider, usize),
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
    runner.run(cues, parallelism).await
}

struct Runner<'a> {
    ep: &'a Episode,
    tokenizer: &'a JapaneseTokenizer,
    provider: Provider,
    progress: Progress,
    reporter: progress::Reporter,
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

async fn dispatch(
    provider: Provider,
    range: Batch,
    prompt: String,
) -> (Batch, Result<Vec<review::Decision>>) {
    (range, provider.review(prompt).await)
}

impl Runner<'_> {
    fn prepare(&mut self, cues: &[SubtitleSentence], range: Batch) -> Result<String> {
        let prompt = review::prompt(&self.ep.title, cues, range, self.tokenizer)?;
        self.reporter.begin_batch(range);
        Ok(prompt)
    }

    async fn run(&mut self, cues: &mut [SubtitleSentence], parallelism: usize) -> Result<()> {
        let mut pending = pending_batches(cues);
        let mut active = FuturesUnordered::new();
        let mut failure = None;
        let provider = self.provider;
        loop {
            let ready = failure.is_none() && active.len() < parallelism;
            if let Some(range) = pending.pop_front_if(|_| ready) {
                match self.prepare(cues, range) {
                    Ok(prompt) => active.push(dispatch(provider, range, prompt)),
                    Err(err) => failure = Some(err),
                }
                continue;
            }
            let Some(((lo, hi), result)) = active.next().await else {
                break;
            };
            let outcome = result.and_then(|decisions| {
                self.progress
                    .commit((lo, &mut cues[lo..hi]), decisions, provider)
            });
            self.reporter.finish_batch((lo, hi), self.progress.count());
            let Err(err) = outcome else { continue };
            if failure.is_none() && can_split(hi - lo, &err) {
                let mid = lo + (hi - lo) / 2;
                self.reporter.log_split((lo, hi), mid, &err);
                pending.push_front((mid, hi));
                pending.push_front((lo, mid));
            } else {
                // Drain work already sent so successful siblings survive a pause.
                failure.get_or_insert(err);
            }
        }
        if let Some(err) = failure {
            self.reporter.finish_paused();
            return Err(err);
        }
        self.reporter.finish_ok(self.progress.count());
        Ok(())
    }
}
