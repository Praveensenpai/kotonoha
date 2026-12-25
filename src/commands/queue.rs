use anyhow::Result;
use console::style;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::commands;
use crate::config::AppConfig;
use crate::db::Database;
use crate::miner::{context, BuildCandidateParams, CandidateSentence, MiningEngine};
use crate::nlp::JapaneseTokenizer;
use crate::queue::{self, QueueEntry};
use crate::srt::{self, SubtitleSentence};
use crate::ui::queue::{
    run_queue_browser, QueueAction, QueueBrowserContext, QueueBrowserState, QueueCursor,
    QueueViewMeta, WordFilterContext,
};

#[cfg(test)]
mod tests;

struct QueueSessionItem {
    entry: QueueEntry,
    cursor: QueueCursor,
    mined_words: HashSet<String>,
}

pub async fn run_queue_command(
    cfg: &AppConfig,
    db: &mut Database,
    http_client: reqwest::Client,
) -> Result<Option<String>> {
    let queue_path = queue::queue_file_path();
    let entries = queue::read_queue(&queue_path)?;
    if entries.is_empty() {
        let hint = if queue::companion_path().is_file() {
            "Queue is empty. Press Shift+Q in mpv to save a moment."
        } else {
            "Queue is empty. Install scripts/kotonoha-queue.lua in your mpv scripts directory."
        };
        println!("{hint}");
        return Ok(Some(hint.into()));
    }
    let _ =
        crate::dict::DictionaryService::ensure_offline_dictionaries_ready(&http_client, db).await;
    let subs_by_video = load_and_review_queued_subs(&entries, cfg, &http_client).await;
    let tokenizer = JapaneseTokenizer::new()?;
    let mut session = QueueSession {
        cfg,
        db,
        http_client,
        tokenizer,
        subs_by_video,
    };
    let items: Vec<QueueSessionItem> = entries
        .into_iter()
        .map(|entry| QueueSessionItem {
            entry,
            cursor: QueueCursor::default(),
            mined_words: HashSet::new(),
        })
        .collect();

    session.browse(items, &queue_path).await
}

impl QueueSession<'_> {
    async fn browse(
        &mut self,
        mut items: Vec<QueueSessionItem>,
        queue_path: &Path,
    ) -> Result<Option<String>> {
        let mut known_words = self.db.get_known_words().await?;
        let mut ignored_words = self.db.get_ignored_words().await?;
        let mut current_idx = 0usize;
        let mut banner: Option<String> = None;

        while !items.is_empty() {
            current_idx = current_idx.min(items.len() - 1);
            let subs_opt = self.subs_by_video.get(&items[current_idx].entry.video_path);
            let action = open_browser_for_item(
                &mut items,
                current_idx,
                subs_opt.map(Vec::as_slice),
                (&self.tokenizer, &known_words, &ignored_words),
                banner.take(),
            )?;

            match action {
                QueueAction::Quit => break,
                QueueAction::NextEntry => current_idx = (current_idx + 1) % items.len(),
                QueueAction::PrevEntry => {
                    current_idx = (current_idx + items.len() - 1) % items.len();
                }
                QueueAction::RemoveCurrent => {
                    let removed = items.remove(current_idx);
                    persist_remaining_queue(queue_path, &items)?;
                    let name = file_name_label(&removed.entry.video_path);
                    banner = Some(format!(
                        "Removed {name} @ {} from queue.",
                        crate::ui::helpers::format_timestamp(removed.entry.timestamp_ms)
                    ));
                }
                QueueAction::Mine { sub_index, word } => {
                    self.mine(
                        &mut items[current_idx],
                        (sub_index, &word),
                        (&known_words, &ignored_words),
                    )
                    .await?;
                    (known_words, ignored_words) = (
                        self.db.get_known_words().await?,
                        self.db.get_ignored_words().await?,
                    );
                    banner = Some(format!(
                        "Done with \"{word}\". Mine more from this timestamp? (Enter mine · n next · d remove)"
                    ));
                }
                QueueAction::PlayAudio { .. } | QueueAction::Continue => {}
            }
        }

        Ok(items.is_empty().then(|| "Queue is now empty.".to_owned()))
    }
}
struct QueueSession<'a> {
    cfg: &'a AppConfig,
    db: &'a mut Database,
    http_client: reqwest::Client,
    tokenizer: JapaneseTokenizer,
    subs_by_video: HashMap<PathBuf, Vec<SubtitleSentence>>,
}
impl QueueSession<'_> {
    async fn mine(
        &mut self,
        item: &mut QueueSessionItem,
        (sub_index, word): (usize, &str),
        (known, ignored): (&HashSet<String>, &HashSet<String>),
    ) -> Result<()> {
        let path = &item.entry.video_path;
        let Some(subs) = self.subs_by_video.get(path) else {
            return Ok(());
        };
        let cand = build_queue_candidate(
            subs,
            sub_index,
            path,
            (word, &self.tokenizer, known, ignored),
        )?;
        let outcome = crate::session::mining::run_mining_groups_loop(
            vec![crate::domain::CandidateGroup::from_single(cand)],
            self.cfg,
            self.db,
            self.http_client.clone(),
        )
        .await?;
        if outcome.mined_words.contains(word) {
            item.mined_words.insert(word.into());
        }
        Ok(())
    }
}

async fn load_and_review_queued_subs(
    entries: &[QueueEntry],
    cfg: &AppConfig,
    http_client: &reqwest::Client,
) -> HashMap<PathBuf, Vec<SubtitleSentence>> {
    let mut seen = HashSet::new();
    let mut loaded: Vec<(PathBuf, Vec<SubtitleSentence>)> = Vec::new();
    for entry in entries {
        if !seen.insert(entry.video_path.clone()) {
            continue;
        }
        let Some(sub_path) = commands::find_paired_subtitle_for_video(&entry.video_path) else {
            continue;
        };
        match srt::parse_subtitle(&sub_path) {
            Ok(subs) if !subs.is_empty() => loaded.push((entry.video_path.clone(), subs)),
            Ok(_) => {}
            Err(err) => eprintln!(
                " {}  Could not parse {}: {err:#}",
                style("⚠").yellow().bold(),
                sub_path.display()
            ),
        }
    }
    if !loaded.is_empty() {
        crate::preparation::open_batch(&mut loaded, http_client, &cfg.preparation).await;
    }
    loaded.into_iter().collect()
}

fn open_browser_for_item(
    items: &mut [QueueSessionItem],
    idx: usize,
    subs_opt: Option<&[SubtitleSentence]>,
    deps: (&JapaneseTokenizer, &HashSet<String>, &HashSet<String>),
    banner: Option<String>,
) -> Result<QueueAction> {
    let (tokenizer, known, ignored) = deps;
    let total = items.len();
    let item = &mut items[idx];
    let has_subtitle = subs_opt.is_some();
    let meta = QueueViewMeta {
        entry_idx: idx,
        total_entries: total,
        title: crate::media::extract_clean_show_context(&item.entry.video_path),
        file_name: file_name_label(&item.entry.video_path),
        timestamp_ms: item.entry.timestamp_ms,
        has_subtitle,
        banner,
    };
    let filters = WordFilterContext {
        known,
        ignored,
        mined: &item.mined_words,
    };
    let subs = subs_opt.unwrap_or(&[]);
    let mut state =
        QueueBrowserState::build_with_cursor(meta, subs, tokenizer, &filters, &item.cursor);
    let ctx = QueueBrowserContext {
        subs,
        tokenizer,
        filters: &filters,
        video_path: has_subtitle.then_some(item.entry.video_path.as_path()),
    };
    let action = run_queue_browser(&mut state, &ctx)?;
    item.cursor = state.to_cursor();
    Ok(action)
}

fn build_queue_candidate(
    all_subs: &[SubtitleSentence],
    sub_index: usize,
    video_path: &Path,
    deps: (&str, &JapaneseTokenizer, &HashSet<String>, &HashSet<String>),
) -> Result<CandidateSentence> {
    let (target_word, tokenizer, known, ignored) = deps;
    let Some(base) = all_subs.get(sub_index) else {
        anyhow::bail!("Selected subtitle line no longer exists.");
    };
    let mut sentence = base.clone();
    sentence.video_path = Some(video_path.to_path_buf());
    let tokens = tokenizer.tokenize_cue(&sentence)?;
    let (before_context, after_context) = context::extract_dialogue_context(
        all_subs,
        sub_index,
        context::DEFAULT_MAX_CONTEXT_LINES,
        context::DEFAULT_MAX_CONTEXT_LINES,
        context::DEFAULT_MAX_DIALOGUE_GAP_MS,
    );
    let series_title = Some(crate::media::extract_clean_show_context(video_path));
    Ok(MiningEngine::build_candidate(BuildCandidateParams {
        sentence: &sentence,
        target_word,
        tokens: &tokens,
        known_words: known,
        ignored_words: ignored,
        before_context,
        after_context,
        series_title,
    }))
}

fn persist_remaining_queue(queue_path: &Path, remaining: &[QueueSessionItem]) -> Result<()> {
    let mut out = String::new();
    for item in remaining {
        out.push_str(&serde_json::to_string(&item.entry)?);
        out.push('\n');
    }
    std::fs::write(queue_path, out)?;
    Ok(())
}

fn file_name_label(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("video")
        .to_string()
}
