"""Hand-derived references for ``core/tests/golden/data/rating_reference.json``.

Run from the repository root with
``uv run --no-sync python -m goldens.generators.academic.rating_reference``.
The script does not import the engine.

Generic long-term symbols follow the published S&P and Fitch scales (S&P
Global Ratings (2024); Fitch Ratings (2025)): AAA, AA+/AA/AA-, A+/A/A-,
BBB+/BBB/BBB-, BB+/BB/BB-, B+/B/B-, CCC+/CCC/CCC-, CC, C, then D. Investment
grade ends at BBB- and D is speculative. Moody's long-term symbols (Moody's
Investors Service (2024)) are Aaa, Aa1-3, A1-3, Baa1-3, Ba1-3, B1-3, Caa1-3,
Ca and C, with no D grade. The rules applied on top of those symbol lists are
the accepted decisions of record CORE-CONVENTIONS-019:

- #1/#2: rated ladder positions are consecutive in published order, AAA = 0
  through D = 21; ``notches_to`` is the target position minus the source
  position; NR has no position, compares equal only to itself and every notch
  distance involving NR is an error.
- #3: investment grade AAA..BBB-, speculative BB+..D, default marker D only,
  NR neither; ``bucket`` drops +/- inside AA, A, BBB, BB, B and CCC.
- #4: human parsing trims outer whitespace and ignores ASCII case; Moody's
  1/2/3 map to plus/flat/minus, Ca maps CC; the status aliases are exactly
  NR/NOTRATED/NOT RATED/UNRATED and D/DEFAULT; everything else is rejected.
- #5: the wire form is the canonical generic label only; Moody's rendering of
  D is an error and NR renders as the status text NR.
- #9: for minima ``m0 > m1 > ... > 0`` the bands are ``[m0, 100]`` and
  ``[m_i, m_(i-1))``; each boundary belongs to the better band. Scores at
  each boundary, the adjacent binary64 values and the domain ends are listed.

References:
- S&P Global Ratings (2024). Understanding Credit Ratings. https://www.spglobal.com/ratings/en/credit-ratings/about/understanding-credit-ratings
- Moody's Investors Service (2024). Rating Symbols and Definitions. https://www.moodys.com/web/en/us/solutions/ratings/understanding-ratings.html
- Fitch Ratings (2025). Rating Definitions, 19 September 2025.
"""

from __future__ import annotations

import datetime as dt
import json
import math
from pathlib import Path

OUT = Path("finstack-quant/core/tests/golden/data/rating_reference.json")
MODULE = "goldens.generators.academic.rating_reference"

GENERIC = [
    "AAA",
    "AA+",
    "AA",
    "AA-",
    "A+",
    "A",
    "A-",
    "BBB+",
    "BBB",
    "BBB-",
    "BB+",
    "BB",
    "BB-",
    "B+",
    "B",
    "B-",
    "CCC+",
    "CCC",
    "CCC-",
    "CC",
    "C",
    "D",
]
MOODYS = [
    "Aaa",
    "Aa1",
    "Aa2",
    "Aa3",
    "A1",
    "A2",
    "A3",
    "Baa1",
    "Baa2",
    "Baa3",
    "Ba1",
    "Ba2",
    "Ba3",
    "B1",
    "B2",
    "B3",
    "Caa1",
    "Caa2",
    "Caa3",
    "Ca",
    "C",
]
LAST_INVESTMENT_GRADE = "BBB-"
NOTCHED_FAMILIES = ("AA", "A", "BBB", "BB", "B", "CCC")
UNRATED_ALIASES = ["NR", "NOTRATED", "NOT RATED", "UNRATED"]
DEFAULT_ALIASES = ["D", "DEFAULT"]

# Human spellings outside the finite alias tables (record 019 #4 boundary rows).
REJECTED_HUMAN = [
    "",
    "   ",
    "AAA+",
    "C3",
    "D1",
    "NR-",
    "BBB2",
    "CAA+",
    "Baa",
    "Ba",
    "Caa",
    "SD",
    "RD",
    "WD",
    "BBB- (watch)",
    "BBB-u",
    "A-1",
    "AA+ *-",
    "B B B",
    "Aa 1",
    "NOT  RATED",
    "Default!",
    "AAA AAA",
]


def position(label: str) -> int | None:
    """Ladder position of a canonical label, or None for NR."""
    return GENERIC.index(label) if label in GENERIC else None


def bucket(label: str) -> str:
    """Drop +/- within the notched families only."""
    base = label.rstrip("+-")
    return base if base in NOTCHED_FAMILIES and base != label else label


def ladder_rows() -> list[dict]:
    """One row per canonical label with grades, bucket and Moody's rendering."""
    rows = []
    last_ig = GENERIC.index(LAST_INVESTMENT_GRADE)
    for label in [*GENERIC, "NR"]:
        pos = position(label)
        rated = pos is not None
        rows.append({
            "label": label,
            "position": pos,
            "investment_grade": rated and pos <= last_ig,
            "speculative_grade": rated and pos > last_ig,
            "default_marker": label == "D",
            "bucket": bucket(label),
            "moodys": MOODYS[pos] if rated and label != "D" else ("NR" if label == "NR" else None),
        })
    return rows


def pair_rows() -> list[dict]:
    """Every ordered pair: comparison and signed notch distance."""
    labels = [*GENERIC, "NR"]
    rows = []
    for left in labels:
        for right in labels:
            lp, rp = position(left), position(right)
            if lp is not None and rp is not None:
                order = "less" if lp < rp else ("greater" if lp > rp else "equal")
                notches = rp - lp
            else:
                order = "equal" if lp is None and rp is None else None
                notches = None
            rows.append({"from": left, "to": right, "order": order, "notches": notches})
    return rows


def accepted_human() -> list[dict]:
    """Accepted human spellings with case and outer-whitespace variants."""
    rows = []
    for label in GENERIC:
        for spelling in (label, label.lower(), f"  {label}\t"):
            rows.append({"input": spelling, "rating": label})
    for moodys, generic in zip(MOODYS, GENERIC, strict=False):
        for spelling in (moodys, moodys.upper(), f" {moodys.lower()} "):
            rows.append({"input": spelling, "rating": generic})
    rows.extend({"input": spelling, "rating": "NR"} for spelling in UNRATED_ALIASES)
    rows.extend({"input": spelling.lower(), "rating": "NR"} for spelling in UNRATED_ALIASES)
    rows.extend({"input": spelling, "rating": "D"} for spelling in DEFAULT_ALIASES)
    rows.extend({"input": f" {spelling.lower()} ", "rating": "D"} for spelling in DEFAULT_ALIASES)
    rows.append({"input": "Aa", "rating": "AA"})
    return rows


def wire_rows() -> dict:
    """Canonical wire labels and JSON values the wire form must reject."""
    rejected = ['"DEFAULT"', '"Baa2"', '"aaa"', '" AAA"', '"NOT RATED"', '"UNRATED"', "0", "21", "null", '""']
    return {"accepted": [*GENERIC, "NR"], "rejected": rejected}


def band_of(score: float, bands: list[tuple[str, float, float]]) -> str:
    """First band whose minimum the score meets (record 019 #9)."""
    for name, _, minimum in bands:
        if score >= minimum:
            return name
    msg = "bands must end at minimum 0"
    raise ValueError(msg)


def scale_rows() -> list[dict]:
    """Illustrative scales with boundary, adjacent and end-point scores."""
    scales = {
        "illustrative_three_band": [("High", 90.0, 80.0), ("Medium", 60.0, 40.0), ("Low", 20.0, 0.0)],
        "custom_five_band": [
            ("Strong", 97.5, 95.0),
            ("Sound", 85.0, 70.25),
            ("Fair", 70.0, 50.0),
            ("Weak", 30.0, 12.5),
            ("Distressed", 0.0, 0.0),
        ],
    }
    out = []
    for scale_id, bands in scales.items():
        scores = {0.0, 100.0, math.nextafter(100.0, 0.0), math.nextafter(0.0, 1.0)}
        for _, representative, minimum in bands:
            scores.add(representative)
            scores.add(minimum)
            if minimum > 0.0:
                scores.add(math.nextafter(minimum, 0.0))
            scores.add(math.nextafter(minimum, 100.0))
        out.append({
            "id": scale_id,
            "bands": [{"name": n, "score": s, "min_score": m} for n, s, m in bands],
            "classify": [{"score": s, "band": band_of(s, bands)} for s in sorted(scores)],
            "out_of_domain": [-0.0 - 5e-324, math.nextafter(100.0, 200.0), -1.0, 100.5],
        })
    return out


def main() -> None:
    """Write the fixture."""
    suite = {
        "meta": {
            "suite_id": "rating_reference",
            "description": (
                "Generic rating ladder, grades, notch distances, alias and wire tables and full-domain "
                "scorecard band classification derived from the published agency symbol lists and the "
                "accepted rules of record CORE-CONVENTIONS-019."
            ),
            "reference_source": {
                "name": "Published long-term rating symbols under record CORE-CONVENTIONS-019 rules",
                "vendor": "S&P Global Ratings (2024); Moody's Investors Service (2024); Fitch Ratings (2025)",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": MODULE,
                "command": f"uv run --no-sync python -m {MODULE}",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "ladder": ladder_rows(),
        "pairs": pair_rows(),
        "human_accepted": accepted_human(),
        "human_rejected": REJECTED_HUMAN,
        "wire": wire_rows(),
        "scales": scale_rows(),
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n")


if __name__ == "__main__":
    main()
