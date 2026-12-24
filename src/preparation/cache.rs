use super::{season::Episode, Decision, Provider};
use crate::srt::SubtitleSentence;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

pub(super) fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let file = tempfile::NamedTempFile::new_in(path.parent().context("Missing cache directory")?)?;
    serde_json::to_writer(file.as_file(), value)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

pub(super) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match File::open(path) {
        Ok(file) => {
            Ok(Some(serde_json::from_reader(file).with_context(|| {
                format!("Invalid file {}", path.display())
            })?))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

pub(super) fn lock(folder: &Path) -> Result<File> {
    fs::create_dir_all(folder)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("review.lock"))?;
    file.try_lock()
        .context("Another session is preparing this season")?;
    Ok(file)
}

#[derive(Serialize, Deserialize)]
struct Row {
    start_ms: u64,
    end_ms: u64,
    original: String,
    provider: Provider,
    review: Decision,
}

pub(super) struct Progress {
    path: PathBuf,
    rows: Vec<Row>,
}

impl Progress {
    pub fn load(ep: &Episode, cues: &mut [SubtitleSentence]) -> Result<Self> {
        let mut hash = md5::Context::new();
        for cue in cues.iter() {
            hash.consume(serde_json::to_vec(&(
                cue.index,
                cue.start_ms,
                cue.end_ms,
                &cue.text,
                &cue.actor,
            ))?);
        }
        let path = ep
            .folder
            .join(format!("episode-{}-{:x}.json", ep.number, hash.compute()));
        let rows: Vec<Row> = read(&path)?.unwrap_or_default();
        ensure!(rows.len() <= cues.len(), "Too many cached rows");
        for (id, row) in rows.iter().enumerate() {
            let cue = &cues[id];
            ensure!(
                row.original == cue.text
                    && row.start_ms == cue.start_ms
                    && row.end_ms == cue.end_ms,
                "Stale correction cache"
            );
            row.review.validate(id, &cue.text)?;
        }
        for (cue, row) in cues.iter_mut().zip(&rows) {
            cue.review = Some(row.review.clone());
        }
        Ok(Self { path, rows })
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    pub fn commit(
        &mut self,
        batch: &mut [SubtitleSentence],
        decisions: Vec<Decision>,
        provider: Provider,
    ) -> Result<()> {
        if decisions.len() != batch.len() {
            return Err(anyhow::anyhow!("Incomplete review batch")).context(super::InvalidBatch);
        }
        for (id, (cue, review)) in batch.iter().zip(&decisions).enumerate() {
            review
                .validate(self.count() + id, &cue.text)
                .context(super::InvalidBatch)?;
        }
        let start = self.count();
        for (cue, review) in batch.iter().zip(decisions) {
            self.rows.push(Row {
                start_ms: cue.start_ms,
                end_ms: cue.end_ms,
                original: cue.text.clone(),
                provider,
                review,
            });
        }
        save(&self.path, &self.rows)?;
        for (cue, row) in batch.iter_mut().zip(&self.rows[start..]) {
            cue.review = Some(row.review.clone());
        }
        Ok(())
    }
}
