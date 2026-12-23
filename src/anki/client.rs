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

pub async fn anki_connected(url: &str) -> bool {
    let body = serde_json::json!({"action": "version", "version": 6});
    let Ok(resp) = reqwest::Client::new()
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

pub async fn find_existing_anki_note(
    client: &reqwest::Client,
    url: &str,
    model_name: &str,
    sentence: &str,
    target_word: Option<&str>,
) -> Result<Option<i64>> {
    let query = if let Some(target) = target_word {
        format!(
            "SentKanji:\"{}\" VocabKanji:\"{}\"",
            anki_search_text(sentence),
            anki_search_text(target)
        )
    } else {
        format!("SentKanji:\"{}\"", anki_search_text(sentence))
    };
    let note_ids = anki_request(
        client,
        url,
        "findNotes",
        serde_json::json!({"query": query}),
    )
    .await?;
    let Some(note_ids) = note_ids.as_array() else {
        return Ok(None);
    };
    if note_ids.is_empty() {
        return Ok(None);
    }

    let note_ids: Vec<i64> = note_ids
        .iter()
        .filter_map(serde_json::Value::as_i64)
        .collect();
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
    let Some(notes) = notes.as_array() else {
        return Ok(None);
    };

    Ok(notes.iter().find_map(|note| {
        if note.get("modelName").and_then(serde_json::Value::as_str) != Some(model_name) {
            return None;
        }
        let sent_matches = note
            .get("fields")
            .and_then(|fields| fields.get("SentKanji"))
            .and_then(|field| field.get("value"))
            .and_then(serde_json::Value::as_str)
            == Some(sentence);
        let vocab_matches = if let Some(target) = target_word {
            note.get("fields")
                .and_then(|fields| fields.get("VocabKanji"))
                .and_then(|field| field.get("value"))
                .and_then(serde_json::Value::as_str)
                == Some(target)
        } else {
            true
        };
        (sent_matches && vocab_matches)
            .then(|| note.get("noteId").and_then(serde_json::Value::as_i64))
            .flatten()
    }))
}
