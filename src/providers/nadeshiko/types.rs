use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::domain::{ExampleIdentity, SentenceExample, SentenceSource};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoSearchBody<'a> {
    pub query: NadeshikoQuery<'a>,
    pub take: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<&'a str>,
    pub include: [&'static str; 1],
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoQuery<'a> {
    pub search: &'a str,
    pub match_mode: &'static str,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoSearchResponse {
    #[serde(default)]
    pub segments: Vec<NadeshikoSegment>,
    #[serde(default)]
    pub includes: Option<NadeshikoIncludes>,
    pub pagination: NadeshikoPagination,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoContextResponse {
    #[serde(default)]
    pub segments: Vec<NadeshikoSegment>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoIncludes {
    #[serde(default)]
    pub media: HashMap<String, NadeshikoMedia>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoPagination {
    pub has_more: bool,
    #[serde(default)]
    pub estimated_total_hits: Option<u64>,
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoSegment {
    pub public_id: String,
    #[serde(default)]
    pub position: usize,
    #[serde(default)]
    pub start_time_ms: u64,
    #[serde(default)]
    pub end_time_ms: u64,
    #[serde(default)]
    pub episode: u64,
    #[serde(default)]
    pub episode_title: Option<String>,
    #[serde(default)]
    pub media_public_id: String,
    pub text_ja: NadeshikoTextJa,
    #[serde(default)]
    pub text_en: Option<NadeshikoTextEn>,
    #[serde(default)]
    pub urls: Option<NadeshikoUrls>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoTextJa {
    pub content: String,
    #[serde(default)]
    pub highlight: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoTextEn {
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub is_machine_translated: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoUrls {
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub audio_url: Option<String>,
    #[serde(default)]
    pub video_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NadeshikoMedia {
    pub public_id: String,
    #[serde(default)]
    pub name_en: Option<String>,
    #[serde(default)]
    pub name_romaji: Option<String>,
    #[serde(default)]
    pub name_ja: Option<String>,
}

impl NadeshikoMedia {
    pub fn display_title(&self) -> Option<String> {
        self.name_en
            .as_deref()
            .or(self.name_romaji.as_deref())
            .or(self.name_ja.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct NadeshikoErrorBody {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

pub fn normalize_segment(
    seg: &NadeshikoSegment,
    target_word: &str,
    media_map: Option<&HashMap<String, NadeshikoMedia>>,
    from_stale_cache: bool,
) -> Option<SentenceExample> {
    let sentence = seg.text_ja.content.trim();
    if sentence.is_empty() {
        return None;
    }
    let media_title = media_map
        .and_then(|m| m.get(&seg.media_public_id))
        .and_then(NadeshikoMedia::display_title);
    let episode_label = if let Some(ref ep_title) = seg.episode_title {
        let trimmed = ep_title.trim();
        if !trimmed.is_empty() {
            Some(trimmed.to_string())
        } else if seg.episode > 0 {
            Some(format!("Episode {:02}", seg.episode))
        } else {
            None
        }
    } else if seg.episode > 0 {
        Some(format!("Episode {:02}", seg.episode))
    } else {
        None
    };
    let (translation_en, translation_is_mt) = match seg.text_en.as_ref() {
        Some(en) if !en.content.trim().is_empty() => (
            Some(en.content.trim().to_string()),
            en.is_machine_translated,
        ),
        _ => (None, false),
    };
    let (audio_url, image_url) = match seg.urls.as_ref() {
        Some(u) => (
            u.audio_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            u.image_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        ),
        None => (None, None),
    };
    Some(SentenceExample {
        identity: ExampleIdentity::Online {
            provider: SentenceSource::Nadeshiko,
            segment_id: seg.public_id.clone(),
            target_word: target_word.to_string(),
        },
        sentence: sentence.to_string(),
        target_word: target_word.to_string(),
        target_surface: target_word.to_string(),
        target_reading: String::new(),
        translation_en,
        translation_is_mt,
        source_title: media_title,
        episode_label,
        speaker: None,
        cue_index: seg.position,
        start_ms: seg.start_time_ms,
        end_ms: seg.end_time_ms,
        before_context: Vec::new(),
        after_context: Vec::new(),
        local_video_path: None,
        audio_url,
        image_url,
        known_words: Vec::new(),
        unknown_words: vec![target_word.to_string()],
        ignored_words: Vec::new(),
        density_tier: 4,
        quality_score: 0.0,
        episode_freq: 1,
        from_stale_cache,
    })
}
