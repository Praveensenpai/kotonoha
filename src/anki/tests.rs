use super::client::*;
use super::formatter::*;
use super::sync::{validate_model_fields, SyncOutcome, SyncStats};

#[tokio::test]
async fn test_anki_not_connected_error() {
    let client = reqwest::Client::new();
    let err = anki_request(
        &client,
        "http://127.0.0.1:18765",
        "version",
        serde_json::json!({}),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("Anki is not connected"));
    assert!(err
        .to_string()
        .contains("Please open Anki and make sure AnkiConnect is installed"));
}

#[test]
fn test_format_definition_for_anki() {
    let raw = "1. [Pre-noun adjectival (rentaishi)] such, that sort of, that kind of, like that\n│                 2. [Vocab] no way!, never!";
    assert_eq!(
        format_definition_for_anki(raw),
        "such, that sort of, that kind of, like that"
    );

    let raw2 = "1. [Noun] I, me (a neutral pronoun)\n│                 2. [Noun] some other sense";
    assert_eq!(
        format_definition_for_anki(raw2),
        "I, me (a neutral pronoun)"
    );

    let raw3 = "1. [Godan verb with 'ru' ending] to do, to undertake, to perform, to play (a game)\n│                 2. [Godan verb with 'ru' ending] to send";
    assert_eq!(
        format_definition_for_anki(raw3),
        "to do, to undertake, to perform, to play (a game)"
    );
}

#[test]
fn test_anki_search_text_escapes_query_delimiters() {
    assert_eq!(anki_search_text(r#"a\"b"#), r#"a\\\"b"#);
}

#[test]
fn test_sentence_with_furigana_highlights_full_predicate() {
    let tokenizer = crate::nlp::JapaneseTokenizer::new().unwrap();

    let res = sentence_with_furigana(&tokenizer, "私はご飯を食べたい", "食べる");
    assert!(res.contains("<b><ruby>食べ<rt>たべ</rt></ruby>たい</b>"));

    let res2 = sentence_with_furigana(&tokenizer, "本を読んだ", "読む");
    assert!(res2.contains("<b><ruby>読ん<rt>よん</rt></ruby>だ</b>"));

    let res3 = sentence_with_furigana(&tokenizer, "映画を見ていたよ", "見る");
    assert!(res3.contains("<b><ruby>見<rt>み</rt></ruby>て</b>いたよ"));

    let res4 = sentence_with_furigana(&tokenizer, "学校に行く", "学校");
    assert_eq!(
        res4,
        "<b><ruby>学校<rt>がっこう</rt></ruby></b>に<ruby>行く<rt>いく</rt></ruby>"
    );
}

#[test]
fn test_format_sentence_translation_for_anki() {
    // Both present and different
    let dual = format_sentence_translation_for_anki(
        Some("Let's do it too, senpai."),
        Some("Senpai too, let's do it."),
    );
    assert_eq!(
        dual,
        "<div>Let&#39;s do it too, senpai.</div><div style=\"margin-top: 4px; font-size: 0.88em; opacity: 0.8;\">(Literal: Senpai too, let&#39;s do it.)</div>"
    );

    // Identical translations: collapse to single
    let identical =
        format_sentence_translation_for_anki(Some("Good morning."), Some("Good morning."));
    assert_eq!(identical, "Good morning.");

    // Only natural present
    let only_nat = format_sentence_translation_for_anki(Some("Let's go."), None);
    assert_eq!(only_nat, "Let&#39;s go.");

    // None present
    let none = format_sentence_translation_for_anki(None, None);
    assert_eq!(none, "");
}

#[test]
fn test_sync_outcome_labels() {
    assert_eq!(SyncOutcome::Added.label(), "+ added");
    assert_eq!(SyncOutcome::Updated.label(), "↻ updated");
    assert_eq!(SyncOutcome::Linked.label(), "= linked");
    assert_eq!(SyncOutcome::Unchanged.label(), "= unchanged");
}

#[test]
fn test_sync_stats_summary_counts_outcomes() {
    let mut stats = SyncStats::default();
    assert_eq!(stats.summary(), "All cards already synced");

    stats.record(SyncOutcome::Added);
    stats.record(SyncOutcome::Added);
    stats.record(SyncOutcome::Linked);
    stats.record(SyncOutcome::Updated);
    stats.record(SyncOutcome::Unchanged);
    assert_eq!(stats.summary(), "2 added, 1 linked, 1 updated, 1 unchanged");
}

#[test]
fn test_is_valid_anki_version_response() {
    assert!(is_valid_anki_version_response(&serde_json::json!({
        "result": 6,
        "error": null
    })));
    assert!(!is_valid_anki_version_response(&serde_json::json!({
        "result": null,
        "error": "unsupported"
    })));
    assert!(!is_valid_anki_version_response(&serde_json::json!({
        "status": "ok"
    })));
}

#[test]
fn test_validate_model_fields_checks_required_fields() {
    let required = serde_json::json!([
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
        "Focus"
    ]);
    assert!(validate_model_fields(&required, "Japanese sentences+").is_ok());

    let missing = serde_json::json!(["SentKanji", "SentFurigana"]);
    let error = validate_model_fields(&missing, "Japanese sentences+").unwrap_err();
    assert!(error
        .to_string()
        .contains("does not have the required Japanese sentences+ fields"));

    let invalid = serde_json::json!({"not": "a list"});
    let error = validate_model_fields(&invalid, "My Model").unwrap_err();
    assert!(error
        .to_string()
        .contains("invalid fields for note type: My Model"));
}

#[test]
fn test_add_note_params_enables_allow_duplicate() {
    let fields = serde_json::json!({
        "SentKanji": "本日は私たちの卒業式のために",
        "VocabKanji": "集まる"
    });
    let params = add_note_params("日本語::Mining", "Japanese sentences+", fields.clone());
    assert_eq!(params["note"]["deckName"], "日本語::Mining");
    assert_eq!(params["note"]["modelName"], "Japanese sentences+");
    assert_eq!(params["note"]["fields"], fields);
    assert_eq!(params["note"]["options"]["allowDuplicate"], true);
    assert_eq!(
        params["note"]["tags"],
        serde_json::json!(["jp1k", "kotonoha", "mined"])
    );
}
