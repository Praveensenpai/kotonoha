import json
import logging
import re
import subprocess
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from normalizer.io_utils import append_jsonl, read_jsonl
from normalizer.models import CandidateLine, LabeledPair, LineCategory
from normalizer.result import (
    Err,
    IoError,
    Ok,
    ParseError,
    Result,
    SubprocessError,
    ValidationError,
)

LOGGER = logging.getLogger(__name__)
DEFAULT_BATCH_SIZE = 50
DEFAULT_WORKERS = 1
DEFAULT_TIMEOUT_SECS = 180
MIN_LENGTH_RATIO = 0.15
MAX_LENGTH_RATIO = 2.0

RE_KANJI = re.compile(r"[\u4e00-\u9fff]")
RE_DIGITS = re.compile(r"[0-9０-９]+")

OPTION3_PROMPT = """Normalize Japanese anime subtitle lines for Sudachi tokenization.
Follow these exact rules for every line:
1. NEVER add any kanji that does not already appear in the input line.
   - Example: さみぃな -> さむいな (NOT 寒いな)
   - Example: わかってるって -> わかってるって (NOT 分かっているって)
2. Drop non-word noise, grunts, and single-syllable stutter fragments:
   - If the ENTIRE line is pure grunt/scream/laughter noise, return an empty string "".
   - Example: ブハッ！ ウウッ… -> ""
   - Example: うぅっ 今日も さみぃな。 -> 今日も さむいな。
   - Example: ダ… ダメかな？ -> ダメかな？
   - Example: ＜ツナ缶 それは動物の注意をそらし➡ -> ツナ缶 それは動物の注意をそらし
   - Example: 〝月 〞 -> 月
   - Keep full repeated words (e.g. 危ない危ない stays 危ない危ない).
3. Fix stretched, split, half-width katakana, and slurred spellings:
   - Example: 入学おめでとうございま～す -> 入学おめでとうございます
   - Example: ド～クター！ -> ドクター！
   - Example: オカリ～ン！ -> オカリン！
   - Example: ﾎﾟﾁﾀ わかってるって！ -> ポチタ わかってるって！
   - Example: 怖ぇ -> こわい
4. Keep natural slang and dialect phrases as-is (do NOT turn into textbook speech):
   - Example: しゃーねー 真面目にやるか -> しゃーねー 真面目にやるか
   - Example: ええやん 楽しんどるやん -> ええやん 楽しんどるやん
5. Preserve tense, conjugations, polarity, numbers, English words, and names verbatim.
   - NEVER convert conjugated verbs/adjectives to dictionary form.
   - Copy already-clean standard Japanese lines EXACTLY unchanged.

Return JSON matching the schema with an entry for every input id in order."""

OUTPUT_SCHEMA: dict[str, Any] = {
    "type": "object",
    "properties": {
        "items": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "id": {"type": "integer"},
                    "out": {"type": "string"},
                },
                "required": ["id", "out"],
                "additionalProperties": False,
            },
        }
    },
    "required": ["items"],
    "additionalProperties": False,
}


@dataclass(frozen=True, slots=True)
class LabelConfig:
    candidates_path: Path
    out_path: Path
    batch_size: int = DEFAULT_BATCH_SIZE
    limit: int | None = None
    model: str | None = None
    timeout_secs: int = DEFAULT_TIMEOUT_SECS
    workers: int = DEFAULT_WORKERS


def _digits_set(text: str) -> set[str]:
    table = str.maketrans("０１２３４５６７８９", "0123456789")
    return set(RE_DIGITS.findall(text.translate(table)))


def validate_pair(raw: str, normalized: str) -> Result[str, ValidationError]:
    cleaned = normalized.strip()
    if not cleaned:
        return Ok("")
    src_kanji = set(RE_KANJI.findall(raw))
    out_kanji = set(RE_KANJI.findall(cleaned))
    added = out_kanji - src_kanji
    if added:
        return Err(
            ValidationError(
                field="out",
                detail=f"added new kanji not in input: {''.join(sorted(added))}",
            )
        )
    ratio = len(cleaned) / max(1, len(raw))
    if ratio < MIN_LENGTH_RATIO or ratio > MAX_LENGTH_RATIO:
        return Err(
            ValidationError(
                field="out",
                detail=f"suspicious length ratio {ratio:.2f} for raw={raw!r}",
            )
        )
    if not _digits_set(raw).issubset(_digits_set(cleaned)):
        return Err(ValidationError(field="out", detail="dropped numeric token"))
    return Ok(cleaned)


def _extract_raw_items(envelope: object) -> Result[list[Any], ParseError]:
    if not isinstance(envelope, dict):
        return Err(ParseError(source="agy stdout", detail="expected JSON object"))
    structured = envelope.get("structured_output")
    if isinstance(structured, dict) and isinstance(structured.get("items"), list):
        return Ok(structured["items"])
    if isinstance(envelope.get("items"), list):
        return Ok(envelope["items"])
    for key in ("response", "result"):
        nested = envelope.get(key)
        if not isinstance(nested, str):
            continue
        try:
            decoded = json.loads(nested)
        except json.JSONDecodeError as exc:
            return Err(ParseError(source=f"agy {key}", detail=str(exc)))
        if isinstance(decoded, dict) and isinstance(decoded.get("items"), list):
            return Ok(decoded["items"])
    return Err(ParseError(source="agy stdout", detail="missing items array"))


def _validate_batch_items(
    raw_items: list[Any],
    by_id: dict[int, CandidateLine],
) -> Result[list[LabeledPair], ParseError | ValidationError]:
    pairs: list[LabeledPair] = []
    for entry in raw_items:
        if not isinstance(entry, dict):
            return Err(ParseError(source="agy items", detail="item is not an object"))
        line_id = entry.get("id")
        out = entry.get("out")
        if not isinstance(line_id, int) or not isinstance(out, str):
            return Err(ParseError(source="agy items", detail="bad id/out types"))
        cand = by_id.get(line_id)
        if cand is None:
            continue
        match validate_pair(cand.text, out):
            case Ok(valid_out):
                pairs.append(
                    LabeledPair(
                        line_id=cand.line_id,
                        show=cand.show,
                        episode=cand.episode,
                        category=cand.category,
                        input_text=cand.text,
                        target_text=valid_out,
                    )
                )
            case Err(err):
                LOGGER.warning(
                    "rejected pair", extra={"id": line_id, "err": err.detail}
                )
    if not pairs:
        return Err(ValidationError(field="items", detail="zero valid pairs in batch"))
    return Ok(pairs)


def parse_agy_payload(
    stdout: str,
    batch: list[CandidateLine],
) -> Result[list[LabeledPair], ParseError | ValidationError]:
    try:
        envelope = json.loads(stdout)
    except json.JSONDecodeError as exc:
        return Err(ParseError(source="agy stdout", detail=str(exc)))
    match _extract_raw_items(envelope):
        case Err(err):
            return Err(err)
        case Ok(raw_items):
            by_id = {item.line_id: item for item in batch}
            return _validate_batch_items(raw_items, by_id)


def _run_agy_batch(
    batch: list[CandidateLine],
    cfg: LabelConfig,
    schema_path: Path,
) -> Result[list[LabeledPair], SubprocessError | ParseError | ValidationError]:
    items_json = json.dumps(
        [{"id": c.line_id, "text": c.text} for c in batch],
        ensure_ascii=False,
    )
    prompt = f"{OPTION3_PROMPT}\n\nInput:\n{items_json}"
    cmd = [
        "agy",
        "-p",
        prompt,
        "--output-format",
        "json",
        "--json-schema",
        str(schema_path),
        "--disable-slash-commands",
        "--effort",
        "low",
        "--print-timeout",
        f"{cfg.timeout_secs}s",
    ]
    if cfg.model:
        cmd.extend(["--model", cfg.model])
    try:
        proc = subprocess.run(
            cmd,
            check=False,
            capture_output=True,
            text=True,
            timeout=cfg.timeout_secs + 30,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        return Err(SubprocessError(cmd=("agy", "-p"), returncode=None, stderr=str(exc)))
    if proc.returncode != 0:
        return Err(
            SubprocessError(
                cmd=("agy", "-p"),
                returncode=proc.returncode,
                stderr=proc.stderr.strip()[:500],
            )
        )
    return parse_agy_payload(proc.stdout, batch)


def _parse_category(raw: object) -> LineCategory:
    text = str(raw)
    if text == "clean":
        return "clean"
    if text == "name_heavy":
        return "name_heavy"
    return "messy"


def _load_candidates(path: Path) -> Result[list[CandidateLine], IoError | ParseError]:
    match read_jsonl(path):
        case Err(err):
            return Err(err)
        case Ok(rows):
            out = [
                CandidateLine(
                    line_id=int(row["id"]),
                    show=str(row.get("show", "unknown")),
                    episode=str(row.get("episode", "ep")),
                    text=str(row["text"]),
                    category=_parse_category(row.get("category", "messy")),
                )
                for row in rows
            ]
            return Ok(out)


def _pair_to_row(pair: LabeledPair) -> dict[str, object]:
    return {
        "id": pair.line_id,
        "show": pair.show,
        "episode": pair.episode,
        "category": pair.category,
        "input": pair.input_text,
        "target": pair.target_text,
    }


def _run_and_write_batches(
    batches: list[list[CandidateLine]],
    cfg: LabelConfig,
    schema_path: Path,
) -> Result[int, IoError | ParseError | SubprocessError | ValidationError]:
    lock = threading.Lock()
    written = 0
    failed = 0
    worker_count = max(1, cfg.workers)

    with ThreadPoolExecutor(max_workers=worker_count) as pool:
        futures = {
            pool.submit(_run_agy_batch, batch, cfg, schema_path): batch
            for batch in batches
        }
        for future in as_completed(futures):
            match future.result():
                case Err(sub_err):
                    failed += 1
                    LOGGER.warning("batch failed", extra={"err": str(sub_err)})
                case Ok(pairs):
                    rows = [_pair_to_row(p) for p in pairs]
                    with lock:
                        match append_jsonl(cfg.out_path, rows):
                            case Err(io_err):
                                return Err(io_err)
                            case Ok(count):
                                written += count
                                LOGGER.info(
                                    "batch labeled",
                                    extra={
                                        "written": count,
                                        "total_written": written,
                                        "failed_batches": failed,
                                    },
                                )
    if written == 0 and failed > 0:
        return Err(
            SubprocessError(
                cmd=("agy", "-p"),
                returncode=None,
                stderr=f"all {failed} batches failed",
            )
        )
    return Ok(written)


def label_candidates(
    cfg: LabelConfig,
) -> Result[int, IoError | ParseError | SubprocessError | ValidationError]:
    match _load_candidates(cfg.candidates_path):
        case Err(err):
            return Err(err)
        case Ok(all_cands):
            pass
    match read_jsonl(cfg.out_path):
        case Err(err):
            return Err(err)
        case Ok(existing):
            done_ids = {int(row["id"]) for row in existing if "id" in row}
    pending = [c for c in all_cands if c.line_id not in done_ids]
    if cfg.limit is not None:
        pending = pending[: cfg.limit]
    if not pending:
        return Ok(0)
    batches = [
        pending[start : start + cfg.batch_size]
        for start in range(0, len(pending), cfg.batch_size)
    ]
    with tempfile.NamedTemporaryFile("w", suffix=".json", encoding="utf-8") as tmp:
        json.dump(OUTPUT_SCHEMA, tmp, ensure_ascii=False)
        tmp.flush()
        return _run_and_write_batches(batches, cfg, Path(tmp.name))
