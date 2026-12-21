import random
import re
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

from normalizer.io_utils import read_jsonl, write_jsonl
from normalizer.models import CandidateLine, LineCategory
from normalizer.result import Err, IoError, Ok, ParseError, Result, ValidationError
from normalizer.subs import parse_subtitle_file

DEFAULT_TOTAL_LINES = 10_000
DEFAULT_SEED = 42
MESSY_SHARE = 0.65
CLEAN_SHARE = 0.25
NAME_SHARE = 0.10
MIN_LINE_CHARS = 3
MAX_LINE_CHARS = 90

RE_HALF_KATA = re.compile(r"[\uff65-\uff9f]")
RE_ELONG = re.compile(r"[～〜〰]|ー{2,}|[ぁ-ん]ー")
RE_SMALL_VOWEL = re.compile(r"[ぁぃぅぇぉ]")
RE_CAPTION_SYM = re.compile(r"[➡＜＞〝〞♪]")
RE_STUTTER = re.compile(r"[ぁ-んァ-ン一-龥][…・.]{1,3}\s*[ぁ-んァ-ン一-龥]")
RE_KATA_RUN = re.compile(r"[\u30a1-\u30fa\u30fc]{2,}")
RE_ASCII_WORD = re.compile(r"[A-Za-z]{2,}")
RE_TRAILING_TSU = re.compile(r"[っッ](?:[！？!?。\s]|$)")
RE_SMALL_TSU_ELONG = re.compile(r"[ぁ-ん][ー～〜][ぁ-んァ-ン]|[ァ-ン][～〜][ァ-ン]")


@dataclass(frozen=True, slots=True)
class SampleConfig:
    subs_dir: Path
    out_path: Path
    total_lines: int = DEFAULT_TOTAL_LINES
    seed: int = DEFAULT_SEED


@dataclass(frozen=True, slots=True)
class SplitConfig:
    input_path: Path
    out_dir: Path
    val_lines: int = 300
    test_lines: int = 100
    seed: int = DEFAULT_SEED


def classify_line(text: str) -> LineCategory:
    has_messy = any(
        pat.search(text) is not None
        for pat in (
            RE_HALF_KATA,
            RE_SMALL_VOWEL,
            RE_CAPTION_SYM,
            RE_STUTTER,
            RE_TRAILING_TSU,
            RE_SMALL_TSU_ELONG,
            RE_ELONG,
        )
    )
    if has_messy:
        return "messy"
    if RE_KATA_RUN.search(text) is not None or RE_ASCII_WORD.search(text) is not None:
        return "name_heavy"
    return "clean"


def _collect_show_lines(subs_dir: Path) -> dict[str, list[tuple[str, str]]]:
    by_show: dict[str, list[tuple[str, str]]] = defaultdict(list)
    seen_text: set[str] = set()
    files = sorted(
        p
        for p in subs_dir.rglob("*")
        if p.is_file() and p.suffix.lower() in {".srt", ".ass", ".ssa"}
    )
    for path in files:
        show = path.parent.name if path.parent != subs_dir else path.stem
        match parse_subtitle_file(path):
            case Err(_):
                continue
            case Ok(lines):
                for line in lines:
                    length = len(line)
                    if length < MIN_LINE_CHARS or length > MAX_LINE_CHARS:
                        continue
                    if line in seen_text:
                        continue
                    seen_text.add(line)
                    by_show[show].append((path.stem, line))
    return dict(by_show)


def _round_robin_pick(
    buckets: dict[str, list[tuple[str, str]]],
    limit: int,
    rng: random.Random,
) -> list[tuple[str, str, str]]:
    queues = {show: list(rows) for show, rows in buckets.items() if rows}
    for rows in queues.values():
        rng.shuffle(rows)
    shows = sorted(queues)
    picked: list[tuple[str, str, str]] = []
    while shows and len(picked) < limit:
        next_shows: list[str] = []
        for show in shows:
            if len(picked) >= limit:
                break
            rows = queues[show]
            if rows:
                episode, text = rows.pop()
                picked.append((show, episode, text))
            if rows:
                next_shows.append(show)
        shows = next_shows
    return picked


def build_candidates(
    cfg: SampleConfig,
) -> Result[list[CandidateLine], IoError | ValidationError]:
    if not cfg.subs_dir.is_dir():
        return Err(
            ValidationError(
                field="subs_dir", detail=f"missing directory: {cfg.subs_dir}"
            )
        )
    by_show = _collect_show_lines(cfg.subs_dir)
    if not by_show:
        return Err(ValidationError(field="subs_dir", detail="no subtitle lines found"))
    categorized: dict[LineCategory, dict[str, list[tuple[str, str]]]] = {
        "messy": defaultdict(list),
        "clean": defaultdict(list),
        "name_heavy": defaultdict(list),
    }
    for show, rows in by_show.items():
        for episode, text in rows:
            categorized[classify_line(text)][show].append((episode, text))
    rng = random.Random(cfg.seed)  # noqa: S311
    targets: dict[LineCategory, int] = {
        "messy": round(cfg.total_lines * MESSY_SHARE),
        "clean": round(cfg.total_lines * CLEAN_SHARE),
        "name_heavy": cfg.total_lines
        - round(cfg.total_lines * MESSY_SHARE)
        - round(cfg.total_lines * CLEAN_SHARE),
    }
    candidates: list[CandidateLine] = []
    next_id = 1
    for cat in ("messy", "clean", "name_heavy"):
        picked = _round_robin_pick(categorized[cat], targets[cat], rng)
        for show, episode, text in picked:
            candidates.append(CandidateLine(next_id, show, episode, text, cat))
            next_id += 1
    payload = [
        {
            "id": row.line_id,
            "show": row.show,
            "episode": row.episode,
            "text": row.text,
            "category": row.category,
        }
        for row in candidates
    ]
    match write_jsonl(cfg.out_path, payload):
        case Err(err):
            return Err(err)
        case Ok(_):
            return Ok(candidates)


def split_by_show(
    cfg: SplitConfig,
) -> Result[dict[str, int], IoError | ParseError | ValidationError]:
    match read_jsonl(cfg.input_path):
        case Err(err):
            return Err(err)
        case Ok(rows):
            if not rows:
                return Err(
                    ValidationError(field="input_path", detail="no labeled rows")
                )
    by_show: dict[str, list[dict[str, object]]] = defaultdict(list)
    for row in rows:
        by_show[str(row.get("show", "unknown"))].append(row)
    shows = sorted(by_show)
    rng = random.Random(cfg.seed)  # noqa: S311
    rng.shuffle(shows)
    test_rows: list[dict[str, object]] = []
    val_rows: list[dict[str, object]] = []
    train_rows: list[dict[str, object]] = []
    for show in shows:
        group = list(by_show[show])
        rng.shuffle(group)
        if len(test_rows) < cfg.test_lines:
            need = cfg.test_lines - len(test_rows)
            test_rows.extend(group[:need])
        elif len(val_rows) < cfg.val_lines:
            need = cfg.val_lines - len(val_rows)
            val_rows.extend(group[:need])
        else:
            train_rows.extend(group)
    counts: dict[str, int] = {}
    for name, bucket in (("train", train_rows), ("val", val_rows), ("test", test_rows)):
        match write_jsonl(cfg.out_dir / f"{name}.jsonl", bucket):
            case Err(err):
                return Err(err)
            case Ok(count):
                counts[name] = count
    return Ok(counts)
