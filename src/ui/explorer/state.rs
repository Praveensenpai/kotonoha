use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::process::Child;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

use crate::dict::{DictionaryService, LookupLimits, LookupResult};

use super::actions;
use super::model::{
    build_explorer_sentences, calculate_stats, filter_sentences, refresh_sentence_unknowns,
    ExplorerSentence, SentenceStats, SortOrder, TierFilter,
};
use super::ExplorerParams;

pub struct ExplorerController<'a> {
    pub p: ExplorerParams<'a>,
    pub sentences: Vec<ExplorerSentence>,
    pub selected: usize,
    pub sort_order: SortOrder,
    pub tier_filter: TierFilter,
    pub search: String,
    pub search_active: bool,
    pub auto_play: bool,
    pub audio_child: Option<Child>,
    pub playing_row: Option<usize>,
    pub loading_until: Option<Instant>,
    pub last_scroll_time: Instant,
    pub pending_audio: bool,
    pub cached_dict: HashMap<String, LookupResult>,
    pub selected_cards: HashSet<(usize, String)>,
    pub status_msg: Option<(String, Instant)>,
    pub visible_cache: Vec<usize>,
    pub stats_cache: SentenceStats,
    pub dirty: bool,
    dict_tx: mpsc::Sender<(String, LookupResult)>,
    dict_rx: mpsc::Receiver<(String, LookupResult)>,
    in_flight_lookups: HashSet<String>,
}

impl Drop for ExplorerController<'_> {
    fn drop(&mut self) {
        kill_and_reap_child(&mut self.audio_child);
    }
}

fn kill_and_reap_child(child: &mut Option<Child>) {
    if let Some(mut proc) = child.take() {
        let _ = proc.kill();
        let _ = proc.wait();
    }
}

impl<'a> ExplorerController<'a> {
    pub fn new(p: ExplorerParams<'a>) -> Self {
        let sentences =
            build_explorer_sentences(p.sentences, p.tokenizer, p.known_words, p.ignored_words);
        let visible_cache: Vec<usize> = (0..sentences.len()).collect();
        let stats_cache = calculate_stats(&sentences);
        let (dict_tx, dict_rx) = mpsc::channel(32);
        Self {
            p,
            sentences,
            selected: 0,
            sort_order: SortOrder::Difficulty,
            tier_filter: TierFilter::All,
            search: String::new(),
            search_active: false,
            auto_play: true,
            audio_child: None,
            playing_row: None,
            loading_until: None,
            last_scroll_time: Instant::now(),
            pending_audio: false,
            cached_dict: HashMap::new(),
            selected_cards: HashSet::new(),
            status_msg: None,
            visible_cache,
            stats_cache,
            dirty: true,
            dict_tx,
            dict_rx,
            in_flight_lookups: HashSet::new(),
        }
    }

    pub fn invalidate_filter(&mut self) {
        self.visible_cache = filter_sentences(&self.sentences, self.tier_filter, &self.search);
        self.selected = self
            .selected
            .min(self.visible_cache.len().saturating_sub(1));
        self.dirty = true;
    }

    pub fn invalidate_stats_and_filter(&mut self) {
        self.stats_cache = calculate_stats(&self.sentences);
        self.invalidate_filter();
    }

    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status_msg = Some((text.into(), Instant::now() + Duration::from_secs(3)));
        self.dirty = true;
    }

    pub fn visible_indices(&self) -> &[usize] {
        &self.visible_cache
    }

    pub fn current_sentence_and_word(&self) -> Option<(&ExplorerSentence, usize, String)> {
        let &s_idx = self.visible_cache.get(self.selected)?;
        let s = &self.sentences[s_idx];
        let word = s.unknowns.get(s.selected_unknown)?.dictionary_form.clone();
        Some((s, s_idx, word))
    }

    pub fn trigger_audio_for_current(&mut self) {
        let Some(&s_idx) = self.visible_cache.get(self.selected) else {
            return;
        };
        let s = &self.sentences[s_idx].sentence;
        let Some(video) = s.video_path.as_deref().or(self.p.video_path) else {
            return;
        };

        kill_and_reap_child(&mut self.audio_child);

        self.audio_child = actions::play_sentence_audio(video, s.start_ms, s.end_ms);
        self.playing_row = self.audio_child.as_ref().map(|_| s_idx);
        self.loading_until = self
            .playing_row
            .map(|_| Instant::now() + Duration::from_millis(250));
        self.pending_audio = false;
        self.dirty = true;
    }

    pub fn poll_dict_results(&mut self) {
        while let Ok((word, res)) = self.dict_rx.try_recv() {
            self.in_flight_lookups.remove(&word);
            self.cached_dict.insert(word, res);
            self.dirty = true;
        }
    }

    pub fn schedule_active_word_lookup(&mut self) {
        let Some((_, _, word)) = self.current_sentence_and_word() else {
            return;
        };
        if self.cached_dict.contains_key(&word) || self.in_flight_lookups.contains(&word) {
            return;
        }
        self.in_flight_lookups.insert(word.clone());
        let client = self.p.http_client.clone();
        let db = self.p.db.clone();
        let limits = LookupLimits {
            max_senses: self.p.cfg.dict.max_definition_senses,
            max_glosses: self.p.cfg.dict.max_glosses_per_sense,
        };
        let tx = self.dict_tx.clone();
        tokio::spawn(async move {
            let dict_res =
                DictionaryService::lookup_all_candidates_cached(&client, Some(&db), &word, limits)
                    .await
                    .ok()
                    .and_then(|cands| cands.into_iter().next())
                    .unwrap_or_else(|| LookupResult {
                        expression: word.clone(),
                        reading: String::new(),
                        definition: "No definition found".to_string(),
                        pitch_accent: String::new(),
                    });
            let _ = tx.send((word, dict_res)).await;
        });
    }

    pub fn toggle_selection(&mut self) {
        let Some((s, _, target_word)) = self.current_sentence_and_word() else {
            return;
        };
        let key = (s.uid, target_word.clone());
        if self.selected_cards.contains(&key) {
            self.selected_cards.remove(&key);
            self.set_status(format!(
                "Deselected '{}' ({} selected)",
                target_word,
                self.selected_cards.len()
            ));
        } else {
            self.selected_cards.insert(key);
            self.set_status(format!(
                "✔ Selected '{}' ({} total)",
                target_word,
                self.selected_cards.len()
            ));
        }
    }

    pub fn toggle_all_in_current_sentence(&mut self) {
        let visible = self.visible_indices();
        let Some(&s_idx) = visible.get(self.selected) else {
            return;
        };
        let s = &self.sentences[s_idx];
        if s.unknowns.is_empty() {
            return;
        }
        let all_selected = s.unknowns.iter().all(|u| {
            self.selected_cards
                .contains(&(s.uid, u.dictionary_form.clone()))
        });
        if all_selected {
            for u in &s.unknowns {
                self.selected_cards
                    .remove(&(s.uid, u.dictionary_form.clone()));
            }
            self.set_status(format!(
                "Deselected all words in line ({} selected)",
                self.selected_cards.len()
            ));
        } else {
            for u in &s.unknowns {
                self.selected_cards
                    .insert((s.uid, u.dictionary_form.clone()));
            }
            self.set_status(format!(
                "✔ Selected all {} words in line ({} total)",
                s.unknowns.len(),
                self.selected_cards.len()
            ));
        }
    }

    pub fn clear_selection(&mut self) {
        let prev = self.selected_cards.len();
        self.selected_cards.clear();
        self.set_status(format!("Cleared {prev} selections"));
    }

    fn build_candidate_for_target(
        &self,
        s: &ExplorerSentence,
        target_word: &str,
        tokens: &[crate::nlp::TokenInfo],
        before_context: Vec<String>,
        after_context: Vec<String>,
        series_title: Option<String>,
    ) -> crate::miner::CandidateSentence {
        crate::miner::MiningEngine::build_candidate(crate::miner::BuildCandidateParams {
            sentence: &s.sentence,
            target_word,
            tokens,
            known_words: self.p.known_words,
            ignored_words: self.p.ignored_words,
            before_context,
            after_context,
            series_title,
        })
    }

    fn sentence_context(&self, s: &ExplorerSentence) -> (Vec<String>, Vec<String>, Option<String>) {
        let (before, after) = crate::miner::context::extract_dialogue_context_for_sentence(
            self.p.sentences,
            &s.sentence,
            crate::miner::context::DEFAULT_MAX_CONTEXT_LINES,
            crate::miner::context::DEFAULT_MAX_CONTEXT_LINES,
            crate::miner::context::DEFAULT_MAX_DIALOGUE_GAP_MS,
        );
        let series_title = s
            .sentence
            .video_path
            .as_deref()
            .map(crate::media::extract_clean_show_context);
        (before, after, series_title)
    }

    pub fn build_selected_candidates(&self) -> Vec<crate::miner::CandidateSentence> {
        if self.selected_cards.is_empty() {
            let Some((s, _, target_word)) = self.current_sentence_and_word() else {
                return Vec::new();
            };
            let tokens = self
                .p
                .tokenizer
                .tokenize_cue(&s.sentence)
                .unwrap_or_default();
            let (before, after, title) = self.sentence_context(s);
            return vec![self.build_candidate_for_target(
                s,
                &target_word,
                &tokens,
                before,
                after,
                title,
            )];
        }
        let mut candidates = Vec::new();
        for s in &self.sentences {
            let has_selected = s.unknowns.iter().any(|u| {
                self.selected_cards
                    .contains(&(s.uid, u.dictionary_form.clone()))
            });
            if !has_selected {
                continue;
            }
            let tokens = self
                .p
                .tokenizer
                .tokenize_cue(&s.sentence)
                .unwrap_or_default();
            let (before, after, title) = self.sentence_context(s);
            for u in s.unknowns.iter().filter(|u| {
                self.selected_cards
                    .contains(&(s.uid, u.dictionary_form.clone()))
            }) {
                candidates.push(self.build_candidate_for_target(
                    s,
                    &u.dictionary_form,
                    &tokens,
                    before.clone(),
                    after.clone(),
                    title.clone(),
                ));
            }
        }
        candidates
    }

    pub async fn handle_mark_known(&mut self) -> Result<()> {
        let Some((_, s_idx, target_word)) = self.current_sentence_and_word() else {
            return Ok(());
        };
        actions::mark_word_known(&target_word, self.p.db).await?;
        self.p.known_words.insert(target_word.clone());
        refresh_sentence_unknowns(
            &mut self.sentences[s_idx],
            self.p.known_words,
            self.p.ignored_words,
        );
        self.invalidate_stats_and_filter();
        self.set_status(format!("Marked '{target_word}' as known."));
        Ok(())
    }

    pub async fn handle_mark_all_known(&mut self) -> Result<()> {
        let Some(&s_idx) = self.visible_cache.get(self.selected) else {
            return Ok(());
        };
        let words: Vec<String> = self.sentences[s_idx]
            .unknowns
            .iter()
            .map(|u| u.dictionary_form.clone())
            .collect();
        if words.is_empty() {
            return Ok(());
        }

        actions::mark_all_known(&words, self.p.db).await?;
        for w in &words {
            self.p.known_words.insert(w.clone());
        }
        refresh_sentence_unknowns(
            &mut self.sentences[s_idx],
            self.p.known_words,
            self.p.ignored_words,
        );
        self.invalidate_stats_and_filter();
        self.set_status(format!("Marked all {} words as known!", words.len()));
        Ok(())
    }

    pub async fn handle_mark_ignored(&mut self) -> Result<()> {
        let Some((_, s_idx, target_word)) = self.current_sentence_and_word() else {
            return Ok(());
        };
        actions::mark_word_ignored(&target_word, self.p.db).await?;
        self.p.ignored_words.insert(target_word.clone());
        refresh_sentence_unknowns(
            &mut self.sentences[s_idx],
            self.p.known_words,
            self.p.ignored_words,
        );
        self.invalidate_stats_and_filter();
        self.set_status(format!("Marked '{target_word}' as ignored."));
        Ok(())
    }
}
