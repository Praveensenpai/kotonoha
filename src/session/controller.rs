use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::controller_media::{prepare_media_for_commit, save_mined_card};
use crate::ai;
use crate::config::AppConfig;
use crate::db::Database;
use crate::dict::{self, LookupResult};
use crate::domain::{
    CandidateGroup, CardDraft, DraftEditableFields, ExampleIdentity, SelectedExample,
    SentenceExample,
};
use crate::media::clean_abandoned_temp_media;
use crate::reports::{self, ReportAiMeta, ReportEntry};
use crate::session::dict_resolve::resolve_card_dict;
use crate::session::undo::{revert_undo_entry, SessionCounters, UndoEntry, UndoKind, UndoStack};

/// Pure outcome emitted after any mining session mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceState {
    Stay,
    NextCard,
    SessionFinished,
}

/// Snapshot of the currently active card and draft for GUI rendering.
#[derive(Debug, Clone)]
pub struct ActiveCardView {
    pub card_index: usize,
    pub total_cards: usize,
    pub example: SentenceExample,
    pub draft: CardDraft,
    pub local_index: usize,
    pub local_total: usize,
    pub counters: SessionCounters,
    pub undo_len: usize,
    pub is_known: bool,
    pub senses: Vec<String>,
    pub status_notice: Option<String>,
}

/// Headless mining session controller decoupled from any UI toolkit.
pub struct SessionController {
    pub groups: Vec<CandidateGroup>,
    pub drafts: HashMap<ExampleIdentity, CardDraft>,
    pub ai_map: HashMap<usize, ai::AiAnalysisResult>,
    pub undo_stack: UndoStack,
    pub counters: SessionCounters,
    pub card_idx: usize,
    pub known_words: HashSet<String>,
    pub ignored_words: HashSet<String>,
    pub status_notice: Option<String>,
}

impl SessionController {
    pub async fn new(groups: Vec<CandidateGroup>, db: &Database) -> Self {
        let known_words = db.get_known_words().await.unwrap_or_default();
        let ignored_words = db.get_ignored_words().await.unwrap_or_default();
        Self {
            groups,
            drafts: HashMap::new(),
            ai_map: HashMap::new(),
            undo_stack: UndoStack::default(),
            counters: SessionCounters::default(),
            card_idx: 0,
            known_words,
            ignored_words,
            status_notice: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn current_group(&self) -> Option<&CandidateGroup> {
        self.groups.get(self.card_idx)
    }

    pub fn current_group_mut(&mut self) -> Option<&mut CandidateGroup> {
        self.groups.get_mut(self.card_idx)
    }

    pub fn active_example(&self) -> Option<SentenceExample> {
        self.current_group().map(CandidateGroup::active_example)
    }

    pub fn set_ai_results(&mut self, map: HashMap<usize, ai::AiAnalysisResult>) {
        self.ai_map = map;
        for (idx, ai_res) in &self.ai_map {
            let Some(group) = self.groups.get(*idx) else {
                continue;
            };
            let id = group.active_example().identity;
            if let Some(draft) = self.drafts.get_mut(&id) {
                draft.set_ai_analysis(ai_res.clone());
            }
        }
    }

    pub async fn ensure_active_draft(
        &mut self,
        cfg: &AppConfig,
        db: &mut Database,
        client: &Arc<reqwest::Client>,
    ) -> Result<Option<ActiveCardView>> {
        let Some(group) = self.current_group().cloned() else {
            return Ok(None);
        };
        let example = group.active_example();
        let ai_owned = (group.selected == SelectedExample::Local(0))
            .then(|| self.ai_map.get(&self.card_idx).cloned())
            .flatten();
        let id = example.identity.clone();
        if let std::collections::hash_map::Entry::Vacant(entry) = self.drafts.entry(id.clone()) {
            let cand = example.to_candidate_sentence();
            let resolved = resolve_card_dict(&cand, ai_owned.as_ref(), cfg, db, client).await?;
            let mut draft = CardDraft::new(&example, resolved.dict_info, cfg.audio_padding_secs);
            draft.all_dict_candidates = resolved.all_candidates;
            if let Some(ai_res) = ai_owned {
                draft.set_ai_analysis(ai_res);
            }
            entry.insert(draft);
        } else if let (Some(ai_res), Some(existing)) = (ai_owned, self.drafts.get_mut(&id)) {
            if existing.ai_analysis.is_none() {
                existing.set_ai_analysis(ai_res);
            }
        }
        let Some(draft) = self.drafts.get(&id).cloned() else {
            return Ok(None);
        };
        let senses = dict::parse_senses(&draft.effective_definition());
        Ok(Some(ActiveCardView {
            card_index: self.card_idx,
            total_cards: self.groups.len(),
            is_known: self.known_words.contains(&example.target_word),
            local_index: group.active_local_index(),
            local_total: group.local_count(),
            example,
            draft,
            counters: self.counters,
            undo_len: self.undo_stack.len(),
            senses,
            status_notice: self.status_notice.clone(),
        }))
    }

    pub fn cycle_example(&mut self, forward: bool) -> bool {
        let changed = self.current_group_mut().is_some_and(|g| {
            if forward {
                g.cycle_next()
            } else {
                g.cycle_prev()
            }
        });
        self.status_notice = (!changed).then(|| "Only 1 local example available.".to_string());
        changed
    }

    pub fn select_online_example(&mut self, ex: SentenceExample) {
        if let Some(g) = self.current_group_mut() {
            g.select_online(ex);
            self.status_notice = Some("Switched to Nadeshiko example.".to_string());
        }
    }

    pub fn apply_edits(&mut self, identity: &ExampleIdentity, fields: &DraftEditableFields) {
        if let Some(d) = self.drafts.get_mut(identity) {
            d.apply_edited_fields(fields);
            self.status_notice = Some("Edits saved to draft.".to_string());
        }
    }

    pub fn select_dict_candidate(&mut self, identity: &ExampleIdentity, cand: LookupResult) {
        if let Some(d) = self.drafts.get_mut(identity) {
            d.select_dict_candidate(cand);
            self.status_notice = Some("Dictionary entry updated.".to_string());
        }
    }

    pub fn advance(&mut self) -> AdvanceState {
        if self.card_idx + 1 < self.groups.len() {
            self.card_idx += 1;
            self.status_notice = None;
            AdvanceState::NextCard
        } else {
            AdvanceState::SessionFinished
        }
    }

    pub async fn commit_mine(
        &mut self,
        chosen_sense: Option<String>,
        cfg: &AppConfig,
        db: &Database,
        client: &Arc<reqwest::Client>,
    ) -> Result<AdvanceState> {
        let Some(example) = self.active_example() else {
            return Ok(AdvanceState::SessionFinished);
        };
        let Some(draft) = self.drafts.get_mut(&example.identity) else {
            return Ok(AdvanceState::Stay);
        };
        let prev_draft = draft.clone();
        let Some(media) = prepare_media_for_commit(&example, draft, cfg, client).await? else {
            self.status_notice = Some(
                "Online media download failed. Draft preserved; retry or pick another.".into(),
            );
            return Ok(AdvanceState::Stay);
        };
        let final_def = chosen_sense.unwrap_or_else(|| draft.effective_definition());
        let (card_id, prev_known) = save_mined_card(
            &example,
            draft,
            &final_def,
            (media.audio_path.as_deref(), media.image_path.as_deref()),
            db,
        )
        .await?;
        let prev_counters = self.counters;
        self.counters.mined += 1;
        self.counters.reached += 1;
        self.known_words.insert(example.target_word.clone());
        self.undo_stack.push(UndoEntry {
            kind: UndoKind::Mined {
                card_id,
                expected_sentence: example.sentence.clone(),
                previous_known: prev_known,
                media_paths: media.newly_created,
            },
            target_word: example.target_word,
            example_identity: example.identity,
            card_idx: self.card_idx,
            previous_draft: prev_draft,
            previous_counters: prev_counters,
        });
        let _ = clean_abandoned_temp_media(&cfg.media_dir, 60);
        Ok(self.advance())
    }

    pub async fn commit_known(&mut self, db: &Database, mark_known: bool) -> Result<AdvanceState> {
        let Some(example) = self.active_example() else {
            return Ok(AdvanceState::SessionFinished);
        };
        let prev_draft = self.drafts.get(&example.identity).cloned();
        let prev_known = db.get_known_word_snapshot(&example.target_word).await?;
        let prev_counters = self.counters;
        if mark_known {
            db.add_known_words(std::slice::from_ref(&example.target_word))
                .await?;
            self.known_words.insert(example.target_word.clone());
            self.counters.known += 1;
        } else {
            db.remove_known_words(std::slice::from_ref(&example.target_word))
                .await?;
            self.known_words.remove(&example.target_word);
        }
        self.counters.reached += 1;
        if let Some(previous_draft) = prev_draft {
            let kind = if mark_known {
                UndoKind::Known {
                    previous_known: prev_known,
                }
            } else {
                UndoKind::UnmarkedKnown {
                    previous_known: prev_known,
                }
            };
            self.undo_stack.push(UndoEntry {
                kind,
                target_word: example.target_word,
                example_identity: example.identity,
                card_idx: self.card_idx,
                previous_draft,
                previous_counters: prev_counters,
            });
        }
        Ok(self.advance())
    }

    pub async fn commit_ignore(&mut self, db: &Database) -> Result<AdvanceState> {
        let Some(example) = self.active_example() else {
            return Ok(AdvanceState::SessionFinished);
        };
        let prev_draft = self.drafts.get(&example.identity).cloned();
        let prev_ign = db.get_ignored_word_added_at(&example.target_word).await?;
        let prev_counters = self.counters;
        db.add_ignored_word(&example.target_word).await?;
        self.ignored_words.insert(example.target_word.clone());
        self.counters.ignored += 1;
        self.counters.reached += 1;
        if let Some(previous_draft) = prev_draft {
            self.undo_stack.push(UndoEntry {
                kind: UndoKind::Ignored {
                    previous_ignored_added_at: prev_ign,
                },
                target_word: example.target_word,
                example_identity: example.identity,
                card_idx: self.card_idx,
                previous_draft,
                previous_counters: prev_counters,
            });
        }
        Ok(self.advance())
    }

    pub fn commit_skip(&mut self) -> AdvanceState {
        let Some(example) = self.active_example() else {
            return AdvanceState::SessionFinished;
        };
        let prev_draft = self.drafts.get(&example.identity).cloned();
        let prev_counters = self.counters;
        self.counters.skipped += 1;
        self.counters.reached += 1;
        if let Some(previous_draft) = prev_draft {
            self.undo_stack.push(UndoEntry {
                kind: UndoKind::Skipped,
                target_word: example.target_word,
                example_identity: example.identity,
                card_idx: self.card_idx,
                previous_draft,
                previous_counters: prev_counters,
            });
        }
        self.advance()
    }

    pub async fn undo(&mut self, db: &Database) {
        let Some(entry) = self.undo_stack.peek().cloned() else {
            self.status_notice = Some("Nothing to undo.".to_string());
            return;
        };
        match revert_undo_entry(db, &entry).await {
            Ok(msg) => {
                self.undo_stack.pop();
                self.card_idx = entry.card_idx.min(self.groups.len().saturating_sub(1));
                self.counters = entry.previous_counters;
                self.drafts
                    .insert(entry.example_identity.clone(), entry.previous_draft);
                self.known_words = db.get_known_words().await.unwrap_or_default();
                self.ignored_words = db.get_ignored_words().await.unwrap_or_default();
                self.status_notice = Some(msg);
            }
            Err(err) => {
                self.status_notice = Some(format!("Undo refused: {err}"));
            }
        }
    }

    pub fn report_active(&mut self) -> String {
        let Some(ex) = self.active_example() else {
            return "No active card to report.".to_string();
        };
        let Some(draft) = self.drafts.get(&ex.identity) else {
            return "Card draft not ready.".to_string();
        };
        let lookup = draft.effective_lookup();
        let warn = draft
            .ai_analysis
            .as_ref()
            .and_then(|a| a.parsing_warning.as_deref());
        let sug = draft.ai_suggested_definition();
        let (nat, lit) = (draft.effective_eng_natural(), draft.effective_eng_literal());
        let entry = ReportEntry::from_example(
            &ex,
            &lookup,
            ReportAiMeta {
                tokenizer_warning: warn,
                ai_suggestion: sug.as_deref(),
                ai_translation_natural: nat.as_deref(),
                ai_translation_literal: lit.as_deref(),
            },
        );
        let msg = match reports::append_report(&reports::reports_file_path(), &entry) {
            Ok(true) => "Reported card saved for review.".to_string(),
            Ok(false) => "Card was already reported.".to_string(),
            Err(err) => format!("Report failed: {err}"),
        };
        self.status_notice = Some(msg.clone());
        msg
    }
}
