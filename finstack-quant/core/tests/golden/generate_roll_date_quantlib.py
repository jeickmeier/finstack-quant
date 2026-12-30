"""Regenerate ``data/roll_date_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/golden/generate_roll_date_quantlib.py

Each case is one unadjusted roll-date primitive of CORE-CONVENTIONS-009
computed with QuantLib:

- ``third_wednesday`` / ``third_friday``: ``Date.nthWeekday(3, weekday,
  month, year)`` for every month of a common and a leap year, both ends of
  QuantLib's 1901-2199 range and century years.
- ``next_imm``: ``IMM.nextDate(date, True)``, the quarterly third Wednesday
  strictly after the date.
- ``is_imm_date``: ``IMM.isIMMdate(date, True)``, quarterly months only.
- ``next_third_friday``: the first ``nthWeekday(3, Friday, ...)`` strictly
  after the date, scanning the date's month and the following ones.
  ``nyse_closed`` records ``UnitedStates(NYSE).isHoliday`` for the returned
  date, so a Good-Friday case pins that the primitive returns the raw date
  while the exchange is closed.

QuantLib has no CDS twentieth-of-month lattice primitive; those cases and the
engine's date limits outside 1901-2199 come from
``goldens/generators/academic/roll_date_formula_reference.py``.
"""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "data" / "roll_date_quantlib.json"
NYSE = ql.UnitedStates(ql.UnitedStates.NYSE)


def qd(text: str) -> ql.Date:
    """QuantLib date from ISO text."""
    return ql.Date(text, "%Y-%m-%d")


def iso(date: ql.Date) -> str:
    """ISO text of a QuantLib date."""
    return f"{date.year():04d}-{date.month():02d}-{date.dayOfMonth():02d}"


def third(weekday: int, month: int, year: int) -> ql.Date:
    """QuantLib's third weekday of a month."""
    return ql.Date.nthWeekday(3, weekday, month, year)


def third_weekday_cases() -> list[dict]:
    """Third Wednesday and Friday of whole years and range edges."""
    cases = []
    months = [(y, m) for y in (2024, 2025) for m in range(1, 13)]
    months += [(1901, 1), (1901, 3), (2000, 2), (2100, 2), (2199, 12), (2199, 9)]
    for name, weekday in (("third_wednesday", ql.Wednesday), ("third_friday", ql.Friday)):
        for year, month in months:
            cases.append({
                "id": f"{name}_{year}_{month:02d}",
                "description": f"QuantLib nthWeekday(3, {name.split('_')[1]}, {month}, {year})",
                "operation": name,
                "month": month,
                "year": year,
                "expected": {"date": iso(third(weekday, month, year))},
            })
    return cases


NEXT_IMM_DATES = [
    "2025-01-01",
    "2025-03-18",
    "2025-03-19",
    "2025-03-20",
    "2025-06-18",
    "2025-09-17",
    "2025-12-16",
    "2025-12-17",
    "2025-12-31",
    "2024-02-29",
    "2023-12-20",
    "1901-01-01",
    "2199-09-18",
]

IS_IMM_DATES = [
    "2025-02-19",
    "2025-03-12",
    "2025-03-19",
    "2025-03-26",
    "2025-03-20",
    "2025-06-18",
    "2025-09-17",
    "2025-12-17",
    "2025-04-16",
    "2026-03-18",
    "2026-03-15",
    "2027-03-17",
    "2028-03-15",
    "2029-03-21",
]

NEXT_THIRD_FRIDAY_DATES = [
    "2025-03-21",
    "2025-03-20",
    "2025-04-01",
    "2025-04-17",
    "2014-04-01",
    "2025-12-19",
    "2025-12-25",
    "2024-02-16",
    "2199-11-30",
]


def next_third_friday(date: ql.Date) -> ql.Date:
    """First QuantLib third Friday strictly after ``date``."""
    year, month = date.year(), date.month()
    while True:
        candidate = third(ql.Friday, month, year)
        if candidate > date:
            return candidate
        month, year = (1, year + 1) if month == 12 else (month + 1, year)


def lattice_cases() -> list[dict]:
    """Strict next-IMM, IMM membership and strict next-third-Friday cases."""
    cases = [
        {
            "id": f"next_imm_{text}",
            "description": "QuantLib IMM.nextDate(date, mainCycle=True), strictly after",
            "operation": "next_imm",
            "date": text,
            "expected": {"date": iso(ql.IMM.nextDate(qd(text), True))},
        }
        for text in NEXT_IMM_DATES
    ]
    cases.extend(
        {
            "id": f"is_imm_date_{text}",
            "description": "QuantLib IMM.isIMMdate(date, mainCycle=True)",
            "operation": "is_imm_date",
            "date": text,
            "expected": {"bool": ql.IMM.isIMMdate(qd(text), True)},
        }
        for text in IS_IMM_DATES
    )
    for text in NEXT_THIRD_FRIDAY_DATES:
        result = next_third_friday(qd(text))
        cases.append({
            "id": f"next_third_friday_{text}",
            "description": "First QuantLib nthWeekday(3, Friday) strictly after the date; NYSE closure recorded",
            "operation": "next_third_friday",
            "date": text,
            "expected": {"date": iso(result), "nyse_closed": NYSE.isHoliday(result)},
        })
    for year in (2014, 2025):
        result = third(ql.Friday, 4, year)
        cases.append({
            "id": f"third_friday_good_friday_{year}",
            "description": f"April {year} third Friday is Good Friday; NYSE closed",
            "operation": "third_friday",
            "month": 4,
            "year": year,
            "expected": {"date": iso(result), "nyse_closed": NYSE.isHoliday(result)},
        })
    return cases


CASES = third_weekday_cases() + lattice_cases()


def main() -> None:
    """Write the regenerated fixture."""
    suite = {
        "meta": {
            "suite_id": "roll_date_quantlib_parity",
            "description": (
                "Unadjusted third-Wednesday and third-Friday dates, strict next IMM date, IMM membership and "
                "strict next third Friday from QuantLib, with NYSE closure of the raw date."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_roll_date_quantlib.py in this directory.",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "finstack-quant/core/tests/golden/generate_roll_date_quantlib.py",
                "command": "uv run --no-sync python finstack-quant/core/tests/golden/generate_roll_date_quantlib.py",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": CASES,
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
