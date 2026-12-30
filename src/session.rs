pub mod ai_batch;
pub mod controller;
pub mod controller_media;
pub mod dict_resolve;
pub mod undo;

use anyhow::Result;
use console::style;

use crate::db::Database;
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;

async fn flush_pending_normalizations(db: &Database, tokenizer: &JapaneseTokenizer) {
    let pending = tokenizer.drain_pending_normalizations();
    if !pending.is_empty() {
        let _ = db
            .save_normalized_lines_batch(crate::nlp::normalizer::NORMALIZER_VERSION, &pending)
            .await;
    }
}

pub async fn resolve_show_user_dict(
    http_client: &reqwest::Client,
    sentences: &[SubtitleSentence],
) -> Option<std::path::PathBuf> {
    let video_path = sentences.iter().find_map(|s| s.video_path.as_deref())?;
    let show_query = crate::nlp::user_dict::extract_show_query(video_path)?;
    match crate::nlp::user_dict::ensure_show_user_dict(http_client, &show_query).await {
        Ok(Some(info)) => {
            if info.from_cache {
                println!(
                    " Loaded cached character dictionary for {}",
                    style(&info.show_title).cyan()
                );
            } else {
                println!(
                    " Built character dictionary for {} ({} entries)",
                    style(&info.show_title).cyan(),
                    info.entry_count
                );
            }
            Some(info.path)
        }
        Ok(None) => None,
        Err(err) => {
            eprintln!(
                " ! Character dictionary unavailable for {}: {err}",
                show_query
            );
            None
        }
    }
}

pub async fn prepare_session_tokenizer(
    db: &Database,
    sentences: &[SubtitleSentence],
    user_dict_path: Option<&std::path::Path>,
) -> Result<JapaneseTokenizer> {
    let tokenizer = JapaneseTokenizer::for_cues(sentences, user_dict_path)?;
    if sentences.iter().all(|cue| cue.review.is_some()) {
        return Ok(tokenizer);
    }
    if let Ok(cached) = db
        .get_all_normalized_lines(crate::nlp::normalizer::NORMALIZER_VERSION)
        .await
    {
        tokenizer.preload_normalizer_cache(cached);
    }
    let raw_lines: Vec<&str> = sentences
        .iter()
        .filter(|s| s.review.is_none())
        .map(|s| s.text.as_str())
        .collect();
    tokenizer.pre_normalize_lines(&raw_lines);
    flush_pending_normalizations(db, &tokenizer).await;
    Ok(tokenizer)
}
