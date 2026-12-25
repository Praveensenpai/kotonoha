use anyhow::Result;
use sea_orm::{
    sea_query::Expr, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
};
use std::collections::HashSet;
use std::path::PathBuf;

use super::entities::*;
use super::Database;

#[derive(Debug, Clone)]
pub struct MinedCard {
    pub id: i64,
    pub sentence: String,
    pub target_word: String,
    pub reading: String,
    pub pitch_accent: String,
    pub definition: String,
    pub audio_path: Option<String>,
    pub image_path: Option<String>,
    pub english_natural: Option<String>,
    pub english_literal: Option<String>,
    pub notes: Option<String>,
}

impl From<mined_cards::Model> for MinedCard {
    fn from(m: mined_cards::Model) -> Self {
        Self {
            id: m.id,
            sentence: m.sentence,
            target_word: m.target_word,
            reading: m.reading.unwrap_or_default(),
            pitch_accent: m.pitch_accent.unwrap_or_default(),
            definition: m.definition.unwrap_or_default(),
            audio_path: m.audio_path,
            image_path: m.image_path,
            english_natural: m.english_natural,
            english_literal: m.english_literal,
            notes: m.notes,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CardSourceMeta<'a> {
    pub source_provider: Option<&'a str>,
    pub source_id: Option<&'a str>,
    pub source_title: Option<&'a str>,
    pub episode_label: Option<&'a str>,
    pub cue_start_ms: Option<i64>,
    pub cue_end_ms: Option<i64>,
    pub audio_start_ms: Option<i64>,
    pub audio_end_ms: Option<i64>,
    pub notes: Option<&'a str>,
}

pub struct SaveMinedCardParams<'a> {
    pub sentence: &'a str,
    pub target_word: &'a str,
    pub reading: &'a str,
    pub pitch_accent: &'a str,
    pub definition: &'a str,
    pub audio_path: Option<&'a str>,
    pub image_path: Option<&'a str>,
    pub english_natural: Option<&'a str>,
    pub english_literal: Option<&'a str>,
    pub kannada_natural: Option<&'a str>,
    pub kannada_literal: Option<&'a str>,
}

impl Database {
    #[cfg(test)]
    pub async fn save_mined_card(&self, params: SaveMinedCardParams<'_>) -> Result<i64> {
        let (id, _) = self
            .save_mined_card_with_meta(params, CardSourceMeta::default())
            .await?;
        Ok(id)
    }

    pub async fn save_mined_card_with_meta(
        &self,
        params: SaveMinedCardParams<'_>,
        meta: CardSourceMeta<'_>,
    ) -> Result<(i64, Option<(String, String)>)> {
        use sea_orm::{sea_query::OnConflict, TransactionTrait};
        let now = chrono::Utc::now().to_rfc3339();
        let txn = self.conn.begin().await?;
        let prev_known = KnownWords::find_by_id(params.target_word.to_string())
            .one(&txn)
            .await?
            .map(|m| (m.source, m.added_at));
        let active = mined_cards::ActiveModel {
            sentence: Set(params.sentence.to_string()),
            target_word: Set(params.target_word.to_string()),
            reading: Set(Some(params.reading.to_string())),
            pitch_accent: Set(Some(params.pitch_accent.to_string())),
            definition: Set(Some(params.definition.to_string())),
            audio_path: Set(params.audio_path.map(str::to_string)),
            image_path: Set(params.image_path.map(str::to_string)),
            english_natural: Set(params.english_natural.map(str::to_string)),
            english_literal: Set(params.english_literal.map(str::to_string)),
            kannada_natural: Set(params.kannada_natural.map(str::to_string)),
            kannada_literal: Set(params.kannada_literal.map(str::to_string)),
            anki_note_id: Set(None),
            anki_sync_pending: Set(true),
            created_at: Set(now.clone()),
            source_provider: Set(meta.source_provider.map(str::to_string)),
            source_id: Set(meta.source_id.map(str::to_string)),
            source_title: Set(meta.source_title.map(str::to_string)),
            episode_label: Set(meta.episode_label.map(str::to_string)),
            cue_start_ms: Set(meta.cue_start_ms),
            cue_end_ms: Set(meta.cue_end_ms),
            audio_start_ms: Set(meta.audio_start_ms),
            audio_end_ms: Set(meta.audio_end_ms),
            notes: Set(meta.notes.map(str::to_string)),
            ..Default::default()
        };
        let res = MinedCards::insert(active).exec(&txn).await?;
        let known_model = known_words::ActiveModel {
            word: Set(params.target_word.to_string()),
            source: Set("mined".to_string()),
            added_at: Set(now),
        };
        KnownWords::insert(known_model)
            .on_conflict(
                OnConflict::column(known_words::Column::Word)
                    .update_column(known_words::Column::Source)
                    .to_owned(),
            )
            .exec(&txn)
            .await?;
        txn.commit().await?;
        Ok((res.last_insert_id, prev_known))
    }

    pub async fn get_cards_pending_anki_sync(&self) -> Result<Vec<(MinedCard, Option<i64>)>> {
        let items = MinedCards::find()
            .filter(
                mined_cards::Column::AnkiNoteId
                    .is_null()
                    .or(mined_cards::Column::AnkiSyncPending.eq(true)),
            )
            .order_by_asc(mined_cards::Column::Id)
            .all(&self.conn)
            .await?;

        Ok(items
            .into_iter()
            .map(|m| {
                let note_id = m.anki_note_id;
                (MinedCard::from(m), note_id)
            })
            .collect())
    }

    pub async fn count_cards_pending_anki_sync(&self) -> Result<usize> {
        let count = MinedCards::find()
            .filter(
                mined_cards::Column::AnkiNoteId
                    .is_null()
                    .or(mined_cards::Column::AnkiSyncPending.eq(true)),
            )
            .count(&self.conn)
            .await?;
        Ok(count as usize)
    }

    pub async fn has_mined_cards(&self) -> Result<bool> {
        Ok(MinedCards::find().count(&self.conn).await? > 0)
    }

    pub async fn get_cards_missing_translations(&self) -> Result<Vec<MinedCard>> {
        let items = MinedCards::find()
            .filter(
                mined_cards::Column::EnglishNatural
                    .is_null()
                    .or(mined_cards::Column::EnglishNatural.eq("")),
            )
            .order_by_asc(mined_cards::Column::Id)
            .all(&self.conn)
            .await?;

        Ok(items.into_iter().map(MinedCard::from).collect())
    }

    pub async fn update_card_translations(
        &self,
        card_id: i64,
        english_natural: Option<&str>,
        english_literal: Option<&str>,
    ) -> Result<()> {
        MinedCards::update_many()
            .col_expr(
                mined_cards::Column::EnglishNatural,
                Expr::value(english_natural.map(str::to_string)),
            )
            .col_expr(
                mined_cards::Column::EnglishLiteral,
                Expr::value(english_literal.map(str::to_string)),
            )
            .col_expr(mined_cards::Column::AnkiSyncPending, Expr::value(true))
            .filter(mined_cards::Column::Id.eq(card_id))
            .exec(&self.conn)
            .await?;
        Ok(())
    }

    pub async fn mark_mined_card_synced(&self, card_id: i64, anki_note_id: i64) -> Result<()> {
        MinedCards::update_many()
            .col_expr(
                mined_cards::Column::AnkiNoteId,
                Expr::value(Some(anki_note_id)),
            )
            .col_expr(mined_cards::Column::AnkiSyncPending, Expr::value(false))
            .filter(mined_cards::Column::Id.eq(card_id))
            .exec(&self.conn)
            .await?;
        Ok(())
    }

    pub async fn get_unsynced_media_paths(&self) -> Result<HashSet<PathBuf>> {
        let cards = MinedCards::find()
            .filter(mined_cards::Column::AnkiNoteId.is_null())
            .all(&self.conn)
            .await?;
        let mut set = HashSet::new();
        for r in cards {
            if let Some(a) = r.audio_path {
                set.insert(PathBuf::from(a));
            }
            if let Some(i) = r.image_path {
                set.insert(PathBuf::from(i));
            }
        }
        Ok(set)
    }
}

#[cfg(test)]
mod tests;
