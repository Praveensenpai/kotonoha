pub mod ai_batch;
pub mod media_preload;
pub mod mining;
pub mod overlays;
pub mod review;
pub mod undo;

pub use review::collect_review_known_candidates;

use anyhow::Result;
use console::style;
use std::collections::{HashMap, HashSet};

use crate::config::AppConfig;
use crate::db::Database;
use crate::miner::MiningEngine;
use crate::nlp::JapaneseTokenizer;
use crate::srt::SubtitleSentence;
use crate::ui::{SessionMode, TerminalUi};

pub struct ComprehensionStats {
    pub total_lines: usize,
    pub known_lines: usize,
    pub i1_lines: usize,
    pub i2_plus_lines: usize,
    pub comp_ratio: f64,
    pub already_known_count: usize,
    pub mined_count: usize,
    pub unknown_count: usize,
}

fn collect_unknown_word_counts(
    tokenized: &[Vec<crate::nlp::TokenInfo>],
    known_words: &HashSet<String>,
    ignored_words: &HashSet<String>,
) -> HashMap<String, (usize, String, bool)> {
    let mut word_counts: HashMap<String, (usize, String, bool)> = HashMap::new();
    for tokens in tokenized {
        for t in tokens {
            let track = t.is_content_word
                && !known_words.contains(&t.dictionary_form)
                && !ignored_words.contains(&t.dictionary_form);
            if !track {
                continue;
            }
            let entry = word_counts.entry(t.dictionary_form.clone()).or_insert((
                0,
                t.reading.clone(),
                t.is_proper_noun,
            ));
            entry.0 += 1;
            entry.2 |= t.is_proper_noun;
        }
    }
    word_counts
}

pub async fn bootstrap_vocabulary(
    tokenized: &[Vec<crate::nlp::TokenInfo>],
    db: &mut Database,
    known_words: &HashSet<String>,
    ignored_words: &HashSet<String>,
) -> Result<()> {
    let word_counts = collect_unknown_word_counts(tokenized, known_words, ignored_words);
    let mut top_vocab: Vec<(String, usize, String, bool)> = word_counts
        .into_iter()
        .map(|(word, (count, reading, is_pn))| (word, count, reading, is_pn))
        .filter(|(_, count, _, _)| *count >= 2)
        .collect();
    top_vocab.sort_by_key(|b| std::cmp::Reverse(b.1));

    let general_candidates: Vec<(String, usize, String)> = top_vocab
        .iter()
        .filter(|(_, _, _, is_pn)| !*is_pn)
        .map(|(w, c, r, _)| (w.clone(), *c, r.clone()))
        .take(100)
        .collect();
    let name_candidates: Vec<(String, usize, String)> = top_vocab
        .iter()
        .filter(|(_, _, _, is_pn)| *is_pn)
        .map(|(w, c, r, _)| (w.clone(), *c, r.clone()))
        .take(50)
        .collect();

    apply_bootstrap_selections(db, &name_candidates, &general_candidates).await
}

async fn apply_bootstrap_selections(
    db: &mut Database,
    name_candidates: &[(String, usize, String)],
    general_candidates: &[(String, usize, String)],
) -> Result<()> {
    if !name_candidates.is_empty() {
        let newly_ignored = TerminalUi::bootstrap_ignored_names(name_candidates)?;
        if !newly_ignored.is_empty() {
            let _ = db.add_ignored_words(&newly_ignored).await;
            println!(
                " Marked {} character names/proper nouns as ignored!",
                newly_ignored.len()
            );
        }
    }
    if !general_candidates.is_empty() {
        let newly_known = TerminalUi::bootstrap_known_words(general_candidates)?;
        if !newly_known.is_empty() {
            let count = db.add_known_words(&newly_known).await?;
            println!(" ✔ Marked {} words as known!", count);
        }
    }
    Ok(())
}

struct StatsAccum<'a> {
    already_known_set: &'a HashSet<String>,
    mined_set: &'a HashSet<String>,
    ignored_words: &'a HashSet<String>,
    file_already_known: HashSet<String>,
    file_mined: HashSet<String>,
    file_unknown: HashSet<String>,
}

fn count_line_unknowns(tokens: &[crate::nlp::TokenInfo], acc: &mut StatsAccum<'_>) -> usize {
    let mut line_unknown_words = 0usize;
    for t in crate::miner::content_lemmas(tokens, acc.ignored_words) {
        if acc.already_known_set.contains(&t.dictionary_form) {
            acc.file_already_known.insert(t.dictionary_form.clone());
        } else if acc.mined_set.contains(&t.dictionary_form) {
            acc.file_mined.insert(t.dictionary_form.clone());
        } else {
            acc.file_unknown.insert(t.dictionary_form.clone());
            line_unknown_words += 1;
        }
    }
    line_unknown_words
}

pub async fn calculate_comprehension_stats(
    tokenized: &[Vec<crate::nlp::TokenInfo>],
    db: &Database,
    ignored_words: &HashSet<String>,
) -> Result<ComprehensionStats> {
    let already_known_set = db.get_known_words_by_source("known").await?;
    let mined_set = db.get_known_words_by_source("mined").await?;
    let mut acc = StatsAccum {
        already_known_set: &already_known_set,
        mined_set: &mined_set,
        ignored_words,
        file_already_known: HashSet::new(),
        file_mined: HashSet::new(),
        file_unknown: HashSet::new(),
    };

    let (mut known_lines, mut i1_lines, mut i2_plus_lines) = (0usize, 0usize, 0usize);
    for tokens in tokenized {
        let unknowns = count_line_unknowns(tokens, &mut acc);
        match unknowns {
            0 => known_lines += 1,
            1 => i1_lines += 1,
            _ => i2_plus_lines += 1,
        }
    }

    let total_lines = tokenized.len();
    let comp_ratio = if total_lines > 0 {
        (known_lines as f64 / total_lines as f64) * 100.0
    } else {
        0.0
    };
    Ok(ComprehensionStats {
        total_lines,
        known_lines,
        i1_lines,
        i2_plus_lines,
        comp_ratio,
        already_known_count: acc.file_already_known.len(),
        mined_count: acc.file_mined.len(),
        unknown_count: acc.file_unknown.len(),
    })
}

async fn flush_pending_normalizations(db: &Database, tokenizer: &JapaneseTokenizer) {
    let pending = tokenizer.drain_pending_normalizations();
    if !pending.is_empty() {
        let _ = db
            .save_normalized_lines_batch(crate::nlp::normalizer::NORMALIZER_VERSION, &pending)
            .await;
    }
}

fn print_comprehension_stats(stats: &ComprehensionStats, i1_count: usize, single_count: usize) {
    println!(
        " 📊 Subtitle Line Comprehension Stats:\n   • Lines Known: {} / {} ({} comprehension ratio)\n   • i+1 Candidate Lines: {}\n   • Single-Word Unknowns: {}\n   • Hard Lines (2+ Unknowns): {}\n   • Vocab Stats: {} | {} | {}\n",
        style(stats.known_lines).green().bold(),
        style(stats.total_lines).cyan().bold(),
        style(format!("{:.1}%", stats.comp_ratio)).yellow().bold(),
        style(format!("{} i+1 lines ({i1_count} eligible candidates)", stats.i1_lines)).green().bold(),
        style(format!("{single_count} words")).cyan().bold(),
        style(format!("{} hard lines", stats.i2_plus_lines)).red().bold(),
        style(format!("{} Known Words", stats.already_known_count)).blue().bold(),
        style(format!("{} Mined Cards", stats.mined_count)).magenta().bold(),
        style(format!("{} Unknown Words", stats.unknown_count)).red().bold(),
    );
}

struct SessionResolveCtx<'a> {
    sentences: &'a [SubtitleSentence],
    tokenizer: &'a JapaneseTokenizer,
    known_words: &'a HashSet<String>,
    ignored_words: &'a HashSet<String>,
    cfg: &'a AppConfig,
    db: &'a Database,
    http_client: &'a reqwest::Client,
}

async fn resolve_session_groups(
    mode: SessionMode,
    groups: (
        Vec<crate::domain::CandidateGroup>,
        Vec<crate::domain::CandidateGroup>,
    ),
    ctx: SessionResolveCtx<'_>,
) -> Result<Vec<crate::domain::CandidateGroup>> {
    match mode {
        SessionMode::Exit => Ok(Vec::new()),
        SessionMode::MineI1Candidates => Ok(groups.0),
        SessionMode::SingleWordUnknowns => Ok(groups.1),
        SessionMode::ReviewKnownLines => Ok(collect_review_known_candidates(
            ctx.sentences,
            ctx.tokenizer,
            ctx.known_words,
            ctx.ignored_words,
        )
        .into_iter()
        .map(crate::domain::CandidateGroup::from_single)
        .collect()),
        SessionMode::Explore => {
            let mut known_set = ctx.known_words.clone();
            let mut ignored_set = ctx.ignored_words.clone();
            let video_path = ctx.sentences.iter().find_map(|s| s.video_path.as_deref());
            let selected = TerminalUi::run_explorer(crate::ui::explorer::ExplorerParams {
                sentences: ctx.sentences,
                tokenizer: ctx.tokenizer,
                known_words: &mut known_set,
                ignored_words: &mut ignored_set,
                video_path,
                cfg: ctx.cfg,
                db: ctx.db,
                http_client: ctx.http_client,
            })
            .await?;
            Ok(selected
                .into_iter()
                .map(crate::domain::CandidateGroup::from_single)
                .collect())
        }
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
                    " ✔ Loaded cached character dictionary for {}",
                    style(&info.show_title).cyan()
                );
            } else {
                println!(
                    " ✔ Built character dictionary for {} ({} entries)",
                    style(&info.show_title).cyan(),
                    info.entry_count
                );
            }
            Some(info.path)
        }
        Ok(None) => None,
        Err(err) => {
            eprintln!(
                " {} Character dictionary unavailable for {}: {err}",
                style("!").yellow(),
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

pub async fn run_session(
    sentences: Vec<SubtitleSentence>,
    cfg: &AppConfig,
    mut db: Database,
    http_client: reqwest::Client,
) -> Result<()> {
    let user_dict_path = resolve_show_user_dict(&http_client, &sentences).await;
    let tokenizer = prepare_session_tokenizer(&db, &sentences, user_dict_path.as_deref()).await?;
    let tokenized: Vec<Vec<crate::nlp::TokenInfo>> = sentences
        .iter()
        .map(|sub| tokenizer.tokenize_cue(sub).unwrap_or_default())
        .collect();
    flush_pending_normalizations(&db, &tokenizer).await;
    let (known, ignored) = (db.get_known_words().await?, db.get_ignored_words().await?);
    bootstrap_vocabulary(&tokenized, &mut db, &known, &ignored).await?;
    let (known_words, ignored_words) = (db.get_known_words().await?, db.get_ignored_words().await?);
    let stats = calculate_comprehension_stats(&tokenized, &db, &ignored_words).await?;
    let groups = MiningEngine::find_candidate_groups_from_tokens(
        &sentences,
        &tokenized,
        &known_words,
        &ignored_words,
        cfg.mining.effective_max_alternatives(),
    );
    print_comprehension_stats(&stats, groups.0.len(), groups.1.len());
    let mode = TerminalUi::select_session_mode(groups.0.len(), groups.1.len(), stats.known_lines)?;
    if matches!(mode, SessionMode::Exit) {
        println!(" Exiting kotonoha.");
        return db.close().await;
    }
    let ctx = SessionResolveCtx {
        sentences: &sentences,
        tokenizer: &tokenizer,
        known_words: &known_words,
        ignored_words: &ignored_words,
        cfg,
        db: &db,
        http_client: &http_client,
    };
    let all_groups = resolve_session_groups(mode, groups, ctx).await?;
    if all_groups.is_empty() {
        println!(" i No candidate sentences available for this mode.");
        return db.close().await;
    }
    let _ = mining::run_mining_groups_loop(all_groups, cfg, &mut db, http_client).await?;
    db.close().await
}

#[test]
fn repeated_inflections_count_as_one_unknown() {
    let known = HashSet::from(["今日".to_owned()]);
    let ignored = HashSet::new();
    let mut stats = StatsAccum {
        already_known_set: &known,
        mined_set: &ignored,
        ignored_words: &ignored,
        file_already_known: HashSet::new(),
        file_mined: HashSet::new(),
        file_unknown: HashSet::new(),
    };
    let tokenizer = JapaneseTokenizer::new_without_normalizer().unwrap();
    let tokens = tokenizer.tokenize("今日は走って、走った。").unwrap();
    assert_eq!(count_line_unknowns(&tokens, &mut stats), 1);
    assert_eq!(stats.file_unknown, HashSet::from(["走る".to_owned()]));
}
