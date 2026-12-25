use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::rank::{analyze_and_rank_examples, OnlineFilter, RankContext};
use super::*;
use crate::config::NadeshikoSettings;
use crate::db::Database;
use crate::nlp::JapaneseTokenizer;

type MockResponse = (u16, Vec<(&'static str, &'static str)>, String);

async fn spawn_mock_server(responses: Vec<MockResponse>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    tokio::spawn(async move {
        for (status, headers, body) in responses {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf).await;
            hits_clone.fetch_add(1, Ordering::SeqCst);
            let mut resp = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            );
            for (k, v) in headers {
                resp.push_str(&format!("{k}: {v}\r\n"));
            }
            resp.push_str("Connection: close\r\n\r\n");
            resp.push_str(&body);
            let _ = socket.write_all(resp.as_bytes()).await;
        }
    });
    (format!("http://{addr}"), hits)
}

fn fixture_page(has_more: bool, cursor: Option<&str>) -> String {
    serde_json::json!({
        "segments": [
            {
                "publicId": "seg000000001",
                "position": 10,
                "startTimeMs": 1000,
                "endTimeMs": 3200,
                "episode": 4,
                "mediaPublicId": "media0000001",
                "textJa": { "content": "まだ諦めるには早いよ。", "highlight": null },
                "textEn": { "content": "It's still too early to give up.", "isMachineTranslated": false },
                "urls": { "imageUrl": "https://cdn.example/1.jpg", "audioUrl": "https://cdn.example/1.mp3", "videoUrl": null }
            },
            {
                "publicId": "seg000000002",
                "position": 12,
                "startTimeMs": 5000,
                "endTimeMs": 7000,
                "episode": 1,
                "mediaPublicId": "media0000001",
                "textJa": { "content": "今日は猫を見た。", "highlight": null },
                "textEn": null,
                "urls": { "imageUrl": null, "audioUrl": null, "videoUrl": null }
            }
        ],
        "includes": {
            "media": {
                "media0000001": {
                    "publicId": "media0000001",
                    "nameEn": "Sample Show",
                    "nameRomaji": "Sample",
                    "nameJa": "サンプル"
                }
            }
        },
        "pagination": {
            "hasMore": has_more,
            "estimatedTotalHits": 2,
            "cursor": cursor
        }
    })
    .to_string()
}

#[tokio::test]
async fn search_caches_results_and_serves_stale_offline() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = Database::open(&dir.path().join("test.db"))
        .await
        .expect("db");
    let (base_url, hits) =
        spawn_mock_server(vec![(200, vec![], fixture_page(true, Some("cur2")))]).await;
    let settings = NadeshikoSettings {
        enabled: true,
        page_size: 20,
        cache_ttl_hours: 24,
        request_timeout_seconds: 5,
        prefer_i1: true,
        api_key: Some("secret-test-key".to_string()),
        base_url: Some(base_url),
    };
    let provider =
        NadeshikoProvider::from_settings(reqwest::Client::new(), &settings, Some(db.clone()));
    let req = SearchRequest {
        target_word: "諦める".to_string(),
        query: "諦める".to_string(),
        page_size: 20,
        cursor: None,
    };

    let page1 = provider.search(&req).await.expect("page1");
    assert_eq!(page1.examples.len(), 2);
    assert!(page1.has_more);
    assert_eq!(page1.next_cursor.as_deref(), Some("cur2"));
    assert_eq!(
        page1.examples[0].source_title.as_deref(),
        Some("Sample Show")
    );
    assert!(!page1.from_stale_cache);

    // Second call hits fresh cache without touching network.
    let page2 = provider.search(&req).await.expect("cached");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(page2.examples.len(), 2);

    // Offline with expired TTL serves stale cache clearly marked.
    let offline_settings = NadeshikoSettings {
        cache_ttl_hours: 0,
        base_url: Some("http://127.0.0.1:1".to_string()),
        ..settings
    };
    let offline_provider =
        NadeshikoProvider::from_settings(reqwest::Client::new(), &offline_settings, Some(db));
    let stale = offline_provider.search(&req).await.expect("stale");
    assert!(stale.from_stale_cache);
}

#[tokio::test]
async fn handles_auth_failure_without_retry_and_redacts_secret() {
    let body = serde_json::json!({
        "code": "AUTH_CREDENTIALS_INVALID",
        "title": "Unauthorized",
        "detail": "Bad key secret-xyz-123",
        "status": 401
    })
    .to_string();
    let (base_url, hits) = spawn_mock_server(vec![(401, vec![], body)]).await;
    let settings = NadeshikoSettings {
        enabled: true,
        api_key: Some("secret-xyz-123".to_string()),
        base_url: Some(base_url),
        request_timeout_seconds: 5,
        ..NadeshikoSettings::default()
    };
    let provider = NadeshikoProvider::from_settings(reqwest::Client::new(), &settings, None);
    let req = SearchRequest {
        target_word: "諦める".to_string(),
        query: "諦める".to_string(),
        page_size: 20,
        cursor: None,
    };
    let err = provider.search(&req).await.expect_err("should fail 401");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "must not retry 401");
    assert!(!err.to_string().contains("secret-xyz-123"));
    assert!(err.to_string().contains("[REDACTED]"));
}

#[tokio::test]
async fn retries_transient_429_and_succeeds() {
    let rl_body = serde_json::json!({
        "code": "RATE_LIMIT_EXCEEDED",
        "title": "Too Many Requests",
        "detail": "slow down",
        "status": 429
    })
    .to_string();
    let (base_url, hits) = spawn_mock_server(vec![
        (429, vec![("Retry-After", "1")], rl_body),
        (200, vec![], fixture_page(false, None)),
    ])
    .await;
    let settings = NadeshikoSettings {
        enabled: true,
        api_key: Some("k".to_string()),
        base_url: Some(base_url),
        request_timeout_seconds: 5,
        ..NadeshikoSettings::default()
    };
    let provider = NadeshikoProvider::from_settings(reqwest::Client::new(), &settings, None);
    let req = SearchRequest {
        target_word: "諦める".to_string(),
        query: "諦める".to_string(),
        page_size: 20,
        cursor: None,
    };
    let page = provider.search(&req).await.expect("retry succeeds");
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    assert_eq!(page.examples.len(), 2);
}

#[test]
fn personalized_ranking_filters_missing_lemma_and_classifies_i1() {
    let tokenizer = JapaneseTokenizer::new_without_normalizer().expect("tokenizer");
    let raw = parse_search_page(&fixture_page(false, None), "諦める", false)
        .expect("parse")
        .examples;
    let known: HashSet<String> = ["まだ", "早い"].into_iter().map(str::to_string).collect();
    let ignored = HashSet::new();
    let ranked = analyze_and_rank_examples(
        raw,
        "諦める",
        &RankContext {
            tokenizer: &tokenizer,
            known_words: &known,
            ignored_words: &ignored,
            prefer_i1: true,
        },
    );
    // Second segment ("今日は猫を見た。") does not contain lemma 諦める and must be dropped.
    assert_eq!(ranked.len(), 1);
    assert_eq!(ranked[0].difficulty_label(), "i+1");
    assert!(OnlineFilter::I1.matches(&ranked[0]));
}
