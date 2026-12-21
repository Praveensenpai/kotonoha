from pathlib import Path

from normalizer.result import Err, Ok
from normalizer.subs import (
    clean_subtitle_line,
    extract_download_links,
    parse_subtitle_file,
    select_shows,
)


def test_clean_subtitle_line_strips_tags_and_collapses_space() -> None:
    raw = r"{\an8}<i>こんにちは</i>（笑）\N元気？"
    assert clean_subtitle_line(raw) == "こんにちは 元気？"


def test_select_shows_deduplicates_and_respects_limit() -> None:
    rows = [
        {"id": 712, "name": "Jujutsu Kaisen"},
        {"id": 713, "name": "Jujutsu Kaisen Movie"},
        {"id": 1933, "name": "Chainsaw Man"},
    ]
    picked = select_shows(rows, max_shows=2)
    assert [s.show_id for s in picked] == [712, 1933]
    assert picked[0].genre == "shonen"


def test_extract_download_links_prefers_jacc_srt_and_skips_bilingual() -> None:
    html_page = """
    <a href="/entry/10/download/ep1.en+jp.srt">bi</a>
    <a href="/entry/10/download/ep2.ass">ass</a>
    <a href="/entry/10/download/ep1.ja[cc].srt">jacc</a>
    <a href="/entry/10/download/ep1.ja[cc].srt">dup</a>
    """
    links = extract_download_links(html_page, show_id=10, limit=5)
    assert links == [
        "/entry/10/download/ep1.ja[cc].srt",
        "/entry/10/download/ep2.ass",
    ]


def test_parse_subtitle_file_reads_srt_and_errors_on_missing(tmp_path: Path) -> None:
    srt = tmp_path / "ep01.srt"
    srt.write_text(
        "1\n00:00:01,000 --> 00:00:02,000\nさみぃな！\n\n"
        "2\n00:00:03,000 --> 00:00:04,000\n12345\n",
        encoding="utf-8",
    )
    res = parse_subtitle_file(srt)
    assert isinstance(res, Ok)
    assert res.value == ["さみぃな！"]

    missing = parse_subtitle_file(tmp_path / "nope.srt")
    assert isinstance(missing, Err)
