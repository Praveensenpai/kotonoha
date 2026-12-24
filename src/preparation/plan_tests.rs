use super::*;
use crate::srt::SubtitleSentence;
use serde_json::json;

fn cue(text: &str) -> SubtitleSentence {
    SubtitleSentence {
        index: 1,
        text: text.to_owned(),
        start_ms: 0,
        end_ms: 2000,
        actor: None,
        review: None,
        video_path: None,
    }
}

fn decision(id: usize) -> Decision {
    serde_json::from_value(json!({"id": id, "tokens": []})).expect("valid decision")
}

#[test]
fn selects_only_unreviewed_chosen_episodes() {
    let mut items = vec![
        (PathBuf::from("Show - E21.mkv"), vec![cue("昼")]),
        (PathBuf::from("Show - E22.mkv"), vec![cue("夜")]),
        (PathBuf::from("Show - E23.mkv"), vec![cue("朝")]),
    ];
    items[1].1[0].review = Some(decision(0));
    let episodes: Vec<_> = items
        .iter()
        .map(|(path, _)| Episode::detect(path))
        .collect();

    let pending = unreviewed_indices(&items, &[0, 1, 2]);
    assert_eq!(pending, vec![0, 2]);
    assert_eq!(pending_numbers(&episodes, &pending), vec![21, 23]);
}

#[test]
fn deduplicates_episode_numbers_for_multiple_versions() {
    let items = vec![
        (PathBuf::from("Show - E21.mkv"), vec![cue("昼")]),
        (PathBuf::from("[Fans] Show - E21.mkv"), vec![cue("昼")]),
        (PathBuf::from("Show - E22.mkv"), vec![cue("夜")]),
    ];
    let episodes: Vec<_> = items
        .iter()
        .map(|(path, _)| Episode::detect(path))
        .collect();

    let pending = unreviewed_indices(&items, &[0, 1, 2]);
    assert_eq!(pending, vec![0, 1, 2]);
    assert_eq!(pending_numbers(&episodes, &pending), vec![21, 22]);
}

#[test]
fn skips_prompt_list_when_all_chosen_episodes_are_cached() {
    let mut items = vec![(PathBuf::from("Show - E21.mkv"), vec![cue("昼")])];
    items[0].1[0].review = Some(decision(0));
    assert!(unreviewed_indices(&items, &[0]).is_empty());
}
