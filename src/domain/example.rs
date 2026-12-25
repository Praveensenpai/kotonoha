use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::miner::CandidateSentence;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SentenceSource {
    Local,
    Nadeshiko,
}

impl SentenceSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Nadeshiko => "nadeshiko",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Nadeshiko => "Nadeshiko",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExampleIdentity {
    Local {
        source_media: String,
        episode: Option<String>,
        cue_index: usize,
        start_ms: u64,
        end_ms: u64,
        target_word: String,
    },
    Online {
        provider: SentenceSource,
        segment_id: String,
        target_word: String,
    },
}

impl ExampleIdentity {
    pub fn from_local_candidate(cand: &CandidateSentence) -> Self {
        let source_media = if cand.video_path.as_os_str().is_empty() {
            String::new()
        } else {
            crate::media::MediaExtractor::media_source_stem(&cand.video_path)
        };
        Self::Local {
            source_media,
            episode: cand.series_title.clone(),
            cue_index: cand.sentence.index,
            start_ms: cand.sentence.start_ms,
            end_ms: cand.sentence.end_ms,
            target_word: cand.target_word.clone(),
        }
    }

    pub fn source(&self) -> SentenceSource {
        match self {
            Self::Local { .. } => SentenceSource::Local,
            Self::Online { provider, .. } => *provider,
        }
    }

    #[cfg(test)]
    pub fn target_word(&self) -> &str {
        match self {
            Self::Local { target_word, .. } | Self::Online { target_word, .. } => target_word,
        }
    }

    pub fn stable_source_id(&self) -> String {
        match self {
            Self::Local {
                source_media,
                cue_index,
                start_ms,
                ..
            } => format!("{source_media}:{cue_index}:{start_ms}"),
            Self::Online {
                provider,
                segment_id,
                ..
            } => format!("{}:{segment_id}", provider.as_str()),
        }
    }

    pub fn media_stem(&self) -> String {
        match self {
            Self::Local {
                source_media,
                cue_index,
                start_ms,
                target_word,
                ..
            } => {
                let clean: String = source_media
                    .chars()
                    .map(|c| {
                        if c.is_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let trimmed: String = clean.chars().take(30).collect();
                format!("{target_word}_{trimmed}_{cue_index}_{start_ms}")
            }
            Self::Online {
                provider,
                segment_id,
                target_word,
            } => {
                let digest = md5::compute(format!("{}:{segment_id}", provider.as_str()));
                let short_hash = format!("{digest:x}");
                let prefix: String = short_hash.chars().take(12).collect();
                format!("{target_word}_{}_{prefix}", provider.as_str())
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SentenceExample {
    pub identity: ExampleIdentity,
    pub sentence: String,
    pub target_word: String,
    pub target_surface: String,
    pub target_reading: String,
    pub translation_en: Option<String>,
    pub translation_is_mt: bool,
    pub source_title: Option<String>,
    pub episode_label: Option<String>,
    pub speaker: Option<String>,
    pub cue_index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub before_context: Vec<String>,
    pub after_context: Vec<String>,
    pub local_video_path: Option<PathBuf>,
    pub audio_url: Option<String>,
    pub image_url: Option<String>,
    pub known_words: Vec<String>,
    pub unknown_words: Vec<String>,
    pub ignored_words: Vec<String>,
    pub density_tier: usize,
    pub quality_score: f32,
    pub episode_freq: usize,
    pub from_stale_cache: bool,
}

impl SentenceExample {
    pub fn from_local_candidate(cand: &CandidateSentence) -> Self {
        let identity = ExampleIdentity::from_local_candidate(cand);
        let local_video_path =
            (!cand.video_path.as_os_str().is_empty()).then(|| cand.video_path.clone());
        let mut unknown_words = vec![cand.target_word.clone()];
        unknown_words.extend(cand.unknown_context_words.iter().cloned());
        Self {
            identity,
            sentence: cand.sentence.text.clone(),
            target_word: cand.target_word.clone(),
            target_surface: cand.target_surface.clone(),
            target_reading: cand.target_reading.clone(),
            translation_en: None,
            translation_is_mt: false,
            source_title: cand.series_title.clone(),
            episode_label: None,
            speaker: cand.sentence.actor.clone(),
            cue_index: cand.sentence.index,
            start_ms: cand.sentence.start_ms,
            end_ms: cand.sentence.end_ms,
            before_context: cand.before_context.clone(),
            after_context: cand.after_context.clone(),
            local_video_path,
            audio_url: None,
            image_url: None,
            known_words: cand.known_context_words.clone(),
            unknown_words,
            ignored_words: cand.ignored_context_words.clone(),
            density_tier: cand.density_tier,
            quality_score: cand.quality_score,
            episode_freq: cand.episode_freq,
            from_stale_cache: false,
        }
    }

    pub fn difficulty_label(&self) -> String {
        match self.unknown_words.len() {
            0 => "known".to_string(),
            1 => "i+1".to_string(),
            n => format!("i+{n}"),
        }
    }

    pub fn is_online(&self) -> bool {
        self.identity.source() != SentenceSource::Local
    }

    pub fn source_attribution(&self) -> Option<String> {
        if !self.is_online() {
            return None;
        }
        let mut parts = vec![format!(
            "Source: {}",
            self.identity.source().display_label()
        )];
        if let Some(ref title) = self.source_title {
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
        if let Some(ref ep) = self.episode_label {
            let trimmed = ep.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
        Some(parts.join(" · "))
    }

    pub fn to_candidate_sentence(&self) -> CandidateSentence {
        let other_unknowns: Vec<String> = self
            .unknown_words
            .iter()
            .filter(|w| w.as_str() != self.target_word)
            .cloned()
            .collect();
        CandidateSentence {
            sentence: crate::srt::SubtitleSentence {
                index: self.cue_index,
                start_ms: self.start_ms,
                end_ms: self.end_ms,
                text: self.sentence.clone(),
                actor: self.speaker.clone(),
                video_path: self.local_video_path.clone(),
                review: None,
            },
            target_word: self.target_word.clone(),
            target_surface: self.target_surface.clone(),
            target_reading: self.target_reading.clone(),
            known_context_words: self.known_words.clone(),
            unknown_context_words: other_unknowns,
            ignored_context_words: self.ignored_words.clone(),
            episode_freq: self.episode_freq,
            density_tier: self.density_tier,
            quality_score: self.quality_score,
            video_path: self.local_video_path.clone().unwrap_or_default(),
            before_context: self.before_context.clone(),
            after_context: self.after_context.clone(),
            series_title: self.source_title.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedExample {
    Local(usize),
    Online,
}

#[derive(Debug, Clone)]
pub struct CandidateGroup {
    pub target_word: String,
    pub local_examples: Vec<CandidateSentence>,
    pub online_selection: Option<SentenceExample>,
    pub selected: SelectedExample,
    pub last_local_index: usize,
}

impl CandidateGroup {
    pub fn from_single(cand: CandidateSentence) -> Self {
        Self {
            target_word: cand.target_word.clone(),
            local_examples: vec![cand],
            online_selection: None,
            selected: SelectedExample::Local(0),
            last_local_index: 0,
        }
    }

    pub fn from_local_examples(examples: Vec<CandidateSentence>) -> Option<Self> {
        let target_word = examples.first()?.target_word.clone();
        Some(Self {
            target_word,
            local_examples: examples,
            online_selection: None,
            selected: SelectedExample::Local(0),
            last_local_index: 0,
        })
    }

    pub fn local_count(&self) -> usize {
        self.local_examples.len()
    }

    pub fn active_local_index(&self) -> usize {
        match self.selected {
            SelectedExample::Local(idx) => idx.min(self.local_examples.len().saturating_sub(1)),
            SelectedExample::Online => self
                .last_local_index
                .min(self.local_examples.len().saturating_sub(1)),
        }
    }

    pub fn active_example(&self) -> SentenceExample {
        match self.selected {
            SelectedExample::Online => {
                if let Some(ref online) = self.online_selection {
                    return online.clone();
                }
                SentenceExample::from_local_candidate(&self.local_examples[0])
            }
            SelectedExample::Local(idx) => {
                let safe = idx.min(self.local_examples.len().saturating_sub(1));
                SentenceExample::from_local_candidate(&self.local_examples[safe])
            }
        }
    }

    #[cfg(test)]
    pub fn active_local_candidate(&self) -> Option<&CandidateSentence> {
        match self.selected {
            SelectedExample::Local(idx) => self.local_examples.get(idx),
            SelectedExample::Online => None,
        }
    }

    pub fn primary_candidate(&self) -> &CandidateSentence {
        &self.local_examples[0]
    }

    #[cfg(test)]
    pub fn active_identity(&self) -> ExampleIdentity {
        match self.selected {
            SelectedExample::Online => {
                if let Some(ref online) = self.online_selection {
                    return online.identity.clone();
                }
                ExampleIdentity::from_local_candidate(&self.local_examples[0])
            }
            SelectedExample::Local(idx) => {
                let safe = idx.min(self.local_examples.len().saturating_sub(1));
                ExampleIdentity::from_local_candidate(&self.local_examples[safe])
            }
        }
    }

    pub fn cycle_next(&mut self) -> bool {
        if self.selected == SelectedExample::Online {
            self.selected = SelectedExample::Local(self.last_local_index);
            return true;
        }
        if self.local_examples.len() <= 1 {
            return false;
        }
        let next = (self.active_local_index() + 1) % self.local_examples.len();
        self.selected = SelectedExample::Local(next);
        self.last_local_index = next;
        true
    }

    pub fn cycle_prev(&mut self) -> bool {
        if self.selected == SelectedExample::Online {
            self.selected = SelectedExample::Local(self.last_local_index);
            return true;
        }
        if self.local_examples.len() <= 1 {
            return false;
        }
        let len = self.local_examples.len();
        let prev = (self.active_local_index() + len - 1) % len;
        self.selected = SelectedExample::Local(prev);
        self.last_local_index = prev;
        true
    }

    pub fn select_online(&mut self, example: SentenceExample) {
        if let SelectedExample::Local(idx) = self.selected {
            self.last_local_index = idx;
        }
        self.online_selection = Some(example);
        self.selected = SelectedExample::Online;
    }

    #[cfg(test)]
    pub fn restore_local(&mut self) {
        self.selected = SelectedExample::Local(
            self.last_local_index
                .min(self.local_examples.len().saturating_sub(1)),
        );
    }
}
