use super::*;
use crate::srt::SubtitleSentence;
use anyhow::Result;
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
fn detects_new_unreviewed_episodes_outside_completed_plan() -> Result<()> {
    let mut items = vec![
        (PathBuf::from("Show - E21.mkv"), vec![cue("昼")]),
        (PathBuf::from("Show - E22.mkv"), vec![cue("夜")]),
        (PathBuf::from("Show - E23.mkv"), vec![cue("朝")]),
    ];
    items[2].1[0].review = Some(decision(0));
    let episodes: Vec<_> = items
        .iter()
        .map(|(path, _)| Episode::detect(path))
        .collect();
    let plan = Plan {
        approved: BTreeMap::from([(20, PathBuf::from("Show - E20.mkv"))]),
        pending: Vec::new(),
        provider: Some(Provider::Agy),
    };
    let client = reqwest::Client::new();
    let ctx = BatchCtx {
        items: &mut items,
        episodes: &episodes,
        client: &client,
        force: false,
        parallelism: 2,
        reviewer: Default::default(),
    };

    let missing = ctx.missing_unreviewed(&[0, 1, 2], &plan)?;
    assert_eq!(
        missing.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        vec![21, 22]
    );
    assert_eq!(merge_pending(&[20], &missing), vec![20, 21, 22]);
    Ok(())
}

#[test]
fn respects_explicit_skip_plan_without_reprompting() -> Result<()> {
    let mut items = vec![(PathBuf::from("Show - E21.mkv"), vec![cue("昼")])];
    let episodes: Vec<_> = items
        .iter()
        .map(|(path, _)| Episode::detect(path))
        .collect();
    let skip_plan = Plan {
        approved: BTreeMap::new(),
        pending: Vec::new(),
        provider: None,
    };
    let client = reqwest::Client::new();
    let ctx = BatchCtx {
        items: &mut items,
        episodes: &episodes,
        client: &client,
        force: false,
        parallelism: 2,
        reviewer: Default::default(),
    };

    assert!(ctx.missing_unreviewed(&[0], &skip_plan)?.is_empty());
    Ok(())
}

#[test]
fn rejects_duplicate_versions_among_new_episodes() {
    let mut items = vec![
        (PathBuf::from("Show - E21.mkv"), vec![cue("昼")]),
        (PathBuf::from("[Fans] Show - E21.mkv"), vec![cue("昼")]),
    ];
    let episodes: Vec<_> = items
        .iter()
        .map(|(path, _)| Episode::detect(path))
        .collect();
    let plan = Plan {
        approved: BTreeMap::from([(20, PathBuf::from("Show - E20.mkv"))]),
        pending: Vec::new(),
        provider: Some(Provider::Codex),
    };
    let client = reqwest::Client::new();
    let ctx = BatchCtx {
        items: &mut items,
        episodes: &episodes,
        client: &client,
        force: false,
        parallelism: 2,
        reviewer: Default::default(),
    };

    assert!(ctx.missing_unreviewed(&[0, 1], &plan).is_err());
}
