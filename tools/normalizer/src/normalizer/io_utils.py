import json
from collections.abc import Iterable
from pathlib import Path
from typing import Any

from normalizer.result import Err, IoError, Ok, ParseError, Result


def read_text(path: Path) -> Result[str, IoError | ParseError]:
    try:
        return Ok(path.read_text(encoding="utf-8-sig"))
    except OSError as exc:
        return Err(IoError(path=path, operation="read", detail=str(exc)))
    except UnicodeDecodeError as exc:
        return Err(ParseError(source=str(path), detail=str(exc)))


def write_text(path: Path, content: str) -> Result[None, IoError]:
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        return Ok(None)
    except OSError as exc:
        return Err(IoError(path=path, operation="write", detail=str(exc)))


def read_json(path: Path) -> Result[Any, IoError | ParseError]:
    match read_text(path):
        case Err(err):
            return Err(err)
        case Ok(raw):
            try:
                return Ok(json.loads(raw))
            except json.JSONDecodeError as exc:
                return Err(ParseError(source=str(path), detail=str(exc)))


def read_jsonl(path: Path) -> Result[list[dict[str, Any]], IoError | ParseError]:
    if not path.exists():
        return Ok([])
    match read_text(path):
        case Err(err):
            return Err(err)
        case Ok(raw):
            rows: list[dict[str, Any]] = []
            for idx, line in enumerate(raw.splitlines(), start=1):
                stripped = line.strip()
                if not stripped:
                    continue
                try:
                    item = json.loads(stripped)
                except json.JSONDecodeError as exc:
                    return Err(ParseError(source=f"{path}:{idx}", detail=str(exc)))
                if not isinstance(item, dict):
                    return Err(
                        ParseError(
                            source=f"{path}:{idx}",
                            detail="expected JSON object per line",
                        )
                    )
                rows.append(item)
            return Ok(rows)


def append_jsonl(path: Path, rows: Iterable[dict[str, Any]]) -> Result[int, IoError]:
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        count = 0
        with path.open("a", encoding="utf-8") as handle:
            for row in rows:
                handle.write(json.dumps(row, ensure_ascii=False) + "\n")
                count += 1
        return Ok(count)
    except OSError as exc:
        return Err(IoError(path=path, operation="append", detail=str(exc)))


def write_jsonl(path: Path, rows: Iterable[dict[str, Any]]) -> Result[int, IoError]:
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        count = 0
        with path.open("w", encoding="utf-8") as handle:
            for row in rows:
                handle.write(json.dumps(row, ensure_ascii=False) + "\n")
                count += 1
        return Ok(count)
    except OSError as exc:
        return Err(IoError(path=path, operation="write", detail=str(exc)))
