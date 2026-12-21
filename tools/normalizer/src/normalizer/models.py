from dataclasses import dataclass
from typing import Literal

LineCategory = Literal["messy", "clean", "name_heavy"]


@dataclass(frozen=True, slots=True)
class ShowSpec:
    show_id: int
    slug: str
    title: str
    genre: str


@dataclass(frozen=True, slots=True)
class CandidateLine:
    line_id: int
    show: str
    episode: str
    text: str
    category: LineCategory


@dataclass(frozen=True, slots=True)
class LabeledPair:
    line_id: int
    show: str
    episode: str
    category: LineCategory
    input_text: str
    target_text: str


@dataclass(frozen=True, slots=True)
class PredictionRow:
    input_text: str
    target_text: str
    prediction_text: str
    category: LineCategory


@dataclass(frozen=True, slots=True)
class EvalReport:
    total: int
    exact_matches: int
    avg_similarity: float
    new_kanji_violations: int
    length_anomalies: int
    clean_total: int
    clean_exact: int
    dropped_numbers: int
