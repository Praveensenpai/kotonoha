use anyhow::Result;
use std::collections::VecDeque;
use std::path::PathBuf;

use crate::db::{Database, UndoMinedCardRequest, WordSnapshot};
use crate::domain::{CardDraft, ExampleIdentity};

pub const MAX_UNDO_HISTORY: usize = 50;

#[derive(Debug, Clone)]
pub enum UndoKind {
    Mined {
        card_id: i64,
        expected_sentence: String,
        previous_known: Option<WordSnapshot>,
        media_paths: Vec<PathBuf>,
    },
    Known {
        previous_known: Option<WordSnapshot>,
    },
    UnmarkedKnown {
        previous_known: Option<WordSnapshot>,
    },
    Ignored {
        previous_ignored_added_at: Option<String>,
    },
    Skipped,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SessionCounters {
    pub mined: usize,
    pub known: usize,
    pub skipped: usize,
    pub ignored: usize,
    pub reached: usize,
}

#[derive(Debug, Clone)]
pub struct UndoEntry {
    pub kind: UndoKind,
    pub target_word: String,
    pub example_identity: ExampleIdentity,
    pub batch_idx: usize,
    pub card_idx: usize,
    pub previous_draft: CardDraft,
    pub previous_counters: SessionCounters,
}

#[derive(Debug, Default)]
pub struct UndoStack {
    entries: VecDeque<UndoEntry>,
}

impl UndoStack {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn push(&mut self, entry: UndoEntry) {
        if self.entries.len() >= MAX_UNDO_HISTORY {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn peek(&self) -> Option<&UndoEntry> {
        self.entries.back()
    }

    pub fn pop(&mut self) -> Option<UndoEntry> {
        self.entries.pop_back()
    }

    pub fn mined_card_count_for_word(&self, word: &str) -> usize {
        self.entries
            .iter()
            .filter(|e| e.target_word == word && matches!(e.kind, UndoKind::Mined { .. }))
            .count()
    }
}

async fn remove_unreferenced_media(db: &Database, card_id: i64, media_paths: &[PathBuf]) {
    for path in media_paths {
        let path_str = path.to_string_lossy();
        let still_used = db
            .is_media_path_referenced_by_other_card(&path_str, Some(card_id))
            .await
            .unwrap_or(true);
        if !still_used {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Attempt to reverse the database mutation recorded in `entry`.
/// On failure, the caller MUST leave the entry on the undo stack so nothing is lost.
pub async fn revert_undo_entry(db: &Database, entry: &UndoEntry) -> Result<String> {
    match &entry.kind {
        UndoKind::Mined {
            card_id,
            expected_sentence,
            previous_known,
            media_paths,
        } => {
            db.undo_mined_card(UndoMinedCardRequest {
                card_id: *card_id,
                target_word: &entry.target_word,
                expected_sentence,
                previous_known: previous_known.as_ref(),
            })
            .await?;
            remove_unreferenced_media(db, *card_id, media_paths).await;
            Ok(format!("Undid mined card for '{}'.", entry.target_word))
        }
        UndoKind::Known { previous_known } => {
            db.restore_known_word_state(&entry.target_word, previous_known.as_ref())
                .await?;
            Ok(format!("Undid mark known for '{}'.", entry.target_word))
        }
        UndoKind::UnmarkedKnown { previous_known } => {
            db.restore_known_word_state(&entry.target_word, previous_known.as_ref())
                .await?;
            Ok(format!("Undid unmark known for '{}'.", entry.target_word))
        }
        UndoKind::Ignored {
            previous_ignored_added_at,
        } => {
            db.restore_ignored_word_state(&entry.target_word, previous_ignored_added_at.as_deref())
                .await?;
            Ok(format!("Undid ignore for '{}'.", entry.target_word))
        }
        UndoKind::Skipped => Ok(format!("Returned to skipped card '{}'.", entry.target_word)),
    }
}
