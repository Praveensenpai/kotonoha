use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::dict::LookupResult;
use crate::miner::CandidateSentence;
use crate::preparation::Decision;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportEntry {
    pub reported_at: String,
    pub series_title: Option<String>,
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
    pub fn from_card(
        cand: &CandidateSentence,
        dict_info: &LookupResult,
        meta: ReportAiMeta<'_>,
    ) -> Self {
        Self {
            reported_at: Utc::now().to_rfc3339(),
            series_title: cand.series_title.clone(),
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

    fn matches_key(&self, video_path: &Path, cue_index: usize, target_word: &str) -> bool {
        self.video_path == video_path
            && self.cue_index == cue_index
            && self.target_word == target_word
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
    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<ReportEntry>(trimmed) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

pub fn is_reported(path: &Path, video_path: &Path, cue_index: usize, target_word: &str) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let reader = BufReader::new(file);
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<ReportEntry>(trimmed) {
            if entry.matches_key(video_path, cue_index, target_word) {
                return true;
            }
        }
    }
    false
}

/// Appends a report entry unless the same `(video_path, cue_index, target_word)` is already saved.
/// Returns `Ok(true)` when newly appended, or `Ok(false)` when deduplicated.
pub fn append_report(path: &Path, entry: &ReportEntry) -> Result<bool> {
    if is_reported(path, &entry.video_path, entry.cue_index, &entry.target_word) {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut line = serde_json::to_string(entry)?;
    line.push('\n');
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())?;
    file.sync_all()?;
    Ok(true)
}

pub fn clear_reports(path: &Path) -> Result<usize> {
    let count = read_reports(path)?.len();
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(count)
}
