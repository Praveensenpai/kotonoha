use std::time::Duration;

use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};

use crate::config::AppConfig;
use crate::db::{Database, MinedCard};
use crate::nlp::JapaneseTokenizer;

use super::client::{
    add_note_params, anki_connected, anki_request, find_existing_anki_note, upload_anki_media,
};
use super::formatter::{
    format_definition_for_anki, format_sentence_translation_for_anki, pitch_pattern,
    sentence_with_furigana,
};
pub(super) use super::sync_types::{SyncOutcome, SyncProgress, SyncStats};

const REQUIRED_FIELDS: [&str; 14] = [
    "SentKanji",
    "SentFurigana",
    "SentEng",
    "SentAudio",
    "VocabKanji",
    "VocabFurigana",
    "VocabPitchPattern",
    "VocabPitchNum",
    "VocabDef",
    "VocabAudio",
    "Image",
    "Notes",
    "MakeProductionCard",
    "Focus",
];
const TICK_INTERVAL: Duration = Duration::from_millis(80);
const STARTUP_TEMPLATE: &str = " {spinner:.cyan} {msg}";
const SYNC_BAR_TEMPLATE: &str =
    " {spinner:.cyan} Syncing to Anki [{bar:24.green/blue}] {pos}/{len} ({percent}%)  {wide_msg}";

struct SyncRuntime<'a> {
    client: &'a reqwest::Client,
    cfg: &'a AppConfig,
    db: &'a Database,
    tokenizer: &'a JapaneseTokenizer,
    pb: &'a ProgressBar,
    on_progress: &'a (dyn Fn(SyncProgress) + Send + Sync),
    total: usize,
    done: std::sync::atomic::AtomicUsize,
}

impl SyncRuntime<'_> {
    async fn update_english(&self, note_id: i64, sent_eng: &str) -> Result<bool> {
        if sent_eng.is_empty() {
            return Ok(false);
        }
        let _ = anki_request(
            self.client,
            &self.cfg.anki.connect_url,
            "updateNoteFields",
            serde_json::json!({
                "note": {
                    "id": note_id,
                    "fields": { "SentEng": sent_eng }
                }
            }),
        )
        .await?;
        Ok(true)
    }
}

pub async fn sync_to_anki(cfg: &AppConfig, db: &Database) -> Result<()> {
    sync_to_anki_with_progress(cfg, db, |_| {})
        .await
        .map(|_| ())
}

pub async fn sync_to_anki_with_progress(
    cfg: &AppConfig,
    db: &Database,
    on_progress: impl Fn(SyncProgress) + Send + Sync,
) -> Result<SyncStats> {
    let spinner = startup_spinner("Checking AnkiConnect...");
    on_progress(SyncProgress::stage(format!(
        "Checking AnkiConnect at {}...",
        cfg.anki.connect_url
    )));
    let client = reqwest::Client::new();
    if !anki_connected(&client, &cfg.anki.connect_url).await {
        spinner.finish_and_clear();
        anyhow::bail!(
            "Anki is not connected. Please open Anki and make sure AnkiConnect is installed."
        );
    }

    on_progress(SyncProgress::stage("Checking pending mined cards..."));
    let pending_cards = match db.get_cards_pending_anki_sync().await {
        Ok(cards) => cards,
        Err(error) => {
            spinner.finish_and_clear();
            return Err(error);
        }
    };
    if pending_cards.is_empty() {
        let has_cards = match db.has_mined_cards().await {
            Ok(has_cards) => has_cards,
            Err(error) => {
                spinner.finish_and_clear();
                return Err(error);
            }
        };
        spinner.finish_and_clear();
        if has_cards {
            println!(" ✔ Anki Sync Complete! (All cards already synced)");
        } else {
            println!(" ✔ No locally mined cards in database.");
        }
        return Ok(SyncStats::default());
    }

    let total = pending_cards.len();
    spinner.set_message("Preparing deck & dictionary...");
    on_progress(SyncProgress::stage(format!(
        "Preparing deck \"{}\" and tokenizer for {total} card(s)...",
        cfg.anki.deck_name
    )));
    let prepared = prepare_sync(cfg).await;
    spinner.finish_and_clear();
    let (client, tokenizer) = prepared?;

    let pb = sync_progress_bar(total as u64);
    let runtime = SyncRuntime {
        client: &client,
        cfg,
        db,
        tokenizer: &tokenizer,
        pb: &pb,
        on_progress: &on_progress,
        total,
        done: std::sync::atomic::AtomicUsize::new(0),
    };
    let result = process_cards(&runtime, pending_cards).await;
    pb.finish_and_clear();
    let stats = result?;

    println!(" ✔ Anki Sync Complete! ({})", stats.summary());
    Ok(stats)
}

async fn prepare_sync(cfg: &AppConfig) -> Result<(reqwest::Client, JapaneseTokenizer)> {
    let client = reqwest::Client::new();
    let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
    setup_anki_session(&client, cfg).await?;
    Ok((client, tokenizer))
}

async fn setup_anki_session(client: &reqwest::Client, cfg: &AppConfig) -> Result<()> {
    anki_request(
        client,
        &cfg.anki.connect_url,
        "version",
        serde_json::json!({}),
    )
    .await?;
    anki_request(
        client,
        &cfg.anki.connect_url,
        "createDeck",
        serde_json::json!({"deck": cfg.anki.deck_name}),
    )
    .await?;
    let fields = anki_request(
        client,
        &cfg.anki.connect_url,
        "modelFieldNames",
        serde_json::json!({"modelName": cfg.anki.model_name}),
    )
    .await?;
    validate_model_fields(&fields, &cfg.anki.model_name)
}

pub(crate) fn validate_model_fields(fields: &serde_json::Value, model_name: &str) -> Result<()> {
    let available_fields = fields.as_array().ok_or_else(|| {
        anyhow::anyhow!("AnkiConnect returned invalid fields for note type: {model_name}")
    })?;
    let has_missing_field = REQUIRED_FIELDS.iter().any(|field| {
        !available_fields
            .iter()
            .any(|value| value.as_str() == Some(*field))
    });
    if has_missing_field {
        anyhow::bail!(
            "Anki note type '{}' does not have the required Japanese sentences+ fields",
            model_name
        );
    }
    Ok(())
}

async fn process_cards(
    runtime: &SyncRuntime<'_>,
    cards: Vec<(MinedCard, Option<i64>)>,
) -> Result<SyncStats> {
    let mut stats = SyncStats::default();
    for (idx, (card, existing_anki_id)) in cards.into_iter().enumerate() {
        let current = idx + 1;
        runtime.pb.set_message(format!("{} ...", card.target_word));
        (runtime.on_progress)(SyncProgress::card(
            idx,
            runtime.total,
            format!("Syncing {current}/{} · {}", runtime.total, card.target_word),
        ));
        let outcome = sync_card(runtime, &card, existing_anki_id).await?;
        stats.record(outcome);
        runtime
            .done
            .store(current, std::sync::atomic::Ordering::Relaxed);
        runtime
            .pb
            .set_message(format!("{}  {}", card.target_word, outcome.label()));
        runtime.pb.inc(1);
        (runtime.on_progress)(SyncProgress::card(
            current,
            runtime.total,
            format!(
                "Synced {current}/{} · {} ({})",
                runtime.total,
                card.target_word,
                outcome.label()
            ),
        ));
    }
    Ok(stats)
}

async fn sync_card(
    runtime: &SyncRuntime<'_>,
    card: &MinedCard,
    existing_anki_id: Option<i64>,
) -> Result<SyncOutcome> {
    let sent_eng = format_sentence_translation_for_anki(
        card.english_natural.as_deref(),
        card.english_literal.as_deref(),
    );
    if let Some(note_id) = existing_anki_id {
        let changed = runtime.update_english(note_id, &sent_eng).await?;
        runtime.db.mark_mined_card_synced(card.id, note_id).await?;
        return Ok(if changed {
            SyncOutcome::Updated
        } else {
            SyncOutcome::Unchanged
        });
    }
    sync_unsynced_card(runtime, card, &sent_eng).await
}

async fn sync_unsynced_card(
    runtime: &SyncRuntime<'_>,
    card: &MinedCard,
    sent_eng: &str,
) -> Result<SyncOutcome> {
    let existing_note = find_existing_anki_note(
        runtime.client,
        &runtime.cfg.anki.connect_url,
        &runtime.cfg.anki.model_name,
        &card.sentence,
        Some(&card.target_word),
    )
    .await?;
    if let Some(note_id) = existing_note {
        runtime.update_english(note_id, sent_eng).await?;
        runtime.db.mark_mined_card_synced(card.id, note_id).await?;
        return Ok(SyncOutcome::Linked);
    }
    let note_id = add_anki_note(runtime, card, sent_eng).await?;
    runtime.db.mark_mined_card_synced(card.id, note_id).await?;
    Ok(SyncOutcome::Added)
}

async fn add_anki_note(runtime: &SyncRuntime<'_>, card: &MinedCard, sent_eng: &str) -> Result<i64> {
    let fields = build_note_fields(runtime, card, sent_eng).await?;
    let result = anki_request(
        runtime.client,
        &runtime.cfg.anki.connect_url,
        "addNote",
        add_note_params(
            &runtime.cfg.anki.deck_name,
            &runtime.cfg.anki.model_name,
            fields,
        ),
    )
    .await;
    match result {
        Ok(value) => value
            .as_i64()
            .ok_or_else(|| anyhow::anyhow!("AnkiConnect did not return a note ID")),
        Err(error) if error.to_string().to_ascii_lowercase().contains("duplicate") => {
            find_existing_anki_note(
                runtime.client,
                &runtime.cfg.anki.connect_url,
                &runtime.cfg.anki.model_name,
                &card.sentence,
                Some(&card.target_word),
            )
            .await?
            .ok_or(error)
        }
        Err(error) => Err(error),
    }
}

async fn build_note_fields(
    runtime: &SyncRuntime<'_>,
    card: &MinedCard,
    sent_eng: &str,
) -> Result<serde_json::Value> {
    let sentence_furigana =
        sentence_with_furigana(runtime.tokenizer, &card.sentence, &card.target_word);
    let (pitch, pitch_number) = pitch_pattern(&card.reading, &card.pitch_accent);
    let audio = upload_card_media(runtime, card, card.audio_path.as_deref(), "opus").await?;
    let image = upload_card_media(runtime, card, card.image_path.as_deref(), "jpg").await?;
    let sentence_audio = audio.map(|f| format!("[sound:{f}]")).unwrap_or_default();
    let image = image
        .map(|f| format!("<img src=\"{f}\">"))
        .unwrap_or_default();
    Ok(serde_json::json!({
        "SentKanji": &card.sentence, "SentFurigana": sentence_furigana,
        "SentEng": sent_eng, "SentAudio": sentence_audio,
        "VocabKanji": &card.target_word, "VocabFurigana": &card.reading,
        "VocabPitchPattern": pitch, "VocabPitchNum": pitch_number,
        "VocabDef": format_definition_for_anki(&card.definition),
        "VocabAudio": "", "Image": image,
        "Notes": card.notes.as_deref().unwrap_or(""),
        "MakeProductionCard": "", "Focus": ""
    }))
}

async fn upload_card_media(
    runtime: &SyncRuntime<'_>,
    card: &MinedCard,
    path: Option<&str>,
    extension: &str,
) -> Result<Option<String>> {
    let Some(path) = path else {
        return Ok(None);
    };
    let kind = if extension == "opus" {
        "audio"
    } else {
        "image"
    };
    let done = runtime.done.load(std::sync::atomic::Ordering::Relaxed);
    (runtime.on_progress)(SyncProgress::card(
        done,
        runtime.total,
        format!(
            "Syncing {}/{}: uploading {kind} for {}...",
            (done + 1).min(runtime.total),
            runtime.total,
            card.target_word
        ),
    ));
    runtime
        .pb
        .set_message(format!("{}  uploading {kind}...", card.target_word));
    upload_anki_media(
        runtime.client,
        &runtime.cfg.anki.connect_url,
        card.id,
        path,
        extension,
    )
    .await
}

fn startup_spinner(message: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    if let Ok(style) = ProgressStyle::default_spinner().template(STARTUP_TEMPLATE) {
        pb.set_style(style);
    }
    pb.set_message(message.to_string());
    pb.enable_steady_tick(TICK_INTERVAL);
    pb
}

fn sync_progress_bar(total: u64) -> ProgressBar {
    let pb = ProgressBar::new(total);
    if let Ok(style) = ProgressStyle::default_bar().template(SYNC_BAR_TEMPLATE) {
        pb.set_style(style.progress_chars("█▓▒░"));
    }
    pb.enable_steady_tick(TICK_INTERVAL);
    pb
}
