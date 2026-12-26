use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{
    collect_ai_results, finalize_or_abort_prefetched, prepare_ai_batch_background,
    waiter::{classify_wait_key, WaitKeyAction},
    AiBatchPreparation, AiCollectOutcome,
};
use crate::ai::{AiAnalysisResult, BatchAnalysisOutcome};
use crate::config::AppConfig;
use crate::db::{Database, GetCachedAiParams};
use crate::miner::CandidateSentence;
use crate::srt::SubtitleSentence;
use crossterm::event::{KeyCode, KeyModifiers};

fn sample_candidate(text: &str, word: &str) -> CandidateSentence {
    CandidateSentence {
        sentence: SubtitleSentence {
            index: 0,
            start_ms: 1000,
            end_ms: 2000,
            text: text.to_string(),
            video_path: None,
            actor: None,
            review: None,
        },
        target_word: word.to_string(),
        target_surface: word.to_string(),
        target_reading: "てすと".to_string(),
        known_context_words: Vec::new(),
        unknown_context_words: vec![word.to_string()],
        ignored_context_words: Vec::new(),
        episode_freq: 1,
        density_tier: 1,
        quality_score: 1.0,
        video_path: PathBuf::new(),
        before_context: Vec::new(),
        after_context: Vec::new(),
        series_title: None,
    }
}

async fn open_temp_db(name: &str) -> (Database, PathBuf) {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("kotonoha_ai_batch_{name}_{unique}.db"));
    let db = Database::open(&path).await.expect("open temp db");
    (db, path)
}

#[tokio::test]
async fn test_prepare_ai_batch_background_reads_cache_and_marks_prefetched() {
    let (db, db_path) = open_temp_db("cache").await;
    let mut cfg = AppConfig::default();
    cfg.ai.enable_ai = true;
    cfg.ai.gemini_model = "gemini-3.6-flash".to_string();

    let cand = sample_candidate("テストの文です。", "テスト");
    let seeded = AiAnalysisResult {
        card_index: 0,
        custom_definition_suggestion: Some("test; trial".to_string()),
        ..Default::default()
    };
    db.cache_ai_analysis(
        &cand.sentence.text,
        &cand.target_word,
        &cfg.ai.gemini_model,
        &seeded,
    )
    .await
    .expect("seed ai cache");

    let client = Arc::new(reqwest::Client::new());
    let prep = prepare_ai_batch_background(std::slice::from_ref(&cand), &cfg, &db, &client).await;
    assert!(prep.prefetched);
    assert!(prep.task_handle.is_none());
    assert_eq!(prep.cached_results.len(), 1);

    let AiCollectOutcome::Ready(map) = collect_ai_results(prep, &[cand], &mut cfg, &db).await
    else {
        panic!("expected Ready outcome");
    };
    assert_eq!(
        map.get(&0)
            .and_then(|r| r.custom_definition_suggestion.as_deref()),
        Some("test; trial")
    );

    let _ = db.close().await;
    let _ = std::fs::remove_file(db_path);
}

#[tokio::test]
async fn test_finalize_or_abort_prefetched_aborts_pending_task() {
    let (db, db_path) = open_temp_db("abort").await;
    let mut cfg = AppConfig::default();
    let cand = sample_candidate("待つ文です。", "待つ");

    let pending = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
        Ok(BatchAnalysisOutcome {
            results: Vec::new(),
            model_used: "gemini-3.6-flash".to_string(),
            warnings: Vec::new(),
        })
    });

    let prep = AiBatchPreparation {
        cached_results: Vec::new(),
        task_handle: Some(pending),
        prefetched: true,
        started_at: Instant::now(),
    };

    let start = Instant::now();
    finalize_or_abort_prefetched(prep, &[cand], &mut cfg, &db).await;
    assert!(start.elapsed() < Duration::from_secs(1));

    let _ = db.close().await;
    let _ = std::fs::remove_file(db_path);
}

#[tokio::test]
async fn test_finalize_or_abort_prefetched_saves_finished_task_to_cache() {
    let (db, db_path) = open_temp_db("save_finished").await;
    let mut cfg = AppConfig::default();
    cfg.ai.gemini_model = "gemini-3.6-flash".to_string();
    let cand = sample_candidate("背景で完了した文です。", "完了");

    let finished = tokio::spawn(async {
        Ok(BatchAnalysisOutcome {
            results: vec![AiAnalysisResult {
                card_index: 0,
                custom_definition_suggestion: Some("completion".to_string()),
                ..Default::default()
            }],
            model_used: "gemini-3.6-flash".to_string(),
            warnings: Vec::new(),
        })
    });

    while !finished.is_finished() {
        tokio::task::yield_now().await;
    }

    let prep = AiBatchPreparation {
        cached_results: Vec::new(),
        task_handle: Some(finished),
        prefetched: true,
        started_at: Instant::now(),
    };

    finalize_or_abort_prefetched(prep, std::slice::from_ref(&cand), &mut cfg, &db).await;

    let cached = db
        .get_cached_ai_analysis(GetCachedAiParams {
            sentence: &cand.sentence.text,
            target_word: &cand.target_word,
            model: "gemini-3.6-flash",
            card_index: 0,
            ttl_minutes: 60,
        })
        .await
        .expect("query cache");
    assert_eq!(
        cached.and_then(|r| r.custom_definition_suggestion),
        Some("completion".to_string())
    );

    let _ = db.close().await;
    let _ = std::fs::remove_file(db_path);
}

#[test]
fn test_wait_key_classification() {
    assert_eq!(
        classify_wait_key(KeyCode::Char('q'), KeyModifiers::NONE),
        Some(WaitKeyAction::Cancel)
    );
    assert_eq!(
        classify_wait_key(KeyCode::Char('Q'), KeyModifiers::SHIFT),
        Some(WaitKeyAction::Cancel)
    );
    assert_eq!(
        classify_wait_key(KeyCode::Esc, KeyModifiers::NONE),
        Some(WaitKeyAction::Cancel)
    );
    assert_eq!(
        classify_wait_key(KeyCode::Char('c'), KeyModifiers::CONTROL),
        Some(WaitKeyAction::Cancel)
    );
    assert_eq!(
        classify_wait_key(KeyCode::Char('s'), KeyModifiers::NONE),
        Some(WaitKeyAction::SkipAi)
    );
    assert_eq!(
        classify_wait_key(KeyCode::Enter, KeyModifiers::NONE),
        Some(WaitKeyAction::SkipAi)
    );
    assert_eq!(
        classify_wait_key(KeyCode::Char('x'), KeyModifiers::NONE),
        None
    );
}

#[test]
fn test_build_cache_model_order_includes_agy_opencode_and_gemini() {
    let cfg = crate::config::AiSettings {
        enable_agy: true,
        agy_model: "gemini-helium-medium".to_string(),
        enable_opencode: true,
        opencode_model: "opencode/deepseek-v4.1-flash-free".to_string(),
        gemini_model: "gemini-3.5-flash-lite".to_string(),
        fallback_models: vec!["gemini-3.8-flash".to_string()],
        ..Default::default()
    };

    let order = crate::ai::build_cache_model_order(&cfg);
    assert_eq!(
        order,
        vec![
            "AGY (gemini-helium-medium)",
            "OpenCode (opencode/deepseek-v4.1-flash-free)",
            "gemini-3.5-flash-lite",
            "gemini-3.8-flash",
        ]
    );
}

#[tokio::test]
async fn test_prepare_ai_batch_hits_agy_and_opencode_cache() {
    let (db, db_path) = open_temp_db("cli_cache").await;
    let cfg = crate::config::AppConfig::default();
    let cand = sample_candidate("キャッシュ確認の文。", "確認");
    let seeded = AiAnalysisResult {
        card_index: 0,
        custom_definition_suggestion: Some("verification".to_string()),
        ..Default::default()
    };
    let agy_key_model = format!("AGY ({})", cfg.ai.agy_model);
    db.cache_ai_analysis(
        &cand.sentence.text,
        &cand.target_word,
        &agy_key_model,
        &seeded,
    )
    .await
    .expect("seed agy cache");

    let client = Arc::new(reqwest::Client::new());
    let prep = prepare_ai_batch_background(std::slice::from_ref(&cand), &cfg, &db, &client).await;
    assert_eq!(prep.cached_results.len(), 1);
    assert!(prep.task_handle.is_none());
    assert_eq!(
        prep.cached_results[0]
            .custom_definition_suggestion
            .as_deref(),
        Some("verification")
    );

    let _ = db.close().await;
    let _ = std::fs::remove_file(db_path);
}
