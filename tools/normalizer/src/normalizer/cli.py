import argparse
import json
import logging
import sys
from collections.abc import Callable
from pathlib import Path

from normalizer.eval import evaluate_file
from normalizer.labeler import (
    DEFAULT_BATCH_SIZE,
    DEFAULT_TIMEOUT_SECS,
    DEFAULT_WORKERS,
    LabelConfig,
    label_candidates,
)
from normalizer.result import AppError, Err, Ok, ValidationError, format_error
from normalizer.sample import (
    DEFAULT_SEED,
    DEFAULT_TOTAL_LINES,
    SampleConfig,
    SplitConfig,
    build_candidates,
    split_by_show,
)
from normalizer.subs import (
    DEFAULT_DELAY_SECS,
    DEFAULT_EPISODES_PER_SHOW,
    FetchConfig,
    fetch_subtitles,
)

LOGGER = logging.getLogger(__name__)
DEFAULT_INDEX_PATH = Path.home() / ".cache" / "subsink" / "jimaku_index.json"
DEFAULT_DATA_DIR = Path("data")
EXIT_OK = 0
EXIT_RUNTIME_ERR = 1
EXIT_USAGE_ERR = 2
EXIT_INTERRUPTED = 130


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="koto-norm",
        description="Anime subtitle dataset builder, agy labeler, and evaluator",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_fetch = sub.add_parser("fetch-subs", help="Download subs via subsink index")
    p_fetch.add_argument("--index", type=Path, default=DEFAULT_INDEX_PATH)
    p_fetch.add_argument("--out-dir", type=Path, default=DEFAULT_DATA_DIR / "raw_subs")
    p_fetch.add_argument("--max-shows", type=int, default=50)
    p_fetch.add_argument(
        "--episodes-per-show", type=int, default=DEFAULT_EPISODES_PER_SHOW
    )
    p_fetch.add_argument("--delay", type=float, default=DEFAULT_DELAY_SECS)

    p_sample = sub.add_parser("sample", help="Sample diverse candidate lines")
    p_sample.add_argument(
        "--subs-dir", type=Path, default=DEFAULT_DATA_DIR / "raw_subs"
    )
    p_sample.add_argument(
        "--out", type=Path, default=DEFAULT_DATA_DIR / "candidates.jsonl"
    )
    p_sample.add_argument("--total-lines", type=int, default=DEFAULT_TOTAL_LINES)
    p_sample.add_argument("--seed", type=int, default=DEFAULT_SEED)

    p_label = sub.add_parser("label", help="Label candidates once using agy -p")
    p_label.add_argument(
        "--candidates", type=Path, default=DEFAULT_DATA_DIR / "candidates.jsonl"
    )
    p_label.add_argument("--out", type=Path, default=DEFAULT_DATA_DIR / "labeled.jsonl")
    p_label.add_argument("--batch-size", type=int, default=DEFAULT_BATCH_SIZE)
    p_label.add_argument("--limit", type=int, default=None)
    p_label.add_argument("--model", type=str, default=None)
    p_label.add_argument("--timeout", type=int, default=DEFAULT_TIMEOUT_SECS)
    p_label.add_argument("--workers", type=int, default=DEFAULT_WORKERS)

    p_split = sub.add_parser("split", help="Split labeled JSONL by show")
    p_split.add_argument(
        "--input", type=Path, default=DEFAULT_DATA_DIR / "labeled.jsonl"
    )
    p_split.add_argument("--out-dir", type=Path, default=DEFAULT_DATA_DIR / "splits")
    p_split.add_argument("--val-lines", type=int, default=300)
    p_split.add_argument("--test-lines", type=int, default=100)
    p_split.add_argument("--seed", type=int, default=DEFAULT_SEED)

    p_eval = sub.add_parser("eval", help="Score model predictions JSONL")
    p_eval.add_argument("--predictions", type=Path, required=True)
    return parser


def _handle_error(err: AppError) -> int:
    LOGGER.error(format_error(err))
    return EXIT_USAGE_ERR if isinstance(err, ValidationError) else EXIT_RUNTIME_ERR


def _cmd_fetch(args: argparse.Namespace) -> int:
    cfg = FetchConfig(
        index_path=args.index,
        out_dir=args.out_dir,
        max_shows=args.max_shows,
        episodes_per_show=args.episodes_per_show,
        delay_secs=args.delay,
    )
    match fetch_subtitles(cfg):
        case Err(err):
            return _handle_error(err)
        case Ok(counts):
            payload = {"shows": len(counts), "episodes": sum(counts.values())}
            print(json.dumps(payload))
            return EXIT_OK


def _cmd_sample(args: argparse.Namespace) -> int:
    cfg = SampleConfig(
        subs_dir=args.subs_dir,
        out_path=args.out,
        total_lines=args.total_lines,
        seed=args.seed,
    )
    match build_candidates(cfg):
        case Err(err):
            return _handle_error(err)
        case Ok(rows):
            print(json.dumps({"candidates": len(rows), "out": str(args.out)}))
            return EXIT_OK


def _cmd_label(args: argparse.Namespace) -> int:
    cfg = LabelConfig(
        candidates_path=args.candidates,
        out_path=args.out,
        batch_size=args.batch_size,
        limit=args.limit,
        model=args.model,
        timeout_secs=args.timeout,
        workers=args.workers,
    )
    match label_candidates(cfg):
        case Err(err):
            return _handle_error(err)
        case Ok(written):
            print(json.dumps({"labeled": written, "out": str(args.out)}))
            return EXIT_OK


def _cmd_split(args: argparse.Namespace) -> int:
    cfg = SplitConfig(
        input_path=args.input,
        out_dir=args.out_dir,
        val_lines=args.val_lines,
        test_lines=args.test_lines,
        seed=args.seed,
    )
    match split_by_show(cfg):
        case Err(err):
            return _handle_error(err)
        case Ok(counts):
            print(json.dumps(counts))
            return EXIT_OK


def _cmd_eval(args: argparse.Namespace) -> int:
    match evaluate_file(args.predictions):
        case Err(err):
            return _handle_error(err)
        case Ok(report):
            rate = round(report.exact_matches / report.total, 4)
            print(
                json.dumps(
                    {
                        "total": report.total,
                        "exact_matches": report.exact_matches,
                        "exact_rate": rate,
                        "avg_similarity": round(report.avg_similarity, 4),
                        "new_kanji_violations": report.new_kanji_violations,
                        "length_anomalies": report.length_anomalies,
                        "clean_total": report.clean_total,
                        "clean_exact": report.clean_exact,
                        "dropped_numbers": report.dropped_numbers,
                    }
                )
            )
            return EXIT_OK


HANDLERS: dict[str, Callable[[argparse.Namespace], int]] = {
    "fetch-subs": _cmd_fetch,
    "sample": _cmd_sample,
    "label": _cmd_label,
    "split": _cmd_split,
    "eval": _cmd_eval,
}


def main(argv: list[str] | None = None) -> int:
    logging.basicConfig(
        level=logging.INFO,
        format="%(levelname)s %(name)s: %(message)s",
        stream=sys.stderr,
    )
    parser = _build_parser()
    try:
        args = parser.parse_args(argv)
        handler = HANDLERS.get(args.command)
        if handler is None:
            LOGGER.error("unknown command: %s", args.command)
            return EXIT_USAGE_ERR
        return handler(args)
    except KeyboardInterrupt:
        LOGGER.warning("interrupted")
        return EXIT_INTERRUPTED
    except SystemExit as exc:
        code = exc.code
        return code if isinstance(code, int) else EXIT_USAGE_ERR
    except Exception:  # noqa: BLE001
        LOGGER.exception("unexpected fatal error")
        return EXIT_RUNTIME_ERR
