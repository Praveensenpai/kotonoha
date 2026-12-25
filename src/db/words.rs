use anyhow::Result;
use sea_orm::{
    sea_query::OnConflict, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
    TransactionTrait,
};
use std::collections::HashSet;

use super::entities::*;
use super::Database;

const WORD_BATCH_SIZE: usize = 250;

impl Database {
    pub async fn word_counts(&self) -> Result<(usize, usize, usize)> {
        let count =
            |source: &str| KnownWords::find().filter(known_words::Column::Source.eq(source));
        Ok((
            count("known").count(&self.conn).await? as usize,
            count("mined").count(&self.conn).await? as usize,
            IgnoredWords::find().count(&self.conn).await? as usize,
        ))
    }
    pub async fn bundle_count(&self) -> Result<usize> {
        Ok(BundledMedia::find().count(&self.conn).await? as usize)
    }
    pub async fn get_known_words(&self) -> Result<HashSet<String>> {
        let items = KnownWords::find().all(&self.conn).await?;
        Ok(items.into_iter().map(|m| m.word).collect())
    }

    pub async fn get_known_words_by_source(&self, source: &str) -> Result<HashSet<String>> {
        let items = KnownWords::find()
            .filter(known_words::Column::Source.eq(source))
            .all(&self.conn)
            .await?;
        Ok(items.into_iter().map(|m| m.word).collect())
    }

    pub async fn add_known_words(&self, words: &[String]) -> Result<usize> {
        self.add_known_words_with_source(words, "known").await
    }

    pub async fn add_known_words_with_source(
        &self,
        words: &[String],
        source: &str,
    ) -> Result<usize> {
        let clean: Vec<&str> = words
            .iter()
            .map(|w| w.trim())
            .filter(|w| !w.is_empty())
            .collect();
        if clean.is_empty() {
            return Ok(0);
        }
        let now = chrono::Utc::now().to_rfc3339();
        let txn = self.conn.begin().await?;
        for chunk in clean.chunks(WORD_BATCH_SIZE) {
            let models: Vec<known_words::ActiveModel> = chunk
                .iter()
                .map(|w| known_words::ActiveModel {
                    word: Set((*w).to_string()),
                    source: Set(source.to_string()),
                    added_at: Set(now.clone()),
                })
                .collect();
            KnownWords::insert_many(models)
                .on_conflict(
                    OnConflict::column(known_words::Column::Word)
                        .update_column(known_words::Column::Source)
                        .to_owned(),
                )
                .exec(&txn)
                .await?;
        }
        txn.commit().await?;
        Ok(clean.len())
    }

    pub async fn get_known_words_sorted_by_source(&self, source: &str) -> Result<Vec<String>> {
        let items = KnownWords::find()
            .filter(known_words::Column::Source.eq(source))
            .order_by_desc(known_words::Column::AddedAt)
            .order_by_asc(known_words::Column::Word)
            .all(&self.conn)
            .await?;
        Ok(items.into_iter().map(|m| m.word).collect())
    }

    pub async fn remove_known_words(&self, words: &[String]) -> Result<usize> {
        let clean_words: Vec<&str> = words
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if clean_words.is_empty() {
            return Ok(0);
        }
        let res = KnownWords::delete_many()
            .filter(known_words::Column::Word.is_in(clean_words))
            .exec(&self.conn)
            .await?;
        Ok(res.rows_affected as usize)
    }

    pub async fn get_ignored_words(&self) -> Result<HashSet<String>> {
        let items = IgnoredWords::find().all(&self.conn).await?;
        Ok(items.into_iter().map(|m| m.word).collect())
    }

    pub async fn add_ignored_word(&self, word: &str) -> Result<()> {
        let _ = self.add_ignored_words(&[word.to_string()]).await?;
        Ok(())
    }

    pub async fn add_ignored_words(&self, words: &[String]) -> Result<usize> {
        let clean: Vec<&str> = words
            .iter()
            .map(|w| w.trim())
            .filter(|w| !w.is_empty())
            .collect();
        if clean.is_empty() {
            return Ok(0);
        }
        let now = chrono::Utc::now().to_rfc3339();
        let txn = self.conn.begin().await?;
        for chunk in clean.chunks(WORD_BATCH_SIZE) {
            let models: Vec<ignored_words::ActiveModel> = chunk
                .iter()
                .map(|w| ignored_words::ActiveModel {
                    word: Set((*w).to_string()),
                    added_at: Set(now.clone()),
                })
                .collect();
            let _ = IgnoredWords::insert_many(models)
                .on_conflict(
                    OnConflict::column(ignored_words::Column::Word)
                        .do_nothing()
                        .to_owned(),
                )
                .exec(&txn)
                .await;
        }
        txn.commit().await?;
        Ok(clean.len())
    }

    pub async fn get_ignored_words_sorted(&self) -> Result<Vec<String>> {
        let items = IgnoredWords::find()
            .order_by_desc(ignored_words::Column::AddedAt)
            .order_by_asc(ignored_words::Column::Word)
            .all(&self.conn)
            .await?;
        Ok(items.into_iter().map(|m| m.word).collect())
    }

    pub async fn remove_ignored_words(&self, words: &[String]) -> Result<usize> {
        let clean_words: Vec<&str> = words
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if clean_words.is_empty() {
            return Ok(0);
        }
        let res = IgnoredWords::delete_many()
            .filter(ignored_words::Column::Word.is_in(clean_words))
            .exec(&self.conn)
            .await?;
        Ok(res.rows_affected as usize)
    }
}

#[tokio::test]
async fn overview_counts_match_stored_records() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Database::open(&temp.path().join("cards.db")).await?;
    db.add_known_words(&["猫".into(), "犬".into()]).await?;
    db.add_known_words_with_source(&["本".into()], "mined")
        .await?;
    db.add_ignored_word("花子").await?;
    db.record_bundle(
        std::path::Path::new("test.koto"),
        "a.mkv",
        "a.srt",
        "a",
        "b",
    )
    .await?;
    assert_eq!(db.word_counts().await?, (2, 1, 1));
    assert_eq!(
        db.bundle_count().await?,
        db.get_all_bundled_media().await?.len()
    );
    db.close().await
}
