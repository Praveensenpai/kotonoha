import difflib
import re
from pathlib import Path

from normalizer.io_utils import read_jsonl
from normalizer.models import EvalReport, LineCategory, PredictionRow
from normalizer.result import Err, IoError, Ok, ParseError, Result, ValidationError

RE_KANJI = re.compile(r"[\u4e00-\u9fff]")
RE_DIGITS = re.compile(r"[0-9０-９]+")
MIN_LEN_RATIO = 0.25
MAX_LEN_RATIO = 2.0


def _digits_set(text: str) -> set[str]:
    table = str.maketrans("０１２３４５６７８９", "0123456789")
    return set(RE_DIGITS.findall(text.translate(table)))


def score_predictions(rows: list[PredictionRow]) -> Result[EvalReport, ValidationError]:
    if not rows:
        return Err(ValidationError(field="predictions", detail="empty prediction list"))
    exact = 0
    sim_sum = 0.0
    new_kanji = 0
    length_bad = 0
    clean_total = 0
    clean_exact = 0
    dropped_nums = 0
    for row in rows:
        if row.prediction_text == row.target_text:
            exact += 1
        sim_sum += difflib.SequenceMatcher(
            None, row.prediction_text, row.target_text
        ).ratio()
        if set(RE_KANJI.findall(row.prediction_text)) - set(
            RE_KANJI.findall(row.input_text)
        ):
            new_kanji += 1
        ratio = len(row.prediction_text) / max(1, len(row.input_text))
        if ratio < MIN_LEN_RATIO or ratio > MAX_LEN_RATIO:
            length_bad += 1
        if not _digits_set(row.input_text).issubset(_digits_set(row.prediction_text)):
            dropped_nums += 1
        if row.category == "clean":
            clean_total += 1
            if row.prediction_text == row.input_text:
                clean_exact += 1
    return Ok(
        EvalReport(
            total=len(rows),
            exact_matches=exact,
            avg_similarity=sim_sum / len(rows),
            new_kanji_violations=new_kanji,
            length_anomalies=length_bad,
            clean_total=clean_total,
            clean_exact=clean_exact,
            dropped_numbers=dropped_nums,
        )
    )


def evaluate_file(
    path: Path,
) -> Result[EvalReport, IoError | ParseError | ValidationError]:
    match read_jsonl(path):
        case Err(err):
            return Err(err)
        case Ok(raw_rows):
            preds: list[PredictionRow] = []
            for row in raw_rows:
                cat_raw = str(row.get("category", "messy"))
                cat: LineCategory = (
                    "clean"
                    if cat_raw == "clean"
                    else "name_heavy"
                    if cat_raw == "name_heavy"
                    else "messy"
                )
                preds.append(
                    PredictionRow(
                        input_text=str(row.get("input", "")),
                        target_text=str(row.get("target", "")),
                        prediction_text=str(row.get("prediction", "")),
                        category=cat,
                    )
                )
            return score_predictions(preds)
