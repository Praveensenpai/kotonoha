from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True, slots=True)
class Ok[T]:
    value: T


@dataclass(frozen=True, slots=True)
class Err[E]:
    error: E


type Result[T, E] = Ok[T] | Err[E]


@dataclass(frozen=True, slots=True)
class IoError:
    path: Path
    operation: str
    detail: str


@dataclass(frozen=True, slots=True)
class ParseError:
    source: str
    detail: str


@dataclass(frozen=True, slots=True)
class HttpError:
    url: str
    status: int | None
    detail: str


@dataclass(frozen=True, slots=True)
class ValidationError:
    field: str
    detail: str


@dataclass(frozen=True, slots=True)
class SubprocessError:
    cmd: tuple[str, ...]
    returncode: int | None
    stderr: str


AppError = IoError | ParseError | HttpError | ValidationError | SubprocessError


def format_error(err: AppError) -> str:
    match err:
        case IoError(path=path, operation=op, detail=detail):
            return f"io error ({op}) at {path}: {detail}"
        case ParseError(source=source, detail=detail):
            return f"parse error in {source}: {detail}"
        case HttpError(url=url, status=status, detail=detail):
            code = f"HTTP {status}" if status is not None else "network error"
            return f"{code} for {url}: {detail}"
        case ValidationError(field=field, detail=detail):
            return f"validation error on {field}: {detail}"
        case SubprocessError(cmd=cmd, returncode=rc, stderr=stderr):
            joined = " ".join(cmd)
            code = f"exit {rc}" if rc is not None else "timeout/missing"
            return f"subprocess error ({code}) [{joined}]: {stderr}"
