use super::*;

#[test]
fn parse_srt_coalesces_overlapping_multiline_cues() {
    let srt = "\
373
00:21:19,160 --> 00:21:19,240
ほら 見て

374
00:21:19,240 --> 00:21:19,910
さわ子先生も 相変わらずで
ほら 見て

375
00:21:19,910 --> 00:21:21,590
さわ子先生も 相変わらずで
";

    let parsed = parse_srt(srt).expect("parse_srt should succeed");
    assert_eq!(parsed.len(), 2);

    assert_eq!(parsed[0].text, "ほら 見て");
    assert_eq!(parsed[0].start_ms, 1_279_160);
    assert_eq!(parsed[0].end_ms, 1_279_910);

    assert_eq!(parsed[1].text, "さわ子先生も 相変わらずで");
    assert_eq!(parsed[1].start_ms, 1_279_240);
    assert_eq!(parsed[1].end_ms, 1_281_590);
}

#[test]
fn parse_srt_coalesces_interrupted_long_line() {
    let srt = "\
375
00:19:14,330 --> 00:19:18,940
便せんにね書いてみるよ

376
00:19:18,940 --> 00:19:19,620
澪ちゃん？
便せんにね書いてみるよ

377
00:19:19,620 --> 00:19:19,960
便せんにね書いてみるよ

378
00:19:19,960 --> 00:19:20,870
早く歌え！
便せんにね書いてみるよ

379
00:19:20,870 --> 00:19:21,280
便せんにね書いてみるよ
";

    let parsed = parse_srt(srt).expect("parse_srt should succeed");
    assert_eq!(parsed.len(), 3);

    assert_eq!(parsed[0].text, "便せんにね書いてみるよ");
    assert_eq!(parsed[0].start_ms, 1_154_330);
    assert_eq!(parsed[0].end_ms, 1_161_280);

    assert_eq!(parsed[1].text, "澪ちゃん？");
    assert_eq!(parsed[1].start_ms, 1_158_940);
    assert_eq!(parsed[1].end_ms, 1_159_620);

    assert_eq!(parsed[2].text, "早く歌え！");
    assert_eq!(parsed[2].start_ms, 1_159_960);
    assert_eq!(parsed[2].end_ms, 1_160_870);
}

#[test]
fn parse_srt_preserves_normal_wrapped_multiline_cue() {
    let srt = "\
10
00:00:10,000 --> 00:00:13,500
今日は天気がいいから
みんなで海に行こうよ

11
00:00:13,500 --> 00:00:15,000
賛成！
";

    let parsed = parse_srt(srt).expect("parse_srt should succeed");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].text, "今日は天気がいいから みんなで海に行こうよ");
    assert_eq!(parsed[0].start_ms, 10_000);
    assert_eq!(parsed[0].end_ms, 13_500);
    assert_eq!(parsed[1].text, "賛成！");
}
