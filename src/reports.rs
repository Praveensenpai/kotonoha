use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::dict::LookupResult;
#[cfg(test)]
use crate::miner::CandidateSentence;
use crate::preparation::Decision;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportEntry {
    pub reported_at: String,
    #[serde(default)]
    pub source_provider: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
    pub series_title: Option<String>,
    #[serde(default)]
    pub episode_label: Option<String>,
    pub video_path: PathBuf,
    pub cue_index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub speaker: Option<String>,
    pub sentence: String,
    pub before_context: Vec<String>,
    pub after_context: Vec<String>,
    pub target_word: String,
    pub target_surface: String,
    pub target_reading: String,
    pub dict_expression: String,
    pub dict_reading: String,
    pub dict_definition: String,
    pub tokenizer_warning: Option<String>,
    pub ai_suggestion: Option<String>,
    pub ai_translation_natural: Option<String>,
    pub ai_translation_literal: Option<String>,
    pub review: Option<Decision>,
}

pub struct ReportAiMeta<'a> {
    pub tokenizer_warning: Option<&'a str>,
    pub ai_suggestion: Option<&'a str>,
    pub ai_translation_natural: Option<&'a str>,
    pub ai_translation_literal: Option<&'a str>,
}

impl ReportEntry {
    #[cfg(test)]
    pub fn from_card(
        cand: &CandidateSentence,
        dict_info: &LookupResult,
        meta: ReportAiMeta<'_>,
    ) -> Self {
        Self {
            reported_at: Utc::now().to_rfc3339(),
            source_provider: Some("local".to_string()),
            source_id: None,
            series_title: cand.series_title.clone(),
            episode_label: None,
            video_path: cand.video_path.clone(),
            cue_index: cand.sentence.index,
            start_ms: cand.sentence.start_ms,
            end_ms: cand.sentence.end_ms,
            speaker: cand.sentence.actor.clone(),
            sentence: cand.sentence.text.clone(),
            before_context: cand.before_context.clone(),
            after_context: cand.after_context.clone(),
            target_word: cand.target_word.clone(),
            target_surface: cand.target_surface.clone(),
            target_reading: cand.target_reading.clone(),
            dict_expression: dict_info.expression.clone(),
            dict_reading: dict_info.reading.clone(),
            dict_definition: dict_info.definition.clone(),
            tokenizer_warning: meta.tokenizer_warning.map(str::to_owned),
            ai_suggestion: meta.ai_suggestion.map(str::to_owned),
            ai_translation_natural: meta.ai_translation_natural.map(str::to_owned),
            ai_translation_literal: meta.ai_translation_literal.map(str::to_owned),
            review: cand.sentence.review.clone(),
        }
    }

    pub fn from_example(
        ex: &crate::domain::SentenceExample,
        dict_info: &LookupResult,
        meta: ReportAiMeta<'_>,
    ) -> Self {
        Self {
            reported_at: Utc::now().to_rfc3339(),
            source_provider: Some(ex.identity.source().as_str().to_string()),
            source_id: Some(ex.identity.stable_source_id()),
            series_title: ex.source_title.clone(),
            episode_label: ex.episode_label.clone(),
            video_path: ex.local_video_path.clone().unwrap_or_default(),
            cue_index: ex.cue_index,
            start_ms: ex.start_ms,
            end_ms: ex.end_ms,
            speaker: ex.speaker.clone(),
            sentence: ex.sentence.clone(),
            before_context: ex.before_context.clone(),
            after_context: ex.after_context.clone(),
            target_word: ex.target_word.clone(),
            target_surface: ex.target_surface.clone(),
            target_reading: ex.target_reading.clone(),
            dict_expression: dict_info.expression.clone(),
            dict_reading: dict_info.reading.clone(),
            dict_definition: dict_info.definition.clone(),
            tokenizer_warning: meta.tokenizer_warning.map(str::to_owned),
            ai_suggestion: meta.ai_suggestion.map(str::to_owned),
            ai_translation_natural: meta.ai_translation_natural.map(str::to_owned),
            ai_translation_literal: meta.ai_translation_literal.map(str::to_owned),
            review: None,
        }
    }

    fn matches_key(&self, video_path: &Path, cue_index: usize, target_word: &str) -> bool {
        let self_is_local = self.source_provider.as_deref().is_none_or(|p| p == "local");
        self_is_local
            && self.video_path == video_path
            && self.cue_index == cue_index
            && self.target_word == target_word
    }

    fn matches_entry(&self, other: &ReportEntry) -> bool {
        match (
            &self.source_provider,
            &other.source_provider,
            &self.source_id,
            &other.source_id,
        ) {
            (Some(p1), Some(p2), Some(id1), Some(id2)) => {
                p1 == p2 && id1 == id2 && self.target_word == other.target_word
            }
            _ => self.matches_key(&other.video_path, other.cue_index, &other.target_word),
        }
    }
}

pub fn reports_file_path() -> PathBuf {
    crate::config::default_data_dir().join("reports.jsonl")
}

pub fn read_reports(path: &Path) -> Result<Vec<ReportEntry>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let reader = BufReader::new(File::open(path)?);
    let mut entries = Vec::new();
    for line in reader.split(b'\n') {
        if let Ok(entry) = serde_json::from_slice::<ReportEntry>(&line?) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

#[cfg(test)]
pub fn is_reported(path: &Path, video_path: &Path, cue_index: usize, target_word: &str) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let reader = BufReader::new(file);
    for line in reader.split(b'\n').map_while(Result::ok) {
        if let Ok(entry) = serde_json::from_slice::<ReportEntry>(&line) {
            if entry.matches_key(video_path, cue_index, target_word) {
                return true;
            }
        }
    }
    false
}

// Lock a separate inode because delete replaces the reports file atomically.
fn lock_reports(path: &Path) -> Result<File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("jsonl.lock"))?;
    lock.lock()?;
    Ok(lock)
}

pub fn delete_report(path: &Path, target: &ReportEntry) -> Result<bool> {
    let _lock = lock_reports(path)?;
    if !path.try_exists()? {
        return Ok(false);
    }
    let mut replacement = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    let mut input = BufReader::new(File::open(path)?);
    let mut bytes = Vec::new();
    let mut deleted = false;
    while input.read_until(b'\n', &mut bytes)? != 0 {
        let matches = !deleted
            && serde_json::from_slice::<ReportEntry>(&bytes).is_ok_and(|e| {
                e.reported_at == target.reported_at
                    && e.matches_key(&target.video_path, target.cue_index, &target.target_word)
            });
        if matches {
            deleted = true;
        } else {
            replacement.write_all(&bytes)?;
        }
        bytes.clear();
    }
    if deleted {
        replacement.as_file().sync_all()?;
        replacement.persist(path)?;
    }
    Ok(deleted)
}

/// Appends a report entry unless an entry matching the same source identity & target is already saved.
/// Returns `Ok(true)` when newly appended, or `Ok(false)` when deduplicated.
pub fn append_report(path: &Path, entry: &ReportEntry) -> Result<bool> {
    let _lock = lock_reports(path)?;
    if let Ok(existing) = read_reports(path) {
        if existing.iter().any(|e| e.matches_entry(entry)) {
            return Ok(false);
        }
    }
    let mut line = serde_json::to_string(entry)?;
    line.push('\n');
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    if file.metadata()?.len() > 0 {
        use std::io::{Read, Seek, SeekFrom};
        let mut source = File::open(path)?;
        source.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        source.read_exact(&mut last)?;
        if last[0] != b'\n' {
            file.write_all(b"\n")?;
        }
    }
    file.write_all(line.as_bytes())?;
    file.sync_all()?;
    Ok(true)
}

pub fn clear_reports(path: &Path) -> Result<usize> {
    let _lock = lock_reports(path)?;
    let count = read_reports(path)?.len();
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(count)
}
