use std::path::PathBuf;

use super::*;

fn temp_db_path(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("kotonoha_test_cards_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("test.db")
}

async fn save_sample_card(db: &Database, sentence: &str, word: &str) -> i64 {
    db.save_mined_card(SaveMinedCardParams {
        sentence,
        target_word: word,
        reading: "よみ",
        pitch_accent: "0",
        definition: "def",
        audio_path: None,
        image_path: None,
        english_natural: None,
        english_literal: None,
        kannada_natural: None,
        kannada_literal: None,
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn test_pending_anki_sync_tracks_new_and_changed_cards_only() {
    let path = temp_db_path("pending_sync");
    let db = Database::open(&path).await.unwrap();
    assert!(!db.has_mined_cards().await.unwrap());
    assert!(db.get_cards_pending_anki_sync().await.unwrap().is_empty());

    let first = save_sample_card(&db, "一文目です。", "一").await;
    let second = save_sample_card(&db, "二文目です。", "二").await;
    let third = save_sample_card(&db, "三文目です。", "三").await;
    assert_eq!(db.get_cards_pending_anki_sync().await.unwrap().len(), 3);
    assert!(db.has_mined_cards().await.unwrap());

    db.mark_mined_card_synced(first, 101).await.unwrap();
    db.mark_mined_card_synced(second, 102).await.unwrap();
    db.mark_mined_card_synced(third, 103).await.unwrap();
    assert!(db.get_cards_pending_anki_sync().await.unwrap().is_empty());
    assert!(db.get_unsynced_mined_cards().await.unwrap().is_empty());

    db.update_card_translations(second, Some("Second line."), None)
        .await
        .unwrap();
    let pending = db.get_cards_pending_anki_sync().await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].0.id, second);
    assert_eq!(
        pending[0].0.english_natural.as_deref(),
        Some("Second line.")
    );
    assert_eq!(pending[0].1, Some(102));
    assert!(db.get_unsynced_mined_cards().await.unwrap().is_empty());

    db.mark_mined_card_synced(second, 102).await.unwrap();
    assert!(db.get_cards_pending_anki_sync().await.unwrap().is_empty());

    db.close().await.unwrap();
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}
