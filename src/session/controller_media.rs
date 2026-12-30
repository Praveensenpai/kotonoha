use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::config::AppConfig;
use crate::db::{CardSourceMeta, Database, SaveMinedCardParams, WordSnapshot};
use crate::domain::{CardDraft, SentenceExample};
use crate::media::{extract_audio_exact, inspect_media_duration_ms, MediaExtractor};
use crate::providers::nadeshiko::media::{fetch_and_normalize_audio, fetch_and_normalize_image};

pub struct PreparedCardMedia {
    pub audio_path: Option<PathBuf>,
    pub image_path: Option<PathBuf>,
    pub newly_created: Vec<PathBuf>,
}

async fn run_extract_blocking(src: PathBuf, dst: PathBuf, start_ms: u64, end_ms: u64) -> bool {
    tokio::task::spawn_blocking(move || extract_audio_exact(&src, start_ms, end_ms, &dst))
        .await
        .is_ok_and(|r| r.is_ok())
}

async fn ensure_online_audio(
    example: &SentenceExample,
    draft: &mut CardDraft,
    cfg: &AppConfig,
    client: &Arc<reqwest::Client>,
    dst: &Path,
) -> Option<PathBuf> {
    let base_clip = cfg
        .media_dir
        .join(format!("{}.opus", example.identity.media_stem()));
    if !base_clip.exists() {
        let url = example.audio_url.as_deref()?;
        let timeout = std::time::Duration::from_secs(cfg.nadeshiko.effective_timeout_secs());
        fetch_and_normalize_audio(client, url, &base_clip, timeout)
            .await
            .ok()?;
    }
    if draft.audio_bounds.media_duration_ms.is_none() {
        if let Some(dur) = inspect_media_duration_ms(&base_clip) {
            draft.audio_bounds.set_media_duration(dur);
        }
    }
    if draft.audio_bounds.is_custom() && !dst.exists() {
        let ok = run_extract_blocking(
            base_clip.clone(),
            dst.to_path_buf(),
            draft.audio_bounds.start_ms,
            draft.audio_bounds.end_ms,
        )
        .await;
        return ok.then(|| dst.to_path_buf()).or(Some(base_clip));
    }
    Some(if dst.exists() {
        dst.to_path_buf()
    } else {
        base_clip
    })
}

pub async fn ensure_preview_media(
    example: &SentenceExample,
    draft: &mut CardDraft,
    cfg: &AppConfig,
    client: &Arc<reqwest::Client>,
) -> (Option<PathBuf>, Option<PathBuf>) {
    let base_stem = example.identity.media_stem();
    let audio_stem = draft.audio_bounds.media_stem(&base_stem);
    let audio_dst = cfg.media_dir.join(format!("{audio_stem}.opus"));
    let image_dst = cfg.media_dir.join(format!("{base_stem}.jpg"));

    let audio = if example.is_online() {
        ensure_online_audio(example, draft, cfg, client, &audio_dst).await
    } else if let Some(video) = example.local_video_path.clone() {
        if audio_dst.exists()
            || run_extract_blocking(
                video,
                audio_dst.clone(),
                draft.audio_bounds.start_ms,
                draft.audio_bounds.end_ms,
            )
            .await
        {
            Some(audio_dst)
        } else {
            None
        }
    } else {
        None
    };

    let image = ensure_image_file(example, cfg, client, &image_dst).await;
    draft.resolved_audio_path = audio.clone();
    draft.resolved_image_path = image.clone();
    (audio, image)
}

async fn ensure_image_file(
    example: &SentenceExample,
    cfg: &AppConfig,
    client: &Arc<reqwest::Client>,
    dst: &Path,
) -> Option<PathBuf> {
    if dst.exists() {
        return Some(dst.to_path_buf());
    }
    if example.is_online() {
        let url = example.image_url.as_deref()?;
        let timeout = std::time::Duration::from_secs(cfg.nadeshiko.effective_timeout_secs());
        return fetch_and_normalize_image(client, url, dst, timeout)
            .await
            .ok();
    }
    let video = example.local_video_path.clone()?;
    let mid_ms = example.start_ms + example.end_ms.saturating_sub(example.start_ms) / 2;
    let out = dst.to_path_buf();
    let idx = example.cue_index;
    let ok = tokio::task::spawn_blocking(move || {
        MediaExtractor::extract_screenshot_with_index(&video, mid_ms, Some(idx), &out)
    })
    .await
    .is_ok_and(|r| r.is_ok());
    ok.then(|| dst.to_path_buf())
}

pub async fn prepare_media_for_commit(
    example: &SentenceExample,
    draft: &mut CardDraft,
    cfg: &AppConfig,
    client: &Arc<reqwest::Client>,
) -> Result<Option<PreparedCardMedia>> {
    let base_stem = example.identity.media_stem();
    let audio_stem = draft.audio_bounds.media_stem(&base_stem);
    let audio_existed = cfg.media_dir.join(format!("{audio_stem}.opus")).exists();
    let image_existed = cfg.media_dir.join(format!("{base_stem}.jpg")).exists();
    let (audio_path, image_path) = ensure_preview_media(example, draft, cfg, client).await;
    let missing_online_audio = example.audio_url.is_some() && audio_path.is_none();
    let missing_online_image = example.image_url.is_some() && image_path.is_none();
    if example.is_online() && (missing_online_audio || missing_online_image) {
        return Ok(None);
    }
    let mut newly_created = Vec::new();
    if let Some(ref a) = audio_path {
        if !audio_existed {
            newly_created.push(a.clone());
        }
    }
    if let Some(ref i) = image_path {
        if !image_existed {
            newly_created.push(i.clone());
        }
    }
    Ok(Some(PreparedCardMedia {
        audio_path,
        image_path,
        newly_created,
    }))
}

pub async fn save_mined_card(
    example: &SentenceExample,
    draft: &CardDraft,
    final_def: &str,
    media: (Option<&Path>, Option<&Path>),
    db: &Database,
) -> Result<(i64, Option<WordSnapshot>)> {
    let eng_nat = draft.effective_eng_natural();
    let eng_lit = draft.effective_eng_literal();
    let kan_nat = draft.effective_kan_natural();
    let kan_lit = draft.effective_kan_literal();
    let notes = example.source_attribution();
    let source_id = example.identity.stable_source_id();
    let (card_id, prev_known) = db
        .save_mined_card_with_meta(
            SaveMinedCardParams {
                sentence: &example.sentence,
                target_word: &example.target_word,
                reading: draft.effective_reading(),
                pitch_accent: draft.effective_pitch_accent(),
                definition: final_def,
                audio_path: media.0.and_then(Path::to_str),
                image_path: media.1.and_then(Path::to_str),
                english_natural: eng_nat.as_deref(),
                english_literal: eng_lit.as_deref(),
                kannada_natural: kan_nat.as_deref(),
                kannada_literal: kan_lit.as_deref(),
            },
            CardSourceMeta {
                source_provider: Some(example.identity.source().as_str()),
                source_id: Some(&source_id),
                source_title: example.source_title.as_deref(),
                episode_label: example.episode_label.as_deref(),
                cue_start_ms: Some(example.start_ms as i64),
                cue_end_ms: Some(example.end_ms as i64),
                audio_start_ms: Some(draft.audio_bounds.start_ms as i64),
                audio_end_ms: Some(draft.audio_bounds.end_ms as i64),
                notes: notes.as_deref(),
            },
        )
        .await?;
    let snap = prev_known.map(|(source, added_at)| WordSnapshot { source, added_at });
    Ok((card_id, snap))
}
