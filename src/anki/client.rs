use anyhow::Result;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use std::path::Path;

use super::formatter::anki_search_text;

pub(super) fn is_valid_anki_version_response(body: &serde_json::Value) -> bool {
    let has_error = body.get("error").is_some_and(|value| !value.is_null());
    !has_error
        && body
            .get("result")
            .is_some_and(|value| value.as_i64().is_some())
}

pub async fn anki_connected(client: &reqwest::Client, url: &str) -> bool {
    let body = serde_json::json!({"action": "version", "version": 6});
    let Ok(resp) = client
        .post(url)
        .json(&body)
        .timeout(std::time::Duration::from_secs(2))
        .send()
        .await
    else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    resp.json::<serde_json::Value>()
        .await
        .is_ok_and(|json| is_valid_anki_version_response(&json))
}

pub(super) fn add_note_params(
    deck_name: &str,
    model_name: &str,
    fields: serde_json::Value,
) -> serde_json::Value {
    // Allow duplicate first field (SentKanji) because distinct target words can
    // share the same sentence; find_existing_anki_note guards exact (sentence, word) pairs.
    serde_json::json!({
        "note": {
            "deckName": deck_name,
            "modelName": model_name,
            "fields": fields,
            "options": { "allowDuplicate": true },
            "tags": ["jp1k", "kotonoha", "mined"]
        }
    })
}

pub async fn anki_request(
    client: &reqwest::Client,
    url: &str,
    action: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let response = match client
        .post(url)
        .json(&serde_json::json!({"action": action, "version": 6, "params": params}))
        .send()
        .await
    {
        Ok(res) => res,
        Err(e) if e.is_connect() => {
            anyhow::bail!(
                "Anki is not connected. Please open Anki and make sure AnkiConnect is installed."
            );
        }
        Err(e) => return Err(e.into()),
    };

    let response = response.error_for_status()?;
    let body: serde_json::Value = response.json().await?;
    if let Some(error) = body.get("error").and_then(|value| value.as_str()) {
        anyhow::bail!("AnkiConnect error: {error}");
    }
    Ok(body
        .get("result")
        .cloned()
        .unwrap_or(serde_json::Value::Null))
}

pub async fn upload_anki_media(
    client: &reqwest::Client,
    url: &str,
    card_id: i64,
    path: &str,
    extension: &str,
) -> Result<Option<String>> {
    let path = Path::new(path);
    if !path.is_file() {
        return Ok(None);
    }
    let filename = format!("kotonoha-{card_id}.{extension}");
    let data = BASE64.encode(std::fs::read(path)?);
    anki_request(
        client,
        url,
        "storeMediaFile",
        serde_json::json!({"filename": filename, "data": data}),
    )
    .await?;
    Ok(Some(filename))
}

fn note_matches(
    note: &serde_json::Value,
    model_name: &str,
    sentence: &str,
    target_word: Option<&str>,
) -> Option<i64> {
    if note.get("modelName").and_then(serde_json::Value::as_str) != Some(model_name) {
        return None;
    }
    let fields = note.get("fields")?;
    let field_val = |name: &str| {
        fields
            .get(name)
            .and_then(|f| f.get("value"))
            .and_then(serde_json::Value::as_str)
    };
    if field_val("SentKanji") != Some(sentence) {
        return None;
    }
    if target_word.is_some_and(|target| field_val("VocabKanji") != Some(target)) {
        return None;
    }
    note.get("noteId").and_then(serde_json::Value::as_i64)
}

pub async fn find_existing_anki_note(
    client: &reqwest::Client,
    url: &str,
    model_name: &str,
    sentence: &str,
    target_word: Option<&str>,
) -> Result<Option<i64>> {
    let query = match target_word {
        Some(target) => format!(
            "SentKanji:\"{}\" VocabKanji:\"{}\"",
            anki_search_text(sentence),
            anki_search_text(target)
        ),
        None => format!("SentKanji:\"{}\"", anki_search_text(sentence)),
    };
    let note_ids = anki_request(
        client,
        url,
        "findNotes",
        serde_json::json!({"query": query}),
    )
    .await?;
    let Some(ids) = note_ids.as_array() else {
        return Ok(None);
    };
    let note_ids: Vec<i64> = ids.iter().filter_map(serde_json::Value::as_i64).collect();
    if note_ids.is_empty() {
        return Ok(None);
    }
    let notes = anki_request(
        client,
        url,
        "notesInfo",
        serde_json::json!({"notes": note_ids}),
    )
    .await?;
    Ok(notes.as_array().and_then(|items| {
        items
            .iter()
            .find_map(|note| note_matches(note, model_name, sentence, target_word))
    }))
}
