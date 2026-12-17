use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{CardBatchInput, GeminiAiService, GeminiRequestOptions};

fn sample_card() -> CardBatchInput<'static> {
    CardBatchInput {
        card_index: 0,
        sentence: "テスト",
        target_word: "テスト",
        target_reading: "てすと",
        candidates: &[],
        series_title: None,
        before_context: &[],
        after_context: &[],
    }
}

async fn spawn_slow_then_fast_server(
    slow_delay: Duration,
    valid_json: &'static str,
) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let addr = listener.local_addr().expect("mock server addr");
    let base_url = format!("http://{addr}");

    let handle = tokio::spawn(async move {
        let mut paths = Vec::new();
        let mut slow_handlers = Vec::new();
        for idx in 0..2 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("")
                .to_string();
            paths.push(path);

            if idx == 0 {
                slow_handlers.push(tokio::spawn(async move {
                    tokio::time::sleep(slow_delay).await;
                    drop(stream);
                }));
                continue;
            }

            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                valid_json.len(),
                valid_json
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
        for handler in slow_handlers {
            let _ = handler.await;
        }
        paths
    });

    (base_url, handle)
}

#[tokio::test]
async fn test_gemini_times_out_hung_model_and_rotates_to_fallback() {
    let valid_json = r#"{"candidates":[{"content":{"parts":[{"text":"{\"results\":[{\"card_index\":0,\"recommended_candidate_index\":null,\"recommended_sense_index\":null,\"recommended_reading\":null,\"parsing_warning\":null,\"custom_definition_suggestion\":\"test\",\"explanation\":null,\"english_natural\":null,\"english_literal\":null}]}"}]}}]}"#;
    let (base_url, server_handle) =
        spawn_slow_then_fast_server(Duration::from_millis(500), valid_json).await;

    let client = reqwest::Client::new();
    let fallbacks = vec!["gemini-3.8-flash".to_string()];
    let opts = GeminiRequestOptions {
        base_url: &base_url,
        api_key: "dummy_key",
        model: "gemini-3.6-flash",
        fallback_models: &fallbacks,
        retry_delays: &[0],
        request_timeout: Duration::from_millis(150),
        buffer_warnings: true,
    };
    let cards = [sample_card()];

    let outcome = GeminiAiService::analyze_batch_internal(&client, &opts, &cards)
        .await
        .expect("expected fallback success after timeout");
    assert_eq!(outcome.model_used, "gemini-3.8-flash");
    assert_eq!(outcome.warnings.len(), 1);
    assert!(outcome.warnings[0].contains("Timeout after 150ms"));

    let paths = server_handle.await.expect("server join");
    assert_eq!(paths.len(), 2);
    assert!(paths[0].contains("gemini-3.6-flash:generateContent"));
    assert!(paths[1].contains("gemini-3.8-flash:generateContent"));
}
