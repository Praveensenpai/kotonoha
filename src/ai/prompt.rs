use super::CardBatchInput;

pub(super) fn build_prompt(cards_summary: &str) -> String {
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

pub(super) fn clean_json_text(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(end_think) = s.find("</think>") {
        s = s[end_think + "</think>".len()..].trim();
    }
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

const GROQ_MAX_CANDIDATES: usize = 3;
const CLOUDFLARE_MAX_CANDIDATES: usize = 4;

pub(super) fn build_cloudflare_payload(
    model: &str,
    cards: &[CardBatchInput<'_>],
) -> serde_json::Value {
    let cards_summary = format_cards_summary_compact(cards, CLOUDFLARE_MAX_CANDIDATES);
    let prompt = build_prompt(&cards_summary);
    let mut payload = serde_json::json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": "You are an expert Japanese linguist and lexicographer. Return ONLY a valid JSON object."
            },
            {
                "role": "user",
                "content": prompt
            }
        ],
        "temperature": 0.2,
        "max_tokens": 4096,
        "response_format": { "type": "json_object" }
    });
    if model.to_ascii_lowercase().contains("qwen3") {
        payload["chat_template_kwargs"] = serde_json::json!({ "enable_thinking": false });
    }
    payload
}

pub(super) fn build_groq_payload(model: &str, cards: &[CardBatchInput<'_>]) -> serde_json::Value {
    let cards_summary = format_cards_summary_compact(cards, GROQ_MAX_CANDIDATES);
    let prompt = build_prompt(&cards_summary);
    let max_completion_tokens = (cards.len() * 140).clamp(250, 900);
    let mut payload = serde_json::json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": "You are an expert Japanese linguist and lexicographer. Return ONLY a valid JSON object."
            },
            {
                "role": "user",
                "content": prompt
            }
        ],
        "temperature": 0.2,
        "max_completion_tokens": max_completion_tokens,
        "response_format": { "type": "json_object" }
    });
    if model.to_ascii_lowercase().contains("qwen3") {
        payload["reasoning_effort"] = serde_json::json!("none");
    }
    payload
}

pub(super) fn build_gemini_payload(cards: &[CardBatchInput<'_>]) -> serde_json::Value {
    let cards_summary = format_cards_summary(cards);
    let prompt = build_prompt(&cards_summary);
    serde_json::json!({
        "contents": [{
            "parts": [{
                "text": prompt
            }]
        }],
        "generationConfig": {
            "response_mime_type": "application/json"
        }
    })
}

fn format_cards_summary(cards: &[CardBatchInput<'_>]) -> String {
    cards
        .iter()
        .map(format_single_card)
        .collect::<Vec<_>>()
        .join("\n\n--------------------\n\n")
}

fn format_cards_summary_compact(cards: &[CardBatchInput<'_>], max_candidates: usize) -> String {
    cards
        .iter()
        .map(|c| format_single_card_compact(c, max_candidates))
        .collect::<Vec<_>>()
        .join("\n---\n")
}

fn format_single_card_compact(c: &CardBatchInput<'_>, max_candidates: usize) -> String {
    let candidates_str = c
        .candidates
        .iter()
        .take(max_candidates)
        .enumerate()
        .map(|(idx, cand)| {
            format!(
                "  C{}: {} [{}]: {}",
                idx + 1,
                cand.expression,
                cand.reading,
                cand.definition.replace('\n', " | ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let reading_str = if c.target_reading.is_empty() {
        String::new()
    } else {
        format!(" ({})", c.target_reading)
    };
    let show_str = c
        .series_title
        .filter(|t| !t.is_empty())
        .map(|t| format!("Show: \"{t}\"\n"))
        .unwrap_or_default();

    let mut dialogue = Vec::new();
    for (idx, prev) in c.before_context.iter().enumerate() {
        dialogue.push(format!("Prev-{}: {prev}", c.before_context.len() - idx));
    }
    dialogue.push(format!("Target: {}", c.sentence));
    for (idx, next) in c.after_context.iter().enumerate() {
        dialogue.push(format!("Next+{}: {next}", idx + 1));
    }

    format!(
        "Card #{idx}\n{show_str}{ctx}\nWord: \"{word}\"{reading_str}\n{candidates_str}",
        idx = c.card_index,
        ctx = dialogue.join("\n"),
        word = c.target_word
    )
}

fn format_single_card(c: &CardBatchInput<'_>) -> String {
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
        Some(title) if !title.is_empty() => format!("Show / Episode: \"{}\"\n", title),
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
}
