use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::prompt::{build_groq_payload, clean_json_text};
use super::{
    CardBatchInput, DispatchEndpoints, GroqAiService, GroqRequestOptions, UnifiedAiService,
};
use crate::config::AppConfig;
use crate::dict::LookupResult;

fn sample_card() -> CardBatchInput<'static> {
    CardBatchInput {
        card_index: 0,
        sentence: "テストの文です。",
        target_word: "テスト",
        target_reading: "てすと",
        candidates: &[],
        series_title: None,
        before_context: &[],
        after_context: &[],
    }
}

async fn spawn_single_mock_server(
    status_line: &'static str,
    body: &'static str,
) -> (String, tokio::task::JoinHandle<String>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let addr = listener.local_addr().expect("mock addr");
    let base_url = format!("http://{addr}");

    let handle = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let mut buf = [0u8; 8192];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();

        let resp = format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.shutdown().await;
        req
    });

    (base_url, handle)
}

#[test]
fn test_clean_json_text_strips_think_tags_and_fences() {
    let raw = "<think>reasoning here</think>\n```json\n{\"results\":[]}\n```";
    assert_eq!(clean_json_text(raw), "{\"results\":[]}");
}

#[test]
fn test_build_groq_payload_sets_json_and_non_thinking_for_qwen3() {
    let cards = [sample_card()];
    let payload = build_groq_payload("qwen/qwen3.8-27b", &cards);
    assert_eq!(payload["model"], "qwen/qwen3.8-27b");
    assert_eq!(payload["response_format"]["type"], "json_object");
    assert_eq!(payload["reasoning_effort"], "none");
    assert_eq!(payload["max_completion_tokens"], 250);
}

#[test]
fn test_summarize_groq_error_is_concise_single_line() {
    let otpm_body = r#"{"error":{"message":"Rate limit reached for model `qwen/qwen3.8-27b` in organization `org_123` service tier `on_demand` on output tokens per minute (OTPM): Limit 1000, Used 696, Requested 537.\nNeed more tokens? Upgrade at https://console.groq.com/settings/billing","type":"tokens","code":"rate_limit_exceeded"}}"#;
    assert_eq!(
        super::groq::summarize_groq_error(reqwest::StatusCode::TOO_MANY_REQUESTS, otpm_body),
        "OTPM limit reached"
    );

    let itpm_body = r#"{"error":{"message":"Request too large on input tokens per minute (ITPM): Limit 7000, Requested 7910"}}"#;
    assert_eq!(
        super::groq::summarize_groq_error(reqwest::StatusCode::PAYLOAD_TOO_LARGE, itpm_body),
        "ITPM limit reached"
    );
}

#[tokio::test]
async fn test_unified_ai_uses_groq_first_and_falls_back_to_gemini() {
    let groq_ok = r#"{"choices":[{"message":{"content":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"test\",\"explanation\":null,\"english_natural\":\"It is a test sentence.\",\"english_literal\":\"It is a test sentence.\"}]}"}}]}"#;
    let (groq_url, groq_handle) = spawn_single_mock_server("200 OK", groq_ok).await;
    let (unused_gemini_url, unused_gemini_handle) =
        spawn_single_mock_server("500 Internal Server Error", "{}").await;

    let mut cfg = AppConfig::default();
    cfg.ai.groq_api_key = Some("gsk_test_key".to_string());
    cfg.ai.groq_model = "qwen/qwen3.8-27b".to_string();
    cfg.ai.gemini_api_key = Some("gem_test_key".to_string());
    cfg.ai.gemini_model = "gemini-3.5-flash-lite".to_string();

    let client = reqwest::Client::new();
    let endpoints = DispatchEndpoints {
        cloudflare_base_url: "http://127.0.0.1:0",
        groq_base_url: &groq_url,
        gemini_base_url: &unused_gemini_url,
        cloudflare_retry_delays: &[],
        groq_retry_delays: &[],
        gemini_retry_delays: &[],
        request_timeout: Duration::from_secs(5),
        buffer_warnings: true,
    };
    let cards = [sample_card()];

    let outcome = UnifiedAiService::analyze_with_endpoints(&client, &cfg, &cards, &endpoints)
        .await
        .expect("groq success");
    assert_eq!(outcome.model_used, "qwen/qwen3.8-27b");
    assert_eq!(outcome.results.len(), 1);
    let groq_req = groq_handle.await.expect("groq request");
    assert!(groq_req.contains("POST /chat/completions"));
    assert!(groq_req
        .to_ascii_lowercase()
        .contains("authorization: bearer gsk_test_key"));
    unused_gemini_handle.abort();

    let (fail_groq_url, fail_groq_handle) = spawn_single_mock_server(
        "429 Too Many Requests",
        r#"{"error":{"message":"rate limit"}}"#,
    )
    .await;
    let gemini_ok = r#"{"candidates":[{"content":{"parts":[{"text":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"fallback\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}]}}]}"#;
    let (gemini_url, gemini_handle) = spawn_single_mock_server("200 OK", gemini_ok).await;

    let fallback_endpoints = DispatchEndpoints {
        cloudflare_base_url: "http://127.0.0.1:0",
        groq_base_url: &fail_groq_url,
        gemini_base_url: &gemini_url,
        cloudflare_retry_delays: &[],
        groq_retry_delays: &[],
        gemini_retry_delays: &[],
        request_timeout: Duration::from_secs(5),
        buffer_warnings: true,
    };
    let fallback_outcome =
        UnifiedAiService::analyze_with_endpoints(&client, &cfg, &cards, &fallback_endpoints)
            .await
            .expect("gemini fallback success");
    assert_eq!(fallback_outcome.model_used, "gemini-3.5-flash-lite");
    assert_eq!(
        fallback_outcome.results[0]
            .custom_definition_suggestion
            .as_deref(),
        Some("fallback")
    );
    assert!(fallback_outcome
        .warnings
        .iter()
        .any(|w| w.contains("using Gemini")));
    let _ = fail_groq_handle.await;
    let _ = gemini_handle.await;
}

#[test]
fn test_build_groq_payload_caps_candidates_at_three() {
    let candidates: Vec<LookupResult> = (1..=5)
        .map(|i| LookupResult {
            expression: format!("語{i}"),
            reading: format!("ご{i}"),
            definition: format!("meaning {i}"),
            pitch_accent: String::new(),
        })
        .collect();
    let card = CardBatchInput {
        card_index: 0,
        sentence: "テスト文",
        target_word: "語1",
        target_reading: "ご1",
        candidates: &candidates,
        series_title: None,
        before_context: &[],
        after_context: &[],
    };
    let payload = build_groq_payload("qwen/qwen3.8-27b", &[card]);
    let prompt = payload["messages"][1]["content"]
        .as_str()
        .expect("prompt string");
    assert!(prompt.contains("meaning 3"));
    assert!(!prompt.contains("meaning 4"));
    assert!(!prompt.contains("meaning 5"));
}

#[tokio::test]
async fn test_groq_splits_413_payload_and_collects_all_cards() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let base_url = format!("http://{addr}");

    let ok_0 = r#"{"choices":[{"message":{"content":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"first\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}}]}"#;
    let ok_1 = r#"{"choices":[{"message":{"content":"{\"results\":[{\"card_index\":1,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"second\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}}]}"#;
    let responses = [
        (
            "413 Payload Too Large",
            r#"{"error":{"message":"Request too large"}}"#,
        ),
        ("200 OK", ok_0),
        ("200 OK", ok_1),
    ];

    let server_handle = tokio::spawn(async move {
        for (status, body) in responses {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });

    let cards = [
        sample_card(),
        CardBatchInput {
            card_index: 1,
            ..sample_card()
        },
    ];
    let client = reqwest::Client::new();
    let opts = GroqRequestOptions {
        base_url: &base_url,
        api_key: "gsk_test",
        model: "qwen/qwen3.8-27b",
        retry_delays: &[],
        request_timeout: Duration::from_secs(5),
        buffer_warnings: true,
    };

    let outcome = GroqAiService::analyze_batch_internal(&client, &opts, &cards)
        .await
        .expect("split 413 success");
    assert_eq!(outcome.results.len(), 2);
    assert_eq!(
        outcome.results[0].custom_definition_suggestion.as_deref(),
        Some("first")
    );
    assert_eq!(
        outcome.results[1].custom_definition_suggestion.as_deref(),
        Some("second")
    );
    server_handle.await.expect("server");
}
