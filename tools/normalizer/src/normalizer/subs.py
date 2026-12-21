import html
import logging
import re
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import httpx

from normalizer.io_utils import read_json, read_text
from normalizer.models import ShowSpec
from normalizer.result import Err, HttpError, IoError, Ok, ParseError, Result

LOGGER = logging.getLogger(__name__)
JIMAKU_BASE = "https://jimaku.cc"
DEFAULT_USER_AGENT = "kotonoha-normalizer/0.1"
REQUEST_TIMEOUT_SECS = 20.0
DEFAULT_EPISODES_PER_SHOW = 30
DEFAULT_DELAY_SECS = 0.4

SHOW_CATALOG: tuple[tuple[str, str], ...] = (
    # Shonen / rough speech
    ("Jujutsu Kaisen", "shonen"),
    ("Chainsaw Man", "shonen"),
    ("Shingeki no Kyojin", "shonen"),
    ("Boku no Hero Academia", "shonen"),
    ("Mob Psycho 100", "shonen"),
    ("Gintama", "shonen"),
    ("Golden Kamuy", "shonen"),
    ("Vinland Saga", "shonen"),
    ("Haikyuu", "shonen"),
    ("Tokyo Revengers", "shonen"),
    # Dialect / rural / Kansai
    ("Non Non Biyori", "dialect"),
    ("Barakamon", "dialect"),
    ("Flying Witch", "dialect"),
    ("Lovely Complex", "dialect"),
    ("Tamako Market", "dialect"),
    ("Lucky Star", "dialect"),
    ("Super Cub", "dialect"),
    ("Yuru Camp", "dialect"),
    # Comedy / romcom / slang
    ("Bocchi the Rock", "comedy"),
    ("Kaguya-sama", "comedy"),
    ("Kono Subarashii", "comedy"),
    ("ORESUKI", "comedy"),
    ("Nichijou", "comedy"),
    ("Grand Blue", "comedy"),
    ("Saiki Kusuo", "comedy"),
    ("SPY×FAMILY", "comedy"),
    ("Shiotaiou no Satou-san", "comedy"),
    ("Asobi Asobase", "comedy"),
    ("Yahari Ore no Seishun", "comedy"),
    ("Azumanga Daioh", "comedy"),
    # Slice of life / casual
    ("K-ON!", "sol"),
    ("Heya Camp", "sol"),
    ("Shirobako", "sol"),
    ("Sora yori mo Tooi Basho", "sol"),
    ("Skip to Loafer", "sol"),
    ("Hyouka", "sol"),
    ("Horimiya", "sol"),
    ("Toradora", "sol"),
    ("Hibike! Euphonium", "sol"),
    ("CLANNAD", "sol"),
    # Sci-fi / fantasy / formal
    ("Steins;Gate", "scifi_fantasy"),
    ("Sousou no Frieren", "scifi_fantasy"),
    ("DEATH NOTE", "scifi_fantasy"),
    ("Dungeon Meshi", "scifi_fantasy"),
    ("Re:Zero", "scifi_fantasy"),
    ("Kusuriya no Hitorigoto", "scifi_fantasy"),
    ("Cyberpunk: Edgerunners", "scifi_fantasy"),
    ("Mushoku Tensei", "scifi_fantasy"),
    ("86", "scifi_fantasy"),
    ("PSYCHO-PASS", "scifi_fantasy"),
)

RE_SRT = re.compile(
    r"(\d+)\s*\n\d{2}:\d{2}:\d{2}[,\.]\d{3}\s*-->\s*\d{2}:\d{2}:\d{2}[,\.]\d{3}\s*\n"
    r"(.*?)(?:\n\r?\n|\Z)",
    re.S,
)
RE_ASS_LINE = re.compile(
    r"(?i)^Dialogue:\s*\d+,[^,]*,[^,]*,[^,]*,[^,]*,[^,]*,[^,]*,[^,]*,[^,]*,(.*)$"
)
RE_HTML = re.compile(r"<[^>]*>")
RE_ASS_TAG = re.compile(r"\{[^}]*\}")
RE_FULL_PARENS = re.compile(r"（[^）]*）")
RE_HALF_PARENS = re.compile(r"\([^)]*\)")
RE_SPACES = re.compile(r"\s+")
RE_LINK = r'href="(/entry/{eid}/download/[^"]+\.(?:srt|ass))"'


@dataclass(frozen=True, slots=True)
class FetchConfig:
    index_path: Path
    out_dir: Path
    max_shows: int = 50
    episodes_per_show: int = DEFAULT_EPISODES_PER_SHOW
    delay_secs: float = DEFAULT_DELAY_SECS


def slugify(name: str) -> str:
    cleaned = re.sub(r"[^a-zA-Z0-9]+", "_", name.lower()).strip("_")
    return cleaned or "show"


def select_shows(
    index_rows: list[dict[str, Any]],
    max_shows: int,
) -> list[ShowSpec]:
    chosen: list[ShowSpec] = []
    seen_ids: set[int] = set()
    for query, genre in SHOW_CATALOG:
        if len(chosen) >= max_shows:
            break
        q = query.lower()
        match = next(
            (
                row
                for row in index_rows
                if isinstance(row.get("id"), int)
                and row["id"] not in seen_ids
                and q in str(row.get("name", "")).lower()
            ),
            None,
        )
        if match is None:
            continue
        show_id = int(match["id"])
        title = str(match.get("name", query))
        seen_ids.add(show_id)
        chosen.append(
            ShowSpec(show_id=show_id, slug=slugify(query), title=title, genre=genre)
        )
    return chosen


def fetch_url_bytes(client: httpx.Client, url: str) -> Result[bytes, HttpError]:
    try:
        resp = client.get(url, timeout=REQUEST_TIMEOUT_SECS, follow_redirects=True)
    except httpx.HTTPError as exc:
        return Err(HttpError(url=url, status=None, detail=str(exc)))
    if resp.status_code >= 400:  # noqa: PLR2004
        return Err(HttpError(url=url, status=resp.status_code, detail="request failed"))
    return Ok(resp.content)


def extract_download_links(page_html: str, show_id: int, limit: int) -> list[str]:
    pattern = re.compile(RE_LINK.format(eid=show_id), re.I)
    links = [html.unescape(item) for item in pattern.findall(page_html)]
    filtered = [link for link in links if "en+jp" not in link.lower()]
    unique = list(dict.fromkeys(filtered))
    unique.sort(
        key=lambda x: (
            0 if "ja[cc]" in x.lower() else 1,
            0 if x.lower().endswith(".srt") else 1,
            x.lower(),
        )
    )
    return unique[:limit]


def _save_episode(dest: Path, data: bytes) -> Result[None, IoError]:
    try:
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        return Ok(None)
    except OSError as exc:
        return Err(IoError(path=dest, operation="write", detail=str(exc)))


def _download_show(
    client: httpx.Client,
    show: ShowSpec,
    cfg: FetchConfig,
) -> int:
    page_url = f"{JIMAKU_BASE}/entry/{show.show_id}"
    match fetch_url_bytes(client, page_url):
        case Err(err):
            LOGGER.warning("skipping show", extra={"show": show.slug, "err": str(err)})
            return 0
        case Ok(raw_page):
            page_text = raw_page.decode("utf-8", errors="ignore")
    links = extract_download_links(page_text, show.show_id, cfg.episodes_per_show)
    saved = 0
    for idx, rel in enumerate(links, start=1):
        ext = rel.rsplit(".", 1)[-1].lower()
        dest = cfg.out_dir / show.slug / f"ep{idx:02d}.{ext}"
        if dest.exists():
            saved += 1
            continue
        match fetch_url_bytes(client, f"{JIMAKU_BASE}{rel}"):
            case Ok(data):
                match _save_episode(dest, data):
                    case Ok(_):
                        saved += 1
                    case Err(write_err):
                        LOGGER.warning(
                            "write failed",
                            extra={"path": str(dest), "err": str(write_err)},
                        )
            case Err(http_err):
                LOGGER.warning(
                    "download failed", extra={"url": rel, "err": str(http_err)}
                )
        time.sleep(cfg.delay_secs)
    return saved


def fetch_subtitles(cfg: FetchConfig) -> Result[dict[str, int], IoError | ParseError]:
    match read_json(cfg.index_path):
        case Err(err):
            return Err(err)
        case Ok(index_data):
            if not isinstance(index_data, list):
                return Err(
                    ParseError(
                        source=str(cfg.index_path),
                        detail="expected list of show entries",
                    )
                )
    shows = select_shows(index_data, cfg.max_shows)
    counts: dict[str, int] = {}
    headers = {"User-Agent": DEFAULT_USER_AGENT}
    with httpx.Client(headers=headers) as client:
        for show in shows:
            counts[show.slug] = _download_show(client, show, cfg)
            LOGGER.info(
                "fetched show", extra={"show": show.slug, "episodes": counts[show.slug]}
            )
    return Ok(counts)


def clean_subtitle_line(text: str) -> str:
    cleaned = RE_HTML.sub("", text)
    cleaned = RE_ASS_TAG.sub("", cleaned)
    cleaned = RE_FULL_PARENS.sub("", cleaned)
    cleaned = RE_HALF_PARENS.sub("", cleaned)
    flattened = (
        cleaned.replace("\\N", " ")
        .replace("\\n", " ")
        .replace("\r\n", " ")
        .replace("\n", " ")
        .replace("\r", " ")
    )
    return RE_SPACES.sub(" ", flattened.strip())


def has_japanese(text: str) -> bool:
    return any(
        "\u3040" <= ch <= "\u309f"
        or "\u30a0" <= ch <= "\u30ff"
        or "\u4e00" <= ch <= "\u9fff"
        for ch in text
    )


def parse_subtitle_file(path: Path) -> Result[list[str], IoError | ParseError]:
    match read_text(path):
        case Err(err):
            return Err(err)
        case Ok(content):
            ext = path.suffix.lower()
            raw_lines = (
                [
                    m.group(1)
                    for line in content.splitlines()
                    if (m := RE_ASS_LINE.match(line))
                ]
                if ext in {".ass", ".ssa"}
                else [m.group(2) for m in RE_SRT.finditer(content)]
            )
            cleaned = [clean_subtitle_line(line) for line in raw_lines]
            return Ok([line for line in cleaned if line and has_japanese(line)])
