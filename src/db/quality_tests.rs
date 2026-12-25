use super::*;

#[tokio::test]
async fn migrates_synthetic_v2_database_preserving_existing_records() -> Result<()> {
    use sea_orm::{ConnectOptions, ConnectionTrait, Database as SeaDatabase};
    let dir = tempfile::tempdir()?;
    let db_path = dir.path().join("v2.db");
    let url = format!("sqlite://{}?mode=rwc", db_path.display());
    let conn = SeaDatabase::connect(ConnectOptions::new(url)).await?;
    conn.execute_unprepared(
        "
        CREATE TABLE known_words (word TEXT PRIMARY KEY, source TEXT DEFAULT 'known', added_at TEXT NOT NULL);
        CREATE TABLE ignored_words (word TEXT PRIMARY KEY, added_at TEXT NOT NULL);
        CREATE TABLE mined_cards (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            sentence TEXT NOT NULL,
            target_word TEXT NOT NULL,
            reading TEXT,
            pitch_accent TEXT,
            definition TEXT,
            audio_path TEXT,
            image_path TEXT,
            english_natural TEXT,
            english_literal TEXT,
            kannada_natural TEXT,
            kannada_literal TEXT,
            anki_note_id INTEGER,
            anki_sync_pending BOOLEAN NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );
        INSERT INTO known_words(word, source, added_at) VALUES ('猫', 'known', '2026-01-01T00:00:00Z');
        INSERT INTO ignored_words(word, added_at) VALUES ('太郎', '2026-01-01T00:00:00Z');
        INSERT INTO mined_cards(sentence, target_word, reading, definition, anki_note_id, anki_sync_pending, created_at)
            VALUES ('猫がいた。', '猫', 'ねこ', 'cat', 42, 0, '2026-01-01T00:00:00Z');
        PRAGMA user_version = 2;
        ",
    )
    .await?;
    conn.close().await?;

    let db = Database::open(&db_path).await?;
    assert!(db.table_accessible("online_search_cache").await);
    assert!(db.table_accessible("grammar_cache").await);
    assert!(db.get_known_words().await?.contains("猫"));
    assert!(db.get_ignored_words().await?.contains("太郎"));
    assert!(db.has_mined_cards().await?);
    assert_eq!(db.count_cards_pending_anki_sync().await?, 0);
    db.close().await?;

    // Idempotent reopen.
    let db2 = Database::open(&db_path).await?;
    assert!(db2.table_accessible("online_search_cache").await);
    db2.close().await?;
    Ok(())
}

#[tokio::test]
async fn undo_mined_card_restores_prior_word_and_protects_synced_or_other_cards() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Database::open(&dir.path().join("undo.db")).await?;
    db.add_known_words_with_source(&["諦める".to_string()], "known")
        .await?;
    let first_snap = db.get_known_word_snapshot("諦める").await?.expect("snap");

    // Existing card sharing the same target word.
    let (card1, _) = db
        .save_mined_card_with_meta(
            SaveMinedCardParams {
                sentence: "古い例文。",
                target_word: "諦める",
                reading: "あきらめる",
                pitch_accent: "4",
                definition: "give up",
                audio_path: None,
                image_path: None,
                english_natural: None,
                english_literal: None,
                kannada_natural: None,
                kannada_literal: None,
            },
            CardSourceMeta::default(),
        )
        .await?;
    db.mark_mined_card_synced(card1, 9001).await?;

    // Refuses undo for synced card.
    assert!(db
        .undo_mined_card(UndoMinedCardRequest {
            card_id: card1,
            target_word: "諦める",
            expected_sentence: "古い例文。",
            previous_known: Some(&first_snap),
        })
        .await
        .is_err());

    // Newly mined unsynced card for the same target word.
    let (card2, prev) = db
        .save_mined_card_with_meta(
            SaveMinedCardParams {
                sentence: "新しい例文。",
                target_word: "諦める",
                reading: "あきらめる",
                pitch_accent: "4",
                definition: "give up",
                audio_path: None,
                image_path: None,
                english_natural: Some("New sentence."),
                english_literal: None,
                kannada_natural: None,
                kannada_literal: None,
            },
            CardSourceMeta {
                source_provider: Some("nadeshiko"),
                source_id: Some("nadeshiko:seg1"),
                notes: Some("Source: Nadeshiko · Show · Episode 01"),
                ..CardSourceMeta::default()
            },
        )
        .await?;
    let prev_snap = prev.map(|(source, added_at)| WordSnapshot { source, added_at });

    // Refuses undo when sentence was modified externally.
    assert!(db
        .undo_mined_card(UndoMinedCardRequest {
            card_id: card2,
            target_word: "諦める",
            expected_sentence: "別の文。",
            previous_known: prev_snap.as_ref(),
        })
        .await
        .is_err());

    // Exact undo deletes only card2, preserves card1, and restores prior source.
    db.undo_mined_card(UndoMinedCardRequest {
        card_id: card2,
        target_word: "諦める",
        expected_sentence: "新しい例文。",
        previous_known: prev_snap.as_ref(),
    })
    .await?;
    assert!(db.has_mined_cards().await?);
    assert_eq!(db.count_cards_pending_anki_sync().await?, 0);
    let restored = db
        .get_known_word_snapshot("諦める")
        .await?
        .expect("restored");
    assert_eq!(restored.source, "mined");
    db.close().await?;
    Ok(())
}
