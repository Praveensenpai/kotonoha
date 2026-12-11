use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiAnalysisResult {
    pub card_index: usize,
    pub recommended_candidate_index: Option<usize>,
    pub recommended_sense_index: Option<usize>,
    pub recommended_reading: Option<String>,
    pub parsing_warning: Option<String>,
    pub custom_definition_suggestion: Option<String>,
    pub explanation: Option<String>,
    pub english_natural: Option<String>,
    pub english_literal: Option<String>,
    pub kannada_natural: Option<String>,
    pub kannada_literal: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchAiAnalysisResponse {
    pub results: Vec<AiAnalysisResult>,
}

#[derive(Debug, Clone)]
pub struct BatchAnalysisOutcome {
    pub results: Vec<AiAnalysisResult>,
    pub model_used: String,
}

pub struct CardBatchInput<'a> {
    pub card_index: usize,
    pub sentence: &'a str,
    pub target_word: &'a str,
    pub target_reading: &'a str,
    pub candidates: &'a [crate::dict::LookupResult],
    pub series_title: Option<&'a str>,
    pub before_context: &'a [String],
    pub after_context: &'a [String],
}

pub struct GeminiAiService;

fn build_prompt(cards_summary: &str) -> String {
    format!(
        r#"You are an expert Japanese linguist and lexicographer.
Analyze ALL Japanese cards in this batch. Match each target word in its sentence and conversational dialogue context (using the show/episode context and surrounding preceding/following lines when available) against its dictionary candidates:

Cards Batch:
{cards_summary}

For EACH card index:
1. Check if the target word has any tokenizer/segmentation misparse in the sentence. If so, provide a short `parsing_warning`. Otherwise null.
2. Always provide a concise, custom English `custom_definition_suggestion` for the target word's meaning in THIS sentence context. Leverage the surrounding conversation and show theme to resolve ambiguity, figurative usage, and domain nuances. It must be a short gloss, not a sentence translation. For example, for `私のせいですか？`, return exactly `fault; blame; cause of a bad result`.
3. Set `recommended_candidate_index` and `recommended_sense_index` to null when the custom gloss is the best display definition. Use candidate/sense indexes only when the dictionary entry itself is already an ideal contextual definition and no custom gloss is needed.
4. Provide `recommended_reading` as the contextual hiragana reading for the target word in this sentence (e.g. for `先に出た`, return `さき`). If identical or unknown, return null.
5. Provide TWO distinct English translations for the full target sentence in context:
   - `english_natural`: Fluent, natural, idiomatic English translation capturing conversational tone and intent.
   - `english_literal`: Direct, faithful English translation tracking Japanese phrasing, word order, and grammatical nuance closely.

Return ONLY a valid JSON object matching this exact schema:
{{
  "results": [
    {{
      "card_index": number,
      "recommended_candidate_index": number or null,
      "recommended_sense_index": number or null,
      "recommended_reading": string or null,
      "parsing_warning": string or null,
      "custom_definition_suggestion": string or null,
      "explanation": string or null,
      "english_natural": string or null,
      "english_literal": string or null
    }}
  ]
}}"#
    )
}

pub struct UnifiedAiService;

impl UnifiedAiService {
    pub async fn analyze_batch(
        client: &reqwest::Client,
        cfg: &crate::config::AppConfig,
        cards: &[CardBatchInput<'_>],
    ) -> Result<BatchAnalysisOutcome> {
        if cards.is_empty() {
            return Ok(BatchAnalysisOutcome {
                results: Vec::new(),
                model_used: cfg.ai.gemini_model.clone(),
            });
        }

        if let Some(ref api_key) = cfg.ai.gemini_api_key {
            if cfg.ai.has_valid_gemini_key() {
                return GeminiAiService::analyze_batch(
                    client,
                    api_key,
                    &cfg.ai.gemini_model,
                    &cfg.ai.fallback_models,
                    cards,
                )
                .await;
            }
        }

        anyhow::bail!("No AI provider available (Gemini API key not configured or invalid)")
    }
}

fn clean_json_text(raw: &str) -> String {
    let mut s = raw.trim();
    if s.starts_with("```json") {
        s = &s[7..];
    } else if s.starts_with("```") {
        s = &s[3..];
    }
    if s.ends_with("```") {
        s = &s[..s.len() - 3];
    }
    s.trim().to_string()
}

fn format_cards_summary(cards: &[CardBatchInput<'_>]) -> String {
    cards
        .iter()
        .map(|c| {
            let candidates_str = c
                .candidates
                .iter()
                .enumerate()
                .map(|(idx, cand)| {
                    format!(
                        "  Candidate #{}: Expression: {}, Reading: {}\n  Definitions:\n  {}",
                        idx + 1,
                        cand.expression,
                        cand.reading,
                        cand.definition.replace('\n', "\n  ")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");

            let reading_str = if c.target_reading.is_empty() {
                String::new()
            } else {
                format!("\nTarget Reading in Sentence: \"{}\"", c.target_reading)
            };

            let show_str = match c.series_title {
                Some(title) if !title.is_empty() => {
                    format!("Show / Episode: \"{}\"\n", title)
                }
                _ => String::new(),
            };

            let mut dialogue_lines = Vec::new();
            for (b_idx, prev) in c.before_context.iter().enumerate() {
                let rel_num = c.before_context.len() - b_idx;
                dialogue_lines.push(format!("    [Prev -{}]: {}", rel_num, prev));
            }
            dialogue_lines.push(format!("  >>> [TARGET SENTENCE]: {} <<<", c.sentence));
            for (a_idx, next) in c.after_context.iter().enumerate() {
                dialogue_lines.push(format!("    [Next +{}]: {}", a_idx + 1, next));
            }
            let dialogue_str = dialogue_lines.join("\n");

            format!(
                "Card Index #{}:\n{}Dialogue Context:\n{}\nTarget Word: \"{}\"{}\nCandidates:\n{}",
                c.card_index, show_str, dialogue_str, c.target_word, reading_str, candidates_str
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n--------------------\n\n")
}

fn parse_gemini_response(body: serde_json::Value) -> Result<Vec<AiAnalysisResult>> {
    let text = body["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid response structure from Gemini"))?;

    let cleaned = clean_json_text(text);
    let value: serde_json::Value = serde_json::from_str(&cleaned)?;
    let mut parsed: BatchAiAnalysisResponse = serde_json::from_value(value)?;
    for res in &mut parsed.results {
        if let Some(cand_idx) = res.recommended_candidate_index {
            if cand_idx > 0 {
                res.recommended_candidate_index = Some(cand_idx - 1);
            }
        }
        if let Some(sense_idx) = res.recommended_sense_index {
            if sense_idx > 0 {
                res.recommended_sense_index = Some(sense_idx - 1);
            }
        }
    }
    Ok(parsed.results)
}

pub struct GeminiRequestOptions<'a> {
    pub base_url: &'a str,
    pub api_key: &'a str,
    pub model: &'a str,
    pub fallback_models: &'a [String],
    pub retry_delays: &'a [u64],
}

enum AttemptFailure {
    Retryable { reason: String, error: String },
    Fatal(anyhow::Error),
}

/// Builds a deduplicated sequence of Gemini models starting with `primary`.
pub fn build_model_rotation(primary: &str, fallbacks: &[String]) -> Vec<String> {
    let mut models = Vec::new();
    let trimmed_primary = primary.trim();
    if !trimmed_primary.is_empty() {
        models.push(trimmed_primary.to_string());
    }
    for candidate in fallbacks {
        let trimmed = candidate.trim();
        if !trimmed.is_empty() && !models.iter().any(|existing| existing == trimmed) {
            models.push(trimmed.to_string());
        }
    }
    if models.is_empty() {
        models.push("gemini-3.5-flash-lite".to_string());
    }
    models
}

fn build_generate_url(base_url: &str, model: &str, api_key: &str) -> String {
    format!(
        "{}/v1beta/models/{}:generateContent?key={}",
        base_url.trim_end_matches('/'),
        urlencoding::encode(model),
        urlencoding::encode(api_key)
    )
}

async fn send_gemini_attempt(
    client: &reqwest::Client,
    url: &str,
    payload: &serde_json::Value,
    has_fallbacks: bool,
) -> std::result::Result<Vec<AiAnalysisResult>, AttemptFailure> {
    let resp = match client.post(url).json(payload).send().await {
        Ok(r) => r,
        Err(e) => {
            return Err(AttemptFailure::Retryable {
                reason: "Network error".to_string(),
                error: e.to_string(),
            });
        }
    };

    if resp.status().is_success() {
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AttemptFailure::Fatal(e.into()))?;
        return parse_gemini_response(body).map_err(AttemptFailure::Fatal);
    }

    let status = resp.status();
    let err_text = resp.text().await.unwrap_or_default();
    let is_rate_limit = status.as_u16() == 429;
    let is_model_unavailable = status.as_u16() == 404 && has_fallbacks;
    let error = if is_rate_limit {
        "Gemini API rate limit exceeded (429 Too Many Requests)".to_string()
    } else {
        format!("Gemini API error ({status}): {err_text}")
    };

    if !is_rate_limit && !status.is_server_error() && !is_model_unavailable {
        return Err(AttemptFailure::Fatal(anyhow::anyhow!("{error}")));
    }

    Err(AttemptFailure::Retryable {
        reason: format!("{status}"),
        error,
    })
}

async fn wait_for_retry(
    attempt: usize,
    delays: &[u64],
    current_model: &str,
    next_model: &str,
    reason: &str,
) {
    let Some(&delay) = delays.get(attempt - 1) else {
        return;
    };
    eprintln!(
        " ⚠️ Gemini API request failed on {current_model} ({reason}). Retrying with {next_model} in {delay}s (attempt {attempt}/{})...",
        delays.len()
    );
    if delay > 0 {
        tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
    }
}

impl GeminiAiService {
    pub const DEFAULT_RETRY_DELAYS: &'static [u64] = &[1, 2, 3, 4, 5];
    pub const DEFAULT_BASE_URL: &'static str = "https://generativelanguage.googleapis.com";

    pub async fn analyze_batch(
        client: &reqwest::Client,
        api_key: &str,
        model: &str,
        fallback_models: &[String],
        cards: &[CardBatchInput<'_>],
    ) -> Result<BatchAnalysisOutcome> {
        let opts = GeminiRequestOptions {
            base_url: Self::DEFAULT_BASE_URL,
            api_key,
            model,
            fallback_models,
            retry_delays: Self::DEFAULT_RETRY_DELAYS,
        };
        Self::analyze_batch_internal(client, &opts, cards).await
    }

    pub async fn analyze_batch_internal(
        client: &reqwest::Client,
        opts: &GeminiRequestOptions<'_>,
        cards: &[CardBatchInput<'_>],
    ) -> Result<BatchAnalysisOutcome> {
        if cards.is_empty() {
            return Ok(BatchAnalysisOutcome {
                results: Vec::new(),
                model_used: opts.model.to_string(),
            });
        }

        let models = build_model_rotation(opts.model, opts.fallback_models);
        let cards_summary = format_cards_summary(cards);
        let prompt = build_prompt(&cards_summary);

        let payload = serde_json::json!({
            "contents": [{
                "parts": [{
                    "text": prompt
                }]
            }],
            "generationConfig": {
                "response_mime_type": "application/json"
            }
        });

        let total_attempts = opts.retry_delays.len() + 1;
        let mut last_error = String::new();

        for attempt in 1..=total_attempts {
            let current_model = &models[(attempt - 1) % models.len()];
            let url = build_generate_url(opts.base_url, current_model, opts.api_key);

            let (reason, error) =
                match send_gemini_attempt(client, &url, &payload, models.len() > 1).await {
                    Ok(results) => {
                        return Ok(BatchAnalysisOutcome {
                            results,
                            model_used: current_model.clone(),
                        })
                    }
                    Err(AttemptFailure::Fatal(err)) => return Err(err),
                    Err(AttemptFailure::Retryable { reason, error }) => (reason, error),
                };

            last_error = error;
            let next_model = &models[attempt % models.len()];
            wait_for_retry(
                attempt,
                opts.retry_delays,
                current_model,
                next_model,
                &reason,
            )
            .await;
        }

        anyhow::bail!(last_error)
    }
}

#[cfg(test)]
mod tests;
