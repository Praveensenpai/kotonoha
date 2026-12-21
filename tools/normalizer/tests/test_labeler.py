import json

from normalizer.labeler import parse_agy_payload, validate_pair
from normalizer.models import CandidateLine
from normalizer.result import Err, Ok


def test_validate_pair_accepts_option3_and_rejects_new_kanji() -> None:
    ok_res = validate_pair("うぅっ 今日も さみぃな。", "今日も さむいな。")
    assert ok_res == Ok("今日も さむいな。")

    kanji_err = validate_pair("さみぃな", "寒いな")
    assert isinstance(kanji_err, Err)
    assert "added new kanji" in kanji_err.error.detail


def test_validate_pair_allows_empty_grunt_and_short_extraction() -> None:
    assert validate_pair("ブハッ！ ウウッ…", "   ") == Ok("")
    assert validate_pair("-雪 -えっ", "雪") == Ok("雪")
    assert isinstance(validate_pair("30分待つ", "分待つ"), Err)
    assert isinstance(validate_pair("あいうえおかきくけこ", "あ"), Err)


def test_parse_agy_payload_structured_output_and_errors() -> None:
    batch = [
        CandidateLine(1, "s1", "ep01", "さみぃな", "messy"),
        CandidateLine(2, "s1", "ep01", "今日は晴れだ", "clean"),
    ]
    stdout = json.dumps(
        {
            "structured_output": {
                "items": [
                    {"id": 1, "out": "さむいな"},
                    {"id": 2, "out": "今日は晴れだ"},
                ]
            }
        },
        ensure_ascii=False,
    )
    res = parse_agy_payload(stdout, batch)
    assert isinstance(res, Ok)
    assert [p.target_text for p in res.value] == ["さむいな", "今日は晴れだ"]

    assert isinstance(parse_agy_payload("not json", batch), Err)
    assert isinstance(parse_agy_payload("{}", batch), Err)


def test_parse_agy_payload_rejects_all_invalid_batch() -> None:
    batch = [CandidateLine(1, "s1", "ep01", "さみぃな", "messy")]
    stdout = json.dumps({"items": [{"id": 1, "out": "寒いな"}]}, ensure_ascii=False)
    assert isinstance(parse_agy_payload(stdout, batch), Err)
