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

fn push_pgs_segment(out: &mut Vec<u8>, pts_ms: u64, seg_type: u8, payload: &[u8]) {
    let pts = (pts_ms * 90) as u32;
    out.extend_from_slice(b"PG");
    out.extend_from_slice(&pts.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.push(seg_type);
    out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    out.extend_from_slice(payload);
}

#[test]
fn decode_rle_bitmap_handles_runs_and_newlines() {
    // 4x2 bitmap: row 0 = [1, 2, 2, 0], row 1 = [0, 0, 3, 3]
    let rle = [
        0x01, // pixel 1
        0x00, 0x82, 0x02, // 2 pixels of color 2
        0x00, 0x00, // EOL
        0x00, 0x02, // 2 transparent pixels
        0x00, 0x82, 0x03, // 2 pixels of color 3
        0x00, 0x00, // EOL
    ];
    let bmp = pgs_render::decode_rle_bitmap(4, 2, &rle);
    assert_eq!(bmp.pixels, vec![1, 2, 2, 0, 0, 0, 3, 3]);
}

#[test]
fn decode_sup_cues_parses_display_sets_and_timestamps() {
    let mut sup = Vec::new();
    // PCS at 1000ms: 1920x1080, epoch start (0x80), palette 0, 1 object
    let mut pcs_show = vec![
        0x07, 0x80, 0x04, 0x38, 0x10, 0x00, 0x01, 0x80, 0x00, 0x00, 0x01,
    ];
    pcs_show.extend_from_slice(&[0x00, 0x01, 0x00, 0x00, 0x00, 0x64, 0x03, 0x20]);
    push_pgs_segment(&mut sup, 1_000, 0x16, &pcs_show);

    // PDS palette 0: entry 1 bright white (Y=235, A=255)
    push_pgs_segment(
        &mut sup,
        1_000,
        0x14,
        &[0x00, 0x00, 0x01, 235, 128, 128, 255],
    );

    // ODS object 1 (3x2 solid color 1): first+last (0xC0)
    let mut ods = vec![
        0x00, 0x01, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x02,
    ];
    ods.extend_from_slice(&[0x00, 0x83, 0x01, 0x00, 0x00, 0x00, 0x83, 0x01, 0x00, 0x00]);
    push_pgs_segment(&mut sup, 1_000, 0x15, &ods);
    push_pgs_segment(&mut sup, 1_000, 0x80, &[]);

    // Clear PCS at 3500ms (0 objects)
    let pcs_clear = vec![
        0x07, 0x80, 0x04, 0x38, 0x10, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00,
    ];
    push_pgs_segment(&mut sup, 3_500, 0x16, &pcs_clear);
    push_pgs_segment(&mut sup, 3_500, 0x80, &[]);

    let decoded = pgs::decode_sup_cues(&sup).expect("decode_sup_cues should succeed");
    assert_eq!(decoded.cues.len(), 1);
    assert_eq!(decoded.cues[0].start_ms, 1_000);
    assert_eq!(decoded.cues[0].end_ms, 3_500);
    let bmp = decoded
        .bitmaps
        .get(&decoded.cues[0].bitmap_hash)
        .expect("bitmap should be stored");
    assert!(bmp.pgm_bytes.starts_with(b"P5\n"));
}

#[test]
fn decode_sup_cues_rejects_invalid_header() {
    let err = pgs::decode_sup_cues(b"NOT_A_SUP_FILE_12345").expect_err("must reject invalid magic");
    assert!(err.to_string().contains("PGS"));
}

#[test]
fn clean_japanese_ocr_text_joins_cjk_and_keeps_ascii_spacing() {
    let cleaned = ocr::clean_japanese_ocr_text("今 日 は ！ Hello World だっだら …（笑い）");
    assert_eq!(cleaned, "今日は！ Hello World だっだら…");
}

#[test]
fn parse_srt_merges_interrupted_identical_wrapped_cues() {
    let srt = "\
419
00:16:03,480 --> 00:16:04,439
（唯）それでは
スピーチは この辺にして

420
00:16:04,439 --> 00:16:05,482
（唯）それでは
スピーチは この辺にして

421
00:16:04,439 --> 00:16:05,482
{\\an8}（澪）ん？

422
00:16:05,482 --> 00:16:06,191
（唯）それでは
スピーチは この辺にして
";

    let parsed = parse_srt(srt).expect("parse_srt should succeed");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].text, "それでは スピーチは この辺にして");
    assert_eq!(parsed[0].start_ms, 963_480);
    assert_eq!(parsed[0].end_ms, 966_191);
    assert_eq!(parsed[1].text, "ん？");
}

#[test]
fn parse_srt_merges_contiguous_single_line_duplicates() {
    let srt = "\
512
00:21:11,037 --> 00:21:11,454
（紬）次 こっち向いてくださーい

513
00:21:11,454 --> 00:21:13,081
（紬）次 こっち向いてくださーい
";

    let parsed = parse_srt(srt).expect("parse_srt should succeed");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].text, "次 こっち向いてくださーい");
    assert_eq!(parsed[0].start_ms, 1_271_037);
    assert_eq!(parsed[0].end_ms, 1_273_081);
}

#[test]
fn format_sentences_as_srt_roundtrips_with_parse_srt() {
    let input = vec![SubtitleSentence {
        index: 1,
        start_ms: 1_250,
        end_ms: 4_500,
        text: "テスト字幕".to_string(),
        video_path: None,
        actor: None,
        review: None,
    }];
    let srt_text = format_sentences_as_srt(&input);
    let reparsed = parse_srt(&srt_text).expect("roundtrip SRT must parse");
    assert_eq!(reparsed.len(), 1);
    assert_eq!(reparsed[0].start_ms, 1_250);
    assert_eq!(reparsed[0].end_ms, 4_500);
    assert_eq!(reparsed[0].text, "テスト字幕");
}
