import json
from pathlib import Path

from normalizer.eval import evaluate_file, score_predictions
from normalizer.models import PredictionRow
from normalizer.result import Err, Ok


def test_score_predictions_metrics_and_empty_error() -> None:
    assert isinstance(score_predictions([]), Err)

    rows = [
        PredictionRow("さみぃな", "さむいな", "さむいな", "messy"),
        PredictionRow("今日は晴れ", "今日は晴れ", "今日は晴れ", "clean"),
        PredictionRow("さみぃな", "さむいな", "寒いな", "messy"),
    ]
    res = score_predictions(rows)
    assert isinstance(res, Ok)
    report = res.value
    assert report.total == 3
    assert report.exact_matches == 2
    assert report.new_kanji_violations == 1
    assert report.clean_total == 1
    assert report.clean_exact == 1


def test_evaluate_file_handles_valid_and_bad_json(tmp_path: Path) -> None:
    good = tmp_path / "preds.jsonl"
    good.write_text(
        json.dumps(
            {
                "input": "ございま～す",
                "target": "ございます",
                "prediction": "ございます",
                "category": "messy",
            },
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )
    res = evaluate_file(good)
    assert isinstance(res, Ok)
    assert res.value.exact_matches == 1

    bad = tmp_path / "bad.jsonl"
    bad.write_text("{bad json\n", encoding="utf-8")
    assert isinstance(evaluate_file(bad), Err)
