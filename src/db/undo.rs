use anyhow::{bail, Result};
use sea_orm::{
    sea_query::OnConflict, ColumnTrait, EntityTrait, QueryFilter, Set, TransactionTrait,
};

use super::entities::*;
use super::Database;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordSnapshot {
    pub source: String,
    pub added_at: String,
}

#[derive(Debug, Clone)]
pub struct UndoMinedCardRequest<'a> {
    pub card_id: i64,
    pub target_word: &'a str,
    pub expected_sentence: &'a str,
    pub previous_known: Option<&'a WordSnapshot>,
}

impl Database {
    pub async fn get_known_word_snapshot(&self, word: &str) -> Result<Option<WordSnapshot>> {
        let row = KnownWords::find_by_id(word.to_string())
            .one(&self.conn)
            .await?;
        Ok(row.map(|m| WordSnapshot {
            source: m.source,
            added_at: m.added_at,
        }))
    }

    pub async fn get_ignored_word_added_at(&self, word: &str) -> Result<Option<String>> {
        let row = IgnoredWords::find_by_id(word.to_string())
            .one(&self.conn)
            .await?;
        Ok(row.map(|m| m.added_at))
    }

    pub async fn undo_mined_card(&self, req: UndoMinedCardRequest<'_>) -> Result<()> {
        let txn = self.conn.begin().await?;
        let Some(card) = MinedCards::find_by_id(req.card_id).one(&txn).await? else {
            bail!(
                "Card #{} no longer exists locally; cannot undo.",
                req.card_id
            );
        };
        if card.anki_note_id.is_some() {
            bail!("Card has already been synced to Anki; refusing undo.");
        }
        if !card.anki_sync_pending {
            bail!("Card sync state changed externally; refusing undo.");
        }
        if card.target_word != req.target_word || card.sentence != req.expected_sentence {
            bail!("Card record was modified externally; refusing undo.");
        }
        let deleted = MinedCards::delete_many()
            .filter(mined_cards::Column::Id.eq(req.card_id))
            .filter(mined_cards::Column::AnkiNoteId.is_null())
            .exec(&txn)
            .await?;
        if deleted.rows_affected != 1 {
            bail!("Card could not be removed safely (possible concurrent sync).");
        }
        restore_known_in_txn(&txn, req.target_word, req.previous_known).await?;
        txn.commit().await?;
        Ok(())
    }

    pub async fn restore_known_word_state(
        &self,
        word: &str,
        previous: Option<&WordSnapshot>,
    ) -> Result<()> {
        let txn = self.conn.begin().await?;
        restore_known_in_txn(&txn, word, previous).await?;
        txn.commit().await?;
        Ok(())
    }

    pub async fn restore_ignored_word_state(
        &self,
        word: &str,
        previous_added_at: Option<&str>,
    ) -> Result<()> {
        let txn = self.conn.begin().await?;
        match previous_added_at {
            Some(added_at) => {
                let model = ignored_words::ActiveModel {
                    word: Set(word.to_string()),
                    added_at: Set(added_at.to_string()),
                };
                IgnoredWords::insert(model)
                    .on_conflict(
                        OnConflict::column(ignored_words::Column::Word)
                            .update_column(ignored_words::Column::AddedAt)
                            .to_owned(),
                    )
                    .exec(&txn)
                    .await?;
            }
            None => {
                IgnoredWords::delete_by_id(word.to_string())
                    .exec(&txn)
                    .await?;
            }
        }
        txn.commit().await?;
        Ok(())
    }

    pub async fn is_media_path_referenced_by_other_card(
        &self,
        path: &str,
        exclude_card_id: Option<i64>,
    ) -> Result<bool> {
        let mut query = MinedCards::find().filter(
            mined_cards::Column::AudioPath
                .eq(path)
                .or(mined_cards::Column::ImagePath.eq(path)),
        );
        if let Some(id) = exclude_card_id {
            query = query.filter(mined_cards::Column::Id.ne(id));
        }
        Ok(query.one(&self.conn).await?.is_some())
    }
}

async fn restore_known_in_txn<C: sea_orm::ConnectionTrait>(
    txn: &C,
    word: &str,
    previous: Option<&WordSnapshot>,
) -> Result<()> {
    match previous {
        Some(snap) => {
            let model = known_words::ActiveModel {
                word: Set(word.to_string()),
                source: Set(snap.source.clone()),
                added_at: Set(snap.added_at.clone()),
            };
            KnownWords::insert(model)
                .on_conflict(
                    OnConflict::column(known_words::Column::Word)
                        .update_columns([known_words::Column::Source, known_words::Column::AddedAt])
                        .to_owned(),
                )
                .exec(txn)
                .await?;
        }
        None => {
            KnownWords::delete_by_id(word.to_string()).exec(txn).await?;
        }
    }
    Ok(())
}
