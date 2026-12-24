use super::*;
use crate::nlp::JapaneseTokenizer;
use anyhow::Result;
use serde_json::json;
use std::fs;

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
    serde_json::from_value(json!({"id":id,"tokens":[]})).expect("accept Sudachi")
}

#[test]
fn quota_checks_both_windows_and_fails_closed() {
    for (primary, secondary, ok, expected) in [
        (0.0, 50.0, true, 50.0),
        (65.0, 20.0, true, 35.0),
        (82.0, 80.0, true, 18.0),
        (89.0, 89.0, true, 11.0),
        (0.0, 90.0, false, 0.0),
        (90.0, 0.0, false, 0.0),
        (100.0, 90.0, false, 0.0),
        (-1.0, 50.0, false, 0.0),
        (101.0, 50.0, false, 0.0),
    ] {
        let data = json!({"rateLimits":{"primary":{"usedPercent":primary},"secondary":{"usedPercent":secondary}}});
        let result = codex::check_limits(&data);
        assert_eq!(result.is_ok(), ok);
        if ok {
            let remaining = result.expect("valid quota");
            assert!((remaining - expected).abs() < 1e-9);
        }
    }
    assert!(codex::check_limits(&json!({})).is_err());
    assert!(codex::check_limits(
        &json!({"ordinaryUsageAllowed":false,"rateLimits":{"primary":{"usedPercent":5}}})
    )
    .is_err());
    let data = json!({"rateLimits":{"primary":{"usedPercent":2}},"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":91}}}});
    assert!(codex::check_limits(&data).is_err());
}

#[test]
fn grouped_by_season_and_series_with_only_paired_episodes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for name in [
        "[Fans] Show S01E01 [1080p].mkv",
        "[Fans] Show S01E01 [1080p].ja.srt",
        "Show S01E02.mkv",
        "Show S01E02.ja.ass",
        "Show S01E02.koto",
        "Show S01E10.koto",
        "Show S02E01.koto",
        "Other S01E03.koto",
        "Show S01E04.mkv",
        "Show S01E04.en.srt",
    ] {
        fs::write(tmp.path().join(name), "")?;
    }
    let ep =
        Episode::detect(&tmp.path().join("[Fans] Show S01E01 [1080p].ja.srt")).expect("episode");
    assert_eq!(ep.title, "Show S01");
    assert_eq!(
        ep.discover()?.into_keys().collect::<Vec<_>>(),
        vec![1, 2, 10]
    );
    Ok(())
}

#[test]
fn typical_filenames_and_language_tags() {
    for name in [
        "Show - 01.ja.srt",
        "Show.E01.mp4",
        "Show_Episode_01.avi",
        "Show 1.koto",
        "[Fans] Show - 01v2 [1080p].mkv",
        "Show - E01.ja-JP.srt",
        "Show - 01 - Episode title.mkv",
    ] {
        let ep = Episode::detect(Path::new(name)).expect(name);
        assert_eq!((ep.title.as_str(), ep.number), ("Show", 1), "{name}");
    }
    assert!(Episode::detect(Path::new("Movie (2025) [1080p].mkv")).is_none());
}

#[test]
fn interrupted_batches_and_subtitle_edits_are_isolated() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut ep = Episode::detect(Path::new("Show - 01.mkv")).expect("episode");
    ep.folder = temp.path().to_owned();
    let mut cues = [cue("わかる"), cue("本")];
    let mut progress = Progress::load(&ep, &mut cues)?;
    assert!(progress
        .commit((0, &mut cues), vec![decision(0)], Provider::Codex)
        .is_err());
    assert!(progress
        .commit(
            (0, &mut cues),
            vec![decision(0), decision(0)],
            Provider::Agy
        )
        .is_err());
    assert_eq!(progress.count(), 0);
    progress.commit((0, &mut cues[..1]), vec![decision(0)], Provider::Codex)?;
    let mut fresh = [cue("わかる"), cue("本")];
    let mut resumed = Progress::load(&ep, &mut fresh)?;
    assert_eq!(resumed.count(), 1);
    assert!(fresh[0].review.is_some() && fresh[1].review.is_none());
    resumed.commit((1, &mut fresh[1..]), vec![decision(1)], Provider::Agy)?;
    assert_eq!(Progress::load(&ep, &mut fresh)?.count(), 2);
    assert_eq!(
        Progress::load(&ep, &mut [cue("わかる"), cue("映画")])?.count(),
        0
    );
    ep.number = 2;
    assert_eq!(
        Progress::load(&ep, &mut [cue("わかる"), cue("本")])?.count(),
        0
    );
    Ok(())
}

#[test]
fn rejected_invented_words_and_bad_ids() -> Result<()> {
    let review: Decision =
        serde_json::from_value(json!({"id":0,"tokens":[{"surface":"ねぇ","lemma":"ない"}]}))?;
    assert!(review.validate(0, "ない").is_err());
    assert!(review.validate(1, "ねぇ").is_err());
    assert!(review.validate(0, "ねぇ").is_ok());

    let sp: Decision =
        serde_json::from_value(json!({"id":0,"tokens":[{"surface":"ＳＰ","lemma":"SP"}]}))?;
    assert!(sp.validate(0, "ＳＰ").is_ok());

    let sp_full: Decision =
        serde_json::from_value(json!({"id":0,"tokens":[{"surface":"ＳＰ","lemma":"ＳＰ"}]}))?;
    assert!(sp_full.validate(0, "ＳＰ").is_ok());

    let bad: Decision =
        serde_json::from_value(json!({"id":3,"tokens":[{"surface":"x","lemma":"<bad>"}]}))?;
    let err = bad.validate(3, "x").expect_err("reject angle brackets");
    let msg = format!("{err:#}");
    assert!(msg.contains("cue 3") && msg.contains("<bad>"));

    let spaced: Decision =
        serde_json::from_value(json!({"id":0,"tokens":[{"surface":"ab","lemma":"a b"}]}))?;
    assert!(spaced.validate(0, "ab").is_err());
    Ok(())
}

#[test]
fn corrected_word_drives_mining_without_replacing_the_sentence() -> Result<()> {
    let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
    let mut line = cue("今日わかんねぇ");
    let review: Decision = serde_json::from_value(
        json!({"id":0,"tokens":[{"surface":"今日","lemma":"今日"},{"surface":"わかんねぇ","lemma":"わかる"}]}),
    )?;
    review.validate(0, &line.text)?;
    line.review = Some(review);
    let tokens = tokenizer.tokenize_cue(&line)?;
    assert_eq!(tokens[1].dictionary_form, "わかる");
    let known = std::collections::HashSet::from(["今日".to_owned()]);
    let buckets = crate::miner::MiningEngine::new(tokenizer).find_candidate_buckets(
        &[line],
        &known,
        &Default::default(),
    );
    assert_eq!(buckets.sentence_i1.len(), 1);
    let card = &buckets.sentence_i1[0];
    assert_eq!(card.target_word, "わかる");
    assert_eq!(card.target_surface, "わかんねぇ");
    assert_eq!(card.sentence.text, "今日わかんねぇ");
    Ok(())
}

#[test]
fn formats_durations_and_estimates_eta_from_current_run() {
    use std::time::Duration;
    assert_eq!(progress::format_duration(Duration::from_secs(9)), "9s");
    assert_eq!(progress::format_duration(Duration::from_secs(81)), "1m 21s");
    assert_eq!(
        progress::format_duration(Duration::from_secs(3840)),
        "1h 04m"
    );
    assert_eq!(progress::estimate_eta(0, 100, Duration::from_secs(5)), None);
    assert_eq!(
        progress::estimate_eta(250, 0, Duration::from_secs(10)),
        None
    );
    assert_eq!(
        progress::estimate_eta(250, 125, Duration::from_secs(40)),
        Some(Duration::from_secs(20))
    );
    assert_eq!(progress::eta_label(None), "eta calculating");
    assert_eq!(
        progress::eta_label(Some(Duration::from_millis(550))),
        "eta <1s"
    );
    assert_eq!(
        progress::eta_label(Some(Duration::from_secs(81))),
        "eta ~1m 21s"
    );
}

#[test]
fn prompt_includes_timestamps_and_read_only_boundary_context() -> Result<()> {
    let tokenizer = JapaneseTokenizer::new_without_normalizer()?;
    let cues: Vec<SubtitleSentence> = (0..12)
        .map(|i| SubtitleSentence {
            index: i + 1,
            text: format!("台詞{i}"),
            start_ms: (i as u64) * 2_500 + 200,
            end_ms: (i as u64) * 2_500 + 1_700,
            actor: Some("Yui".to_owned()),
            review: None,
            video_path: None,
        })
        .collect();
    assert_eq!(review::format_timestamp(3_662_300), "1:01:02.3");
    let rendered = review::prompt("K-ON!!", &cues, (6, 8), &tokenizer)?;
    let json_line = rendered.lines().last().expect("json payload");
    let payload: serde_json::Value = serde_json::from_str(json_line)?;
    assert_eq!(payload["context_before"].as_array().map(Vec::len), Some(5));
    assert_eq!(payload["context_before"][0]["text"], "台詞1");
    assert_eq!(payload["context_after"].as_array().map(Vec::len), Some(4));
    assert_eq!(payload["context_after"][0]["text"], "台詞8");
    assert_eq!(payload["lines"].as_array().map(Vec::len), Some(2));
    assert_eq!(payload["lines"][0]["id"], 6);
    assert_eq!(payload["lines"][0]["time"], "00:15.2-00:16.7");
    Ok(())
}

#[test]
fn groups_and_sorts_selected_episodes_by_season() {
    let mut items = vec![
        (PathBuf::from("Show - E16.mkv"), vec![cue("c")]),
        (PathBuf::from("Show - E14.mkv"), vec![cue("a")]),
        (PathBuf::from("Show - E15.mkv"), vec![cue("b")]),
        (PathBuf::from("Movie (2025).mkv"), vec![cue("m")]),
    ];
    let (episodes, groups) = collect_seasons(&mut items, false);
    assert_eq!(groups.len(), 1);
    let ordered: Vec<u32> = groups
        .values()
        .next()
        .expect("season group")
        .iter()
        .map(|&i| episodes[i].as_ref().expect("episode").number)
        .collect();
    assert_eq!(ordered, vec![14, 15, 16]);
    assert!(episodes[3].is_none());
}

#[test]
fn exclusive_lock_is_released_on_interruption() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let held = cache::lock(tmp.path())?;
    assert!(cache::lock(tmp.path()).is_err());
    drop(held);
    assert!(cache::lock(tmp.path()).is_ok());
    Ok(())
}

#[test]
fn split_only_bad_batches_and_keep_both_halves_large_enough() {
    let invalid = anyhow::anyhow!("Bad cue").context(InvalidBatch);
    assert_eq!(BATCH, 50);
    assert!(can_split(50, &invalid));
    assert!(can_split(48, &invalid));
    assert!(!can_split(47, &invalid));
    assert!(!can_split(25, &invalid));
    for error in [
        "quota",
        "Install agy and sign in",
        "review failed",
        "disk full",
    ] {
        assert!(!can_split(BATCH, &anyhow::anyhow!(error)));
    }
}

#[test]
fn selected_releases_override_discovered_duplicates() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let paths =
        ["Show - 01.koto", "Show - 02.koto", "[Fans] Show - 02.koto"].map(|n| dir.path().join(n));
    for path in &paths {
        fs::write(path, "")?;
    }
    let [one, other, fans] = paths.map(|p| Episode::detect(&p).expect("episode"));
    let selected = Plan::selected_paths(&[&one, &fans])?;
    let mut season = one.discover()?;
    assert_eq!(season[&2], other.path);
    season.extend(selected.clone());
    assert_eq!(season[&2], fans.path);
    assert_eq!(selected[&2], fans.path);
    assert!(Plan::selected_paths(&[&other, &fans]).is_err());
    Ok(())
}

#[test]
fn agy_stream_distinguishes_provider_errors_from_incomplete_replies() -> Result<()> {
    let response = br#"{"event":"step_update"}
{"event":"result","result":{"status":"SUCCESS","response":"{\"lines\":[{\"id\":0,\"tokens\":[]}]}"}}"#;
    assert_eq!(provider::parse_stream(response)?.len(), 1);
    let refused = br#"{"event":"result","result":{"status":"ERROR","error":"login required"}}"#;
    let incomplete = br#"{"event":"result","result":{"status":"SUCCESS","response":"{"}}"#;
    assert!(!can_split(
        BATCH,
        &provider::parse_stream(refused).unwrap_err()
    ));
    assert!(can_split(
        BATCH,
        &provider::parse_stream(incomplete).unwrap_err()
    ));
    Ok(())
}

#[test]
fn resume_checks_selected_caches_and_keeps_background_work() {
    let mut items = vec![
        (PathBuf::from("Show - E14.mkv"), vec![cue("本")]),
        (PathBuf::from("Show - E18.mkv"), vec![cue("昼"), cue("夜")]),
    ];
    let episodes: Vec<_> = items
        .iter()
        .map(|(path, _)| Episode::detect(path))
        .collect();
    let mut plan = Plan {
        approved: episodes
            .iter()
            .flatten()
            .map(|ep| (ep.number, ep.path.clone()))
            .collect(),
        pending: vec![14, 19],
        provider: Some(Provider::Agy),
    };
    items[0].1[0].review = Some(decision(0));
    items[1].1[0].review = Some(decision(0));
    let client = reqwest::Client::new();
    let ctx = BatchCtx {
        parallelism: 2,
        items: &mut items,
        episodes: &episodes,
        client: &client,
        force: false,
        reviewer: Default::default(),
    };
    ctx.refresh_pending(&[0, 1], &mut plan);
    assert_eq!(plan.pending, vec![18, 19]);
    assert!(ctx.reviewer.get().is_none());
    ctx.items[1].1[1].review = Some(decision(1));
    plan.pending.retain(|n| *n != 19);
    ctx.refresh_pending(&[0, 1], &mut plan);
    assert!(plan.pending.is_empty());
}

#[test]
fn legacy_hundred_line_cache_remains_compatible_with_fifty_line_batches() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut ep = Episode::detect(Path::new("Show - 01.mkv")).expect("episode");
    ep.folder = temp.path().to_owned();
    let mut cues = vec![cue("本"); 219];
    let mut progress = Progress::load(&ep, &mut cues)?;
    progress.commit(
        (100, &mut cues[100..200]),
        (100..200).map(decision).collect(),
        Provider::Codex,
    )?;
    let mut fresh = vec![cue("本"); 219];
    let mut resumed = Progress::load(&ep, &mut fresh)?;
    assert_eq!(
        runner::pending_batches(&fresh),
        [(0, 50), (50, 100), (200, 219)]
    );
    resumed.commit(
        (0, &mut fresh[..50]),
        (0..50).map(decision).collect(),
        Provider::Agy,
    )?;
    assert_eq!(Progress::load(&ep, &mut cues)?.count(), 150);
    for (id, line) in cues.iter().take(50).chain(&cues[100..200]).enumerate() {
        let expected = if id < 50 { id } else { id + 50 };
        assert_eq!(line.review.as_ref().map(|r| r.id), Some(expected));
    }
    Ok(())
}
