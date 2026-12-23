use std::path::Path;

use super::anilist::{extract_name_entries, MediaNode, NameEntry};
use super::builder::{compile_user_dict, format_user_dict_csv};
use super::romaji::romaji_to_kata;
use super::{extract_show_query, show_dict_cache_path};
use crate::nlp::JapaneseTokenizer;

fn kon_fixture_entries() -> Vec<NameEntry> {
    let json = r#"{
      "title": { "romaji": "K-ON!!", "native": "けいおん!!" },
      "characters": {
        "edges": [
          { "node": { "name": { "native": "平沢唯", "first": "Yui", "last": "Hirasawa", "alternative": ["ゆい"] } } },
          { "node": { "name": { "native": "真鍋和", "first": "Nodoka", "last": "Manabe", "alternative": [] } } },
          { "node": { "name": { "native": "平沢憂", "first": "Ui", "last": "Hirasawa", "alternative": ["うい"] } } },
          { "node": { "name": { "native": "田井中律", "first": "Ritsu", "last": "Tainaka", "alternative": ["Ricchan"] } } },
          { "node": { "name": { "native": "琴吹紬", "first": "Tsumugi", "last": "Kotobuki", "alternative": ["Mugi (むぎ)"] } } },
          { "node": { "name": { "native": "中野梓", "first": "Azusa", "last": "Nakano", "alternative": ["Azu-nyan"] } } },
          { "node": { "name": { "native": "山中さわ子", "first": "Sawako", "last": "Yamanaka", "alternative": ["Sawa-chan"] } } },
          { "node": { "name": { "native": "唯・憂の母", "first": null, "last": null, "alternative": [] } } }
        ]
      }
    }"#;
    let media: MediaNode = serde_json::from_str(json).expect("valid fixture");
    extract_name_entries(&media)
}

#[test]
fn converts_romaji_names_to_katakana() {
    assert_eq!(romaji_to_kata("Yui").as_deref(), Some("ユイ"));
    assert_eq!(romaji_to_kata("Nodoka").as_deref(), Some("ノドカ"));
    assert_eq!(romaji_to_kata("Ui").as_deref(), Some("ウイ"));
    assert_eq!(romaji_to_kata("Azusa").as_deref(), Some("アズサ"));
    assert_eq!(romaji_to_kata("Ritsu").as_deref(), Some("リツ"));
    assert_eq!(romaji_to_kata("Ricchan").as_deref(), Some("リッチャン"));
    assert_eq!(romaji_to_kata("Azu-nyan").as_deref(), Some("アズニャン"));
    assert_eq!(romaji_to_kata("Sawa-chan").as_deref(), Some("サワチャン"));
    assert_eq!(romaji_to_kata("Tainaka").as_deref(), Some("タイナカ"));
    assert_eq!(romaji_to_kata("Kotobuki").as_deref(), Some("コトブキ"));
}

#[test]
fn extracts_show_query_from_episode_paths() {
    let p = Path::new("/videos/K-ON!! - E14 [Japanese] [1080p].mkv");
    assert_eq!(extract_show_query(p).as_deref(), Some("K-ON!!"));
    let p2 = Path::new("/videos/[SubsPlease] Sousou no Frieren - 08 (1080p).mkv");
    assert_eq!(extract_show_query(p2).as_deref(), Some("Sousou no Frieren"));
}

#[test]
fn builds_stable_cache_path() {
    let p1 = show_dict_cache_path(Path::new("/tmp/sudachi"), "K-ON!!");
    let p2 = show_dict_cache_path(Path::new("/tmp/sudachi"), "k-on!!");
    assert_eq!(p1, p2);
    assert!(p1.to_string_lossy().contains("shows/k-on-"));
    assert!(p1.to_string_lossy().ends_with(".dic"));
}

#[test]
fn extracts_name_entries_and_formats_csv() {
    let entries = kon_fixture_entries();
    assert!(entries
        .iter()
        .any(|e| e.surface == "唯" && e.reading_kata == "ユイ"));
    assert!(entries
        .iter()
        .any(|e| e.surface == "和" && e.reading_kata == "ノドカ"));
    assert!(entries
        .iter()
        .any(|e| e.surface == "憂" && e.reading_kata == "ウイ"));
    assert!(entries
        .iter()
        .any(|e| e.surface == "梓" && e.reading_kata == "アズサ"));
    assert!(entries
        .iter()
        .any(|e| e.surface == "りっちゃん" && e.reading_kata == "リッチャン"));
    assert!(entries
        .iter()
        .any(|e| e.surface == "あずにゃん" && e.reading_kata == "アズニャン"));
    assert!(entries
        .iter()
        .any(|e| e.surface == "さわちゃん" && e.reading_kata == "サワチャン"));
    assert!(entries
        .iter()
        .any(|e| e.surface == "ムギ" && e.reading_kata == "ムギ"));
    assert!(!entries.iter().any(|e| e.surface.contains('・')));

    let csv = format_user_dict_csv(&entries, (4786, 4786), (4785, 4785));
    assert!(csv.contains("唯,4786,4786,5000,唯,名詞,固有名詞,人名,名"));
}

#[test]
fn compiles_and_loads_working_user_dict() {
    let entries = kon_fixture_entries();
    let tmp_dic = std::env::temp_dir().join(format!("kotonoha-ud-test-{}.dic", std::process::id()));
    let sys_dict = JapaneseTokenizer::load_system_dictionary(None).expect("load system dict");
    compile_user_dict(sys_dict, &entries, &tmp_dic).expect("compile user dict");

    let tok = JapaneseTokenizer::new_without_normalizer_for_show(Some(&tmp_dic))
        .expect("tokenizer with user dict");
    let tokens = tok
        .tokenize_raw("唯も和と勉強って言ってたしな...")
        .expect("tokenize");
    let yui = tokens.iter().find(|t| t.surface == "唯").expect("唯");
    assert_eq!(yui.reading, "ゆい");
    assert!(yui.is_proper_noun);
    let nodoka = tokens.iter().find(|t| t.surface == "和").expect("和");
    assert_eq!(nodoka.reading, "のどか");
    assert!(nodoka.is_proper_noun);

    let ritsu_toks = tok.tokenize_raw("りっちゃん すごい!").expect("tokenize");
    assert!(ritsu_toks
        .iter()
        .any(|t| t.surface == "りっちゃん" && t.is_proper_noun));

    let azu_toks = tok.tokenize_raw("あずにゃんは ホントに").expect("tokenize");
    assert!(azu_toks
        .iter()
        .any(|t| t.surface == "あずにゃん" && t.is_proper_noun));

    let _ = std::fs::remove_file(&tmp_dic);
}
