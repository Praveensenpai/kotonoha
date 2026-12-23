use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use std::sync::Arc;

use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::{self, DictionaryService};
use crate::media::MediaExtractor;
use crate::miner::CandidateSentence;

const RAW_SENSE_LIMIT: usize = 12;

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
        " ℹ [1/4] Definitions & Pitch Accents  [{bar:35.cyan/blue}] {pos}/{len} ({percent}%)",
    ));
    let mut uncached_words = Vec::new();
    for c in candidates {
        let w = &c.target_word;
        if db.get_cached_definition(w).await.unwrap_or(None).is_none()
            || db.get_cached_candidates(w).await.unwrap_or(None).is_none()
        {
            uncached_words.push(w.clone());
        }
    }
    pb.set_position((candidates.len() - uncached_words.len()) as u64);
    if !uncached_words.is_empty() {
        fetch_and_cache_words(uncached_words, cfg, db, http_client, &pb).await;
    }
    pb.finish();
    println!("\n");
}

async fn fetch_and_cache_words(
    words: Vec<String>,
    cfg: &AppConfig,
    db: &mut Database,
    http_client: &Arc<reqwest::Client>,
    pb: &ProgressBar,
) {
    let (tx, mut rx) =
        tokio::sync::mpsc::channel::<(dict::LookupResult, Vec<dict::LookupResult>)>(100);
    let semaphore = Arc::new(tokio::sync::Semaphore::new(5));
    let max_senses = cfg.dict.max_definition_senses.max(RAW_SENSE_LIMIT);
    let max_glosses = cfg.dict.max_glosses_per_sense;
    for word in words {
        let sem = Arc::clone(&semaphore);
        let client = Arc::clone(http_client);
        let tx = tx.clone();
        tokio::spawn(async move {
            let _permit = sem.acquire().await;
            let dict_res =
                DictionaryService::lookup_with_limits(&client, &word, max_senses, max_glosses)
                    .await;
            let cands_res =
                DictionaryService::lookup_all_candidates(&client, &word, max_senses, max_glosses)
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

fn prefetch_audio_clips(candidates: &[CandidateSentence], cfg: &AppConfig) {
    let pb = ProgressBar::new(candidates.len() as u64);
    pb.set_style(bar_style(
        " ℹ [2/4] Audio Preview Clips (.opus)   [{bar:35.magenta/blue}] {pos}/{len} ({percent}%)",
    ));
    candidates.par_iter().for_each(|cand| {
        let stem = MediaExtractor::card_media_stem(
            &cand.target_word,
            &cand.video_path,
            cand.sentence.start_ms,
            cand.sentence.index,
        );
        let audio_path = cfg.media_dir.join(format!("{stem}.opus"));
        let _ = MediaExtractor::ensure_preview_audio(
            &cand.video_path,
            cand.sentence.start_ms,
            cand.sentence.end_ms,
            &audio_path,
        );
        pb.inc(1);
    });
    pb.finish();
    println!("\n");
}

fn prefetch_screenshots(candidates: &[CandidateSentence], cfg: &AppConfig) {
    let pb = ProgressBar::new(candidates.len() as u64);
    pb.set_style(bar_style(
        " ℹ [3/4] Screenshots 360p (.jpg)       [{bar:35.yellow/blue}] {pos}/{len} ({percent}%)",
    ));
    candidates.par_iter().for_each(|cand| {
        let stem = MediaExtractor::card_media_stem(
            &cand.target_word,
            &cand.video_path,
            cand.sentence.start_ms,
            cand.sentence.index,
        );
        let image_path = cfg.media_dir.join(format!("{stem}.jpg"));
        if !image_path.exists() && !cand.video_path.as_os_str().is_empty() {
            let mid_ms = cand.sentence.start_ms
                + (cand.sentence.end_ms.saturating_sub(cand.sentence.start_ms)) / 2;
            let _ = MediaExtractor::extract_screenshot_with_index(
                &cand.video_path,
                mid_ms,
                Some(cand.sentence.index),
                &image_path,
            );
        }
        pb.inc(1);
    });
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
    prefetch_audio_clips(candidates_to_process, cfg);
    prefetch_screenshots(candidates_to_process, cfg);
}
