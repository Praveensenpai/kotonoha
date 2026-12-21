import json
from pathlib import Path

from normalizer.result import Err, Ok
from normalizer.sample import (
    SampleConfig,
    SplitConfig,
    build_candidates,
    classify_line,
    split_by_show,
)


def test_classify_line_categories() -> None:
    assert classify_line("うぅっ 今日も さみぃな。") == "messy"
    assert classify_line("ございま～す") == "messy"
    assert classify_line("ﾎﾟﾁﾀ") == "messy"
    assert classify_line("フリーレンが好き") == "name_heavy"
    assert classify_line("今日は学校に行きます") == "clean"


def test_build_candidates_missing_and_round_robin(tmp_path: Path) -> None:
    missing_cfg = SampleConfig(
        subs_dir=tmp_path / "missing", out_path=tmp_path / "out.jsonl"
    )
    assert isinstance(build_candidates(missing_cfg), Err)

    subs_dir = tmp_path / "subs"
    samples = {
        "show_a": (
            "1\n00:00:01,000 --> 00:00:02,000\nさみぃな！\n\n"
            "2\n00:00:03,000 --> 00:00:04,000\nございま～す！\n\n"
            "3\n00:00:05,000 --> 00:00:06,000\n今日は学校に行く\n"
        ),
        "show_b": (
            "1\n00:00:01,000 --> 00:00:02,000\n怖ぇんだよ！\n\n"
            "2\n00:00:03,000 --> 00:00:04,000\nド～クター！\n\n"
            "3\n00:00:05,000 --> 00:00:06,000\n明日は雨が降る\n"
        ),
    }
    for show, content in samples.items():
        folder = subs_dir / show
        folder.mkdir(parents=True)
        (folder / "ep01.srt").write_text(content, encoding="utf-8")
    out = tmp_path / "candidates.jsonl"
    res = build_candidates(SampleConfig(subs_dir=subs_dir, out_path=out, total_lines=6))
    assert isinstance(res, Ok)
    assert len(res.value) == 6
    assert out.exists()


def test_split_by_show_keeps_shows_disjoint(tmp_path: Path) -> None:
    labeled = tmp_path / "labeled.jsonl"
    rows = []
    idx = 1
    for show in ("s1", "s2", "s3", "s4"):
        for n in range(5):
            rows.append(
                {
                    "id": idx,
                    "show": show,
                    "episode": "ep01",
                    "category": "clean",
                    "input": f"文{show}{n}",
                    "target": f"文{show}{n}",
                }
            )
            idx += 1
    labeled.write_text(
        "\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n",
        encoding="utf-8",
    )
    out_dir = tmp_path / "splits"
    res = split_by_show(
        SplitConfig(input_path=labeled, out_dir=out_dir, val_lines=5, test_lines=5)
    )
    assert isinstance(res, Ok)
    assert res.value == {"train": 10, "val": 5, "test": 5}
    train_shows = {
        json.loads(line)["show"]
        for line in (out_dir / "train.jsonl").read_text(encoding="utf-8").splitlines()
    }
    test_shows = {
        json.loads(line)["show"]
        for line in (out_dir / "test.jsonl").read_text(encoding="utf-8").splitlines()
    }
    assert train_shows.isdisjoint(test_shows)
