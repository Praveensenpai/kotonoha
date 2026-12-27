use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::config::AppConfig;
use crate::db::{CardSourceMeta, Database, SaveMinedCardParams, WordSnapshot};
use crate::dict;
use crate::domain::{CardDraft, SentenceExample};
use crate::media::{extract_audio_exact, inspect_media_duration_ms, MediaExtractor};
use crate::providers::nadeshiko::media::{fetch_and_normalize_audio, fetch_and_normalize_image};
use crate::ui::TerminalUi;

pub(super) struct PreparedMedia {
    pub(super) audio_path: Option<PathBuf>,
    pub(super) image_path: Option<PathBuf>,
    pub(super) newly_created: Vec<PathBuf>,
}

async fn run_audio_extract(src: &Path, dst: &Path, start_ms: u64, end_ms: u64) -> bool {
    let (src, dst) = (src.to_path_buf(), dst.to_path_buf());
    tokio::task::spawn_blocking(move || extract_audio_exact(&src, start_ms, end_ms, &dst))
        .await
        .is_ok_and(|r| r.is_ok())
}

async fn ensure_online_preview_audio(
    example: &SentenceExample,
    draft: &mut CardDraft,
    cfg: &AppConfig,
    http_client: &Arc<reqwest::Client>,
    base_stem: &str,
    audio_path: PathBuf,
) -> Option<PathBuf> {
    let base_clip = cfg.media_dir.join(format!("{base_stem}.opus"));
    if !base_clip.exists() {
        let url = example.audio_url.as_deref()?;
        let timeout = std::time::Duration::from_secs(cfg.nadeshiko.effective_timeout_secs());
        fetch_and_normalize_audio(http_client, url, &base_clip, timeout)
            .await
            .ok()?;
    }
    if draft.audio_bounds.media_duration_ms.is_none() {
        if let Some(dur) = inspect_media_duration_ms(&base_clip) {
            draft.audio_bounds.set_media_duration(dur);
        }
    }
    if draft.audio_bounds.is_custom() && !audio_path.exists() {
        let ok = run_audio_extract(
            &base_clip,
            &audio_path,
            draft.audio_bounds.start_ms,
            draft.audio_bounds.end_ms,
        )
        .await;
        if !ok {
            return None;
        }
        draft.resolved_audio_path = Some(audio_path.clone());
        return Some(audio_path);
    }
    let chosen = if draft.audio_bounds.is_custom() && audio_path.exists() {
        audio_path
    } else {
        base_clip
    };
    draft.resolved_audio_path = Some(chosen.clone());
    Some(chosen)
}

pub(super) async fn ensure_example_preview_audio(
    example: &SentenceExample,
    draft: &mut CardDraft,
    cfg: &AppConfig,
    http_client: &Arc<reqwest::Client>,
) -> Option<PathBuf> {
    let base_stem = example.identity.media_stem();
    let effective_stem = draft.audio_bounds.media_stem(&base_stem);
    let audio_path = cfg.media_dir.join(format!("{effective_stem}.opus"));
    if example.is_online() {
        return ensure_online_preview_audio(
            example,
            draft,
            cfg,
            http_client,
            &base_stem,
            audio_path,
        )
        .await;
    }
    let video_path = example.local_video_path.as_ref()?;
    if !audio_path.exists()
        && !run_audio_extract(
            video_path,
            &audio_path,
            draft.audio_bounds.start_ms,
            draft.audio_bounds.end_ms,
        )
        .await
    {
        return None;
    }
    draft.resolved_audio_path = Some(audio_path.clone());
    Some(audio_path)
}

async fn resolve_mine_image(
    example: &SentenceExample,
    cfg: &AppConfig,
    http_client: &Arc<reqwest::Client>,
    expected_image: &Path,
) -> Option<PathBuf> {
    if example.is_online() {
        if expected_image.exists() {
            return Some(expected_image.to_path_buf());
        }
        let url = example.image_url.as_deref()?;
        let timeout = std::time::Duration::from_secs(cfg.nadeshiko.effective_timeout_secs());
        return fetch_and_normalize_image(http_client, url, expected_image, timeout)
            .await
            .ok();
    }
    let video_path = example.local_video_path.as_ref()?.clone();
    let mid_ms = example.start_ms + example.end_ms.saturating_sub(example.start_ms) / 2;
    let shot_dst = expected_image.to_path_buf();
    let cue_index = example.cue_index;
    let ok = tokio::task::spawn_blocking(move || {
        MediaExtractor::extract_screenshot_with_index(
            &video_path,
            mid_ms,
            Some(cue_index),
            &shot_dst,
        )
    })
    .await
    .is_ok_and(|r| r.is_ok());
    ok.then(|| expected_image.to_path_buf())
}

pub(super) async fn prepare_media_for_mine(
    example: &SentenceExample,
    draft: &mut CardDraft,
    cfg: &AppConfig,
    http_client: &Arc<reqwest::Client>,
) -> Result<Option<PreparedMedia>> {
    let base_stem = example.identity.media_stem();
    let audio_stem = draft.audio_bounds.media_stem(&base_stem);
    let audio_existed = cfg.media_dir.join(format!("{audio_stem}.opus")).exists();
    let expected_image = cfg.media_dir.join(format!("{base_stem}.jpg"));
    let image_existed = expected_image.exists();

    let audio_path = ensure_example_preview_audio(example, draft, cfg, http_client).await;
    let image_path = resolve_mine_image(example, cfg, http_client, &expected_image).await;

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
    if let Some(ref img) = image_path {
        if !image_existed {
            newly_created.push(img.clone());
        }
    }
    draft.resolved_image_path = image_path.clone();
    Ok(Some(PreparedMedia {
        audio_path,
        image_path,
        newly_created,
    }))
}

pub(super) async fn save_draft_card(
    example: &SentenceExample,
    draft: &mut CardDraft,
    media: &PreparedMedia,
    db: &Database,
) -> Result<Option<(i64, Option<WordSnapshot>, bool)>> {
    let mut final_def = draft.effective_definition();
    let mut used_sense_picker = false;
    if !draft.has_manual_definition() {
        let senses = dict::parse_senses(&final_def);
        if senses.len() > 1 {
            used_sense_picker = true;
            if let Some(chosen) = TerminalUi::select_sense(&senses, &example.target_word)? {
                final_def = chosen;
            }
        }
    }

    let eng_nat = draft.effective_eng_natural();
    let eng_lit = draft.effective_eng_literal();
    let kan_nat = draft.effective_kan_natural();
    let kan_lit = draft.effective_kan_literal();
    let notes = example.source_attribution();
    let source_id = example.identity.stable_source_id();
    let audio_str = media.audio_path.as_deref().map(path_str);
    let image_str = media.image_path.as_deref().map(path_str);

    let (card_id, prev_known) = db
        .save_mined_card_with_meta(
            SaveMinedCardParams {
                sentence: &example.sentence,
                target_word: &example.target_word,
                reading: draft.effective_reading(),
                pitch_accent: draft.effective_pitch_accent(),
                definition: &final_def,
                audio_path: audio_str.as_deref(),
                image_path: image_str.as_deref(),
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

    let prev_snap = prev_known.map(|(source, added_at)| WordSnapshot { source, added_at });
    Ok(Some((card_id, prev_snap, used_sense_picker)))
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
