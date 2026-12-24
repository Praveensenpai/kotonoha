use indicatif::{ProgressBar, ProgressStyle};
use std::sync::Arc;

use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::{self, DictionaryService, LookupLimits};
use crate::media::MediaExtractor;
use crate::miner::CandidateSentence;

const RAW_SENSE_LIMIT: usize = 12;
const FFMPEG_CONCURRENCY: usize = 3;

fn bar_style(template: &str) -> ProgressStyle {
    ProgressStyle::default_bar()
        .template(template)
        .unwrap_or_else(|_| ProgressStyle::default_bar())
        .progress_chars("█▓▒░")
}

async fn prefetch_definitions(
    candidates: &[CandidateSentence],
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
) {
    let pb = ProgressBar::new(candidates.len() as u64);
    pb.set_style(bar_style(
        " i [1/4] Definitions & Pitch Accents  [{bar:35.cyan/blue}] {pos}/{len} ({percent}%)",
    ));
    let limits = LookupLimits {
        max_senses: cfg.dict.max_definition_senses.max(RAW_SENSE_LIMIT),
        max_glosses: cfg.dict.max_glosses_per_sense,
    };
    let mut uncached_words = Vec::new();
    for c in candidates {
        let w = &c.target_word;
        if db.get_cached_definition(w).await.unwrap_or(None).is_some() {
            continue;
        }
        if let Ok(offline) = db.query_offline_terms(w, false).await {
            if let Some(first) = offline.first() {
                if !dict::is_placeholder_definition(&first.definition)
                    && first.definition != "No dictionary definition found"
                {
                    let _ = db
                        .cache_definition(w, &first.reading, &first.definition, &first.pitch_accent)
                        .await;
                    let _ = db.cache_candidates(w, &offline).await;
                    continue;
                }
            }
        }
        uncached_words.push(w.clone());
    }
    pb.set_position((candidates.len() - uncached_words.len()) as u64);
    if !uncached_words.is_empty() {
        fetch_and_cache_words(uncached_words, limits, db, http_client, &pb).await;
    }
    pb.finish();
    println!("\n");
}

async fn fetch_and_cache_words(
    words: Vec<String>,
    limits: LookupLimits,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
    pb: &ProgressBar,
) {
    let (tx, mut rx) =
        tokio::sync::mpsc::channel::<(dict::LookupResult, Vec<dict::LookupResult>)>(100);
    let semaphore = Arc::new(tokio::sync::Semaphore::new(5));
    for word in words {
        let sem = Arc::clone(&semaphore);
        let client = Arc::clone(http_client);
        let db_clone = db.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            let _permit = sem.acquire().await;
            let dict_res = DictionaryService::lookup_with_db(&db_clone, &word, limits).await;
            let cands_res = DictionaryService::lookup_all_candidates(
                &client,
                &word,
                limits.max_senses,
                limits.max_glosses,
            )
            .await
            .unwrap_or_default();
            if let Ok(dict_res) = dict_res {
                let _ = tx.send((dict_res, cands_res)).await;
            }
        });
    }
    drop(tx);
    while let Some((dict_res, cands_res)) = rx.recv().await {
        if !dict::is_placeholder_definition(&dict_res.definition)
            && dict_res.definition != "No dictionary definition found"
        {
            let _ = db
                .cache_definition(
                    &dict_res.expression,
                    &dict_res.reading,
                    &dict_res.definition,
                    &dict_res.pitch_accent,
                )
                .await;
        }
        if !cands_res.is_empty() {
            let _ = db.cache_candidates(&dict_res.expression, &cands_res).await;
        }
        pb.inc(1);
    }
}

async fn prefetch_audio_clips(candidates: &[CandidateSentence], cfg: &AppConfig) {
    let pb = ProgressBar::new(candidates.len() as u64);
    pb.set_style(bar_style(
        " i [2/4] Audio Preview Clips (.opus)   [{bar:35.magenta/blue}] {pos}/{len} ({percent}%)",
    ));
    let sem = Arc::new(tokio::sync::Semaphore::new(FFMPEG_CONCURRENCY));
    let mut handles = Vec::with_capacity(candidates.len());
    for cand in candidates {
        let stem = MediaExtractor::card_media_stem(
            &cand.target_word,
            &cand.video_path,
            cand.sentence.start_ms,
            cand.sentence.index,
        );
        let audio_path = cfg.media_dir.join(format!("{stem}.opus"));
        let video_path = cand.video_path.clone();
        let (start_ms, end_ms) = (cand.sentence.start_ms, cand.sentence.end_ms);
        let sem = Arc::clone(&sem);
        let pb = pb.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem.acquire().await else {
                return;
            };
            let _ = tokio::task::spawn_blocking(move || {
                MediaExtractor::ensure_preview_audio(&video_path, start_ms, end_ms, &audio_path)
            })
            .await;
            pb.inc(1);
        }));
    }
    for handle in handles {
        let _ = handle.await;
    }
    pb.finish();
    println!("\n");
}

async fn prefetch_screenshots(candidates: &[CandidateSentence], cfg: &AppConfig) {
    let pb = ProgressBar::new(candidates.len() as u64);
    pb.set_style(bar_style(
        " i [3/4] Screenshots 360p (.jpg)       [{bar:35.yellow/blue}] {pos}/{len} ({percent}%)",
    ));
    let sem = Arc::new(tokio::sync::Semaphore::new(FFMPEG_CONCURRENCY));
    let mut handles = Vec::with_capacity(candidates.len());
    for cand in candidates {
        let stem = MediaExtractor::card_media_stem(
            &cand.target_word,
            &cand.video_path,
            cand.sentence.start_ms,
            cand.sentence.index,
        );
        let image_path = cfg.media_dir.join(format!("{stem}.jpg"));
        if image_path.exists() || cand.video_path.as_os_str().is_empty() {
            pb.inc(1);
            continue;
        }
        let video_path = cand.video_path.clone();
        let mid_ms = cand.sentence.start_ms
            + (cand.sentence.end_ms.saturating_sub(cand.sentence.start_ms)) / 2;
        let cue_index = cand.sentence.index;
        let sem = Arc::clone(&sem);
        let pb = pb.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem.acquire().await else {
                return;
            };
            let _ = tokio::task::spawn_blocking(move || {
                MediaExtractor::extract_screenshot_with_index(
                    &video_path,
                    mid_ms,
                    Some(cue_index),
                    &image_path,
                )
            })
            .await;
            pb.inc(1);
        }));
    }
    for handle in handles {
        let _ = handle.await;
    }
    pb.finish();
    println!("\n");
}

pub async fn preload_batch_media(
    candidates_to_process: &[CandidateSentence],
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
) {
    prefetch_definitions(candidates_to_process, cfg, db, http_client).await;
    prefetch_audio_clips(candidates_to_process, cfg).await;
    prefetch_screenshots(candidates_to_process, cfg).await;
}
