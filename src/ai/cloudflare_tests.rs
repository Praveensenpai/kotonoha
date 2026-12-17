use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::cloudflare::summarize_cloudflare_error;
use super::prompt::build_cloudflare_payload;
use super::{CardBatchInput, DispatchEndpoints, UnifiedAiService};
use crate::config::AppConfig;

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
fn test_build_cloudflare_payload_disables_thinking_for_qwen3() {
    let cards = [sample_card()];
    let payload = build_cloudflare_payload("@cf/qwen/qwen3.8-27b", &cards);
    assert_eq!(payload["model"], "@cf/qwen/qwen3.8-27b");
    assert_eq!(payload["response_format"]["type"], "json_object");
    assert_eq!(payload["chat_template_kwargs"]["enable_thinking"], false);
    assert_eq!(payload["max_tokens"], 4096);
}

#[test]
fn test_summarize_cloudflare_error_is_concise() {
    let quota_body =
        r#"{"success":false,"errors":[{"code":7000,"message":"Daily neuron quota exceeded"}]}"#;
    assert_eq!(
        summarize_cloudflare_error(reqwest::StatusCode::TOO_MANY_REQUESTS, quota_body),
        "neuron/rate limit reached"
    );
}

#[tokio::test]
async fn test_three_tier_fallback_cloudflare_to_groq_to_gemini() {
    let cf_ok = r#"{"choices":[{"message":{"content":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"cf-gloss\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}}]}"#;
    let (cf_url, cf_handle) = spawn_single_mock_server("200 OK", cf_ok).await;

    let mut cfg = AppConfig::default();
    cfg.ai.primary_provider = crate::config::AiProvider::Cloudflare;
    cfg.ai.cloudflare_account_id = Some("acct_123".to_string());
    cfg.ai.cloudflare_api_token = Some("cf_tok_123".to_string());
    cfg.ai.cloudflare_model = "@cf/qwen/qwen3.8-27b".to_string();
    cfg.ai.groq_api_key = Some("gsk_123".to_string());
    cfg.ai.groq_model = "qwen/qwen3.8-27b".to_string();
    cfg.ai.gemini_api_key = Some("gem_123".to_string());
    cfg.ai.gemini_model = "gemini-3.5-flash-lite".to_string();

    let client = reqwest::Client::new();
    let cards = [sample_card()];
    let primary_endpoints = DispatchEndpoints {
        cloudflare_base_url: &cf_url,
        groq_base_url: "http://127.0.0.1:0",
        gemini_base_url: "http://127.0.0.1:0",
        cloudflare_retry_delays: &[],
        groq_retry_delays: &[],
        gemini_retry_delays: &[],
        request_timeout: Duration::from_secs(5),
        buffer_warnings: true,
    };

    let cf_outcome =
        UnifiedAiService::analyze_with_endpoints(&client, &cfg, &cards, &primary_endpoints)
            .await
            .expect("cloudflare primary success");
    assert_eq!(cf_outcome.model_used, "@cf/qwen/qwen3.8-27b");
    let cf_req = cf_handle.await.expect("cf req");
    assert!(cf_req.contains("POST /accounts/acct_123/ai/v1/chat/completions"));
    assert!(cf_req
        .to_ascii_lowercase()
        .contains("authorization: bearer cf_tok_123"));

    let (fail_cf_url, fail_cf_handle) = spawn_single_mock_server(
        "429 Too Many Requests",
        r#"{"errors":[{"message":"neuron limit"}]}"#,
    )
    .await;
    let (fail_groq_url, fail_groq_handle) =
        spawn_single_mock_server("429 Too Many Requests", r#"{"error":{"message":"OTPM"}}"#).await;
    let gemini_ok = r#"{"candidates":[{"content":{"parts":[{"text":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"gem-fallback\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}]}}]}"#;
    let (gemini_url, gemini_handle) = spawn_single_mock_server("200 OK", gemini_ok).await;

    let cascade_endpoints = DispatchEndpoints {
        cloudflare_base_url: &fail_cf_url,
        groq_base_url: &fail_groq_url,
        gemini_base_url: &gemini_url,
        cloudflare_retry_delays: &[],
        groq_retry_delays: &[],
        gemini_retry_delays: &[],
        request_timeout: Duration::from_secs(5),
        buffer_warnings: true,
    };

    let fallback_outcome =
        UnifiedAiService::analyze_with_endpoints(&client, &cfg, &cards, &cascade_endpoints)
            .await
            .expect("cascade to gemini");
    assert_eq!(fallback_outcome.model_used, "gemini-3.5-flash-lite");
    assert_eq!(fallback_outcome.warnings.len(), 2);
    assert!(fallback_outcome.warnings[0].contains("Cloudflare (@cf/qwen/qwen3.8-27b) skipped"));
    assert!(fallback_outcome.warnings[1].contains("Groq (qwen/qwen3.8-27b) skipped"));
    let _ = fail_cf_handle.await;
    let _ = fail_groq_handle.await;
    let _ = gemini_handle.await;
}

#[tokio::test]
async fn test_cloudflare_timeout_falls_back_without_double_retry() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let stall_url = format!("http://{addr}");

    let (tx, mut rx) = tokio::sync::mpsc::channel::<()>(4);
    let stall_handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let _ = tx.send(()).await;
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                drop(stream);
            });
        }
    });

    let groq_ok = r#"{"choices":[{"message":{"content":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"fast-groq\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}}]}"#;
    let (groq_url, groq_handle) = spawn_single_mock_server("200 OK", groq_ok).await;

    let mut cfg = AppConfig::default();
    cfg.ai.primary_provider = crate::config::AiProvider::Cloudflare;
    cfg.ai.cloudflare_account_id = Some("acct_123".to_string());
    cfg.ai.cloudflare_api_token = Some("cf_tok_123".to_string());
    cfg.ai.groq_api_key = Some("gsk_123".to_string());

    let client = reqwest::Client::new();
    let endpoints = DispatchEndpoints {
        cloudflare_base_url: &stall_url,
        groq_base_url: &groq_url,
        gemini_base_url: "http://127.0.0.1:0",
        cloudflare_retry_delays: &[1, 2],
        groq_retry_delays: &[],
        gemini_retry_delays: &[],
        request_timeout: Duration::from_millis(80),
        buffer_warnings: true,
    };
    let cards = [sample_card()];
    let outcome = UnifiedAiService::analyze_with_endpoints(&client, &cfg, &cards, &endpoints)
        .await
        .expect("groq fallback on cf timeout");
    assert_eq!(outcome.model_used, "qwen/qwen3.8-27b");
    assert!(rx.try_recv().is_ok());
    assert!(
        rx.try_recv().is_err(),
        "Cloudflare should not retry after timeout"
    );
    stall_handle.abort();
    let _ = groq_handle.await;
}

#[tokio::test]
async fn test_cloudflare_3036_sets_exhausted_flag_and_respects_groq_primary() {
    let cf_3036 = r#"{"success":false,"errors":[{"code":3036,"message":"You have used up your daily free allocation of 10,000 neurons. Please upgrade to Cloudflare's Workers Paid plan if you would like to continue usage."}]}"#;
    let (cf_url, cf_handle) = spawn_single_mock_server("429 Too Many Requests", cf_3036).await;
    let groq_ok = r#"{"choices":[{"message":{"content":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"from-groq\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}}]}"#;
    let (groq_url, groq_handle) = spawn_single_mock_server("200 OK", groq_ok).await;

    let mut cfg = AppConfig::default();
    cfg.ai.primary_provider = crate::config::AiProvider::Cloudflare;
    cfg.ai.cloudflare_account_id = Some("acct_123".to_string());
    cfg.ai.cloudflare_api_token = Some("cf_tok_123".to_string());
    cfg.ai.groq_api_key = Some("gsk_123".to_string());

    let client = reqwest::Client::new();
    let endpoints = DispatchEndpoints {
        cloudflare_base_url: &cf_url,
        groq_base_url: &groq_url,
        gemini_base_url: "http://127.0.0.1:0",
        cloudflare_retry_delays: &[1],
        groq_retry_delays: &[],
        gemini_retry_delays: &[],
        request_timeout: Duration::from_secs(5),
        buffer_warnings: true,
    };
    let cards = [sample_card()];
    let outcome = UnifiedAiService::analyze_with_endpoints(&client, &cfg, &cards, &endpoints)
        .await
        .expect("groq fallback on 3036");
    assert!(outcome.cloudflare_quota_exhausted);
    assert_eq!(outcome.model_used, "qwen/qwen3.8-27b");
    assert!(outcome.warnings[0].contains("until 00:00 UTC"));
    let _ = cf_handle.await;
    let _ = groq_handle.await;

    let (groq_primary_url, groq_primary_handle) = spawn_single_mock_server("200 OK", groq_ok).await;
    cfg.ai.primary_provider = crate::config::AiProvider::Groq;
    let groq_primary_endpoints = DispatchEndpoints {
        cloudflare_base_url: "http://127.0.0.1:0",
        groq_base_url: &groq_primary_url,
        gemini_base_url: "http://127.0.0.1:0",
        cloudflare_retry_delays: &[],
        groq_retry_delays: &[],
        gemini_retry_delays: &[],
        request_timeout: Duration::from_secs(5),
        buffer_warnings: true,
    };
    let groq_outcome =
        UnifiedAiService::analyze_with_endpoints(&client, &cfg, &cards, &groq_primary_endpoints)
            .await
            .expect("groq primary success");
    assert!(!groq_outcome.cloudflare_quota_exhausted);
    assert_eq!(groq_outcome.model_used, "qwen/qwen3.8-27b");
    let _ = groq_primary_handle.await;
}
