"""Strict-next SIFMA settlement cases for ``core/tests/golden/data/sifma_settlement_search.json``.

Run from the repository root with
``uv run --no-sync python goldens/generators/academic/sifma_settlement_reference.py --write``.
Without ``--write`` the script only prints the case count. It does not import
the engine.

The published dates come from the frozen transcription of SIFMA's workbook,
``core/tests/golden/data/sifma_settlement_source.json``; the maintained
per-class month ranges come from ``core/data/sifma_settlements.provenance.json``.
Both files are pinned by SHA-256 in the output. Expected results apply the
strict-next rule of CORE-CONVENTIONS-010 #4: the earliest published Settlement
date of the class strictly after the query date, using the current month's
cell when it is later and otherwise the following month's cell. A required
cell outside the maintained range is a ``not_found`` error and is never
skipped; on a month's last day the current cell cannot qualify and is not
required. A query with no representable following month is a ``validation``
error. Exact lookups at and beyond the engine's -9999..9999 year range follow
#2 and #11.

References:
- SIFMA (2026), *MBS Notification and Settlement Dates*, workbook
  ``SIFMASettlementDatesCalendar-2026-2027.xlsx`` (modified 2026-01-29),
  https://www.sifma.org/resources/general/mbs-notification-and-settlement-dates.
- Finstack (2026), CORE-CONVENTIONS-010, *Published TBA settlement dates and
  explicit class selection*, accepted 2026-11-07.
"""

from __future__ import annotations

import argparse
import datetime
import hashlib
import json
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / "finstack-quant/core/tests/golden/data/sifma_settlement_source.json"
PROVENANCE = ROOT / "finstack-quant/core/data/sifma_settlements.provenance.json"
OUT = ROOT / "finstack-quant/core/tests/golden/data/sifma_settlement_search.json"
CLASSES = ("a", "b", "c", "d")


def month_key(text: str) -> tuple[int, int]:
    """Parse a ``YYYY-MM`` coverage bound."""
    year, month = text.split("-")
    return int(year), int(month)


def following(year: int, month: int) -> tuple[int, int]:
    """The calendar month after ``year``-``month``."""
    return (year + 1, 1) if month == 12 else (year, month + 1)


class Table:
    """Published Settlement dates restricted to the maintained coverage."""

    def __init__(self, source: dict[str, Any], provenance: dict[str, Any]) -> None:
        """Keep each published Settlement cell inside its class's maintained months."""
        self.coverage = {
            cls: (month_key(bounds["first"]), month_key(bounds["last"]))
            for cls, bounds in provenance["coverage"].items()
        }
        self.cells = {
            (cls, entry["year"], entry["month"]): datetime.date.fromisoformat(entry["settlement"][cls])
            for entry in source["months"]
            for cls in CLASSES
            if self.coverage[cls][0] <= (entry["year"], entry["month"]) <= self.coverage[cls][1]
        }

    def months(self, cls: str) -> list[tuple[int, int]]:
        """Maintained months of one class, in order."""
        return sorted((year, month) for c, year, month in self.cells if c == cls)

    def next_after(self, query: datetime.date, cls: str) -> dict[str, str]:
        """Apply the #4 strict-next rule to a query date."""
        month_end = (query + datetime.timedelta(days=1)).month != query.month
        if not month_end:
            current = self.cells.get((cls, query.year, query.month))
            if current is None:
                return {"error": "not_found", "message": f"settlement for {query.year}-{query.month:02d}"}
            if current > query:
                return {"date": current.isoformat()}
        year, month = following(query.year, query.month)
        nxt = self.cells.get((cls, year, month))
        if nxt is None:
            return {"error": "not_found", "message": f"settlement for {year}-{month:02d}"}
        return {"date": nxt.isoformat()}


def next_case(
    case_id: str, description: str, query: datetime.date | str, cls: str, expected: dict[str, str]
) -> dict[str, Any]:
    """One strict-next case."""
    date = query if isinstance(query, str) else query.isoformat()
    return {
        "id": case_id,
        "description": description,
        "operation": "next",
        "date": date,
        "class": cls,
        "expected": expected,
    }


def lookup_case(
    case_id: str, description: str, year: int, month: int, cls: str, expected: dict[str, str]
) -> dict[str, Any]:
    """One exact-lookup case."""
    return {
        "id": case_id,
        "description": description,
        "operation": "lookup",
        "year": year,
        "month": month,
        "class": cls,
        "expected": expected,
    }


def month_cases(table: Table) -> list[dict[str, Any]]:
    """Strict-next probes around every maintained settlement and month end."""
    cases: list[dict[str, Any]] = []
    for cls in CLASSES:
        for year, month in table.months(cls):
            settle = table.cells[(cls, year, month)]
            first = datetime.date(year, month, 1)
            last = datetime.date(*following(year, month), 1) - datetime.timedelta(days=1)
            probes = [
                ("first", first, "the first of the month"),
                ("before", settle - datetime.timedelta(days=1), "the day before the settlement"),
                ("on", settle, "the settlement date itself (equality advances)"),
                ("after", settle + datetime.timedelta(days=1), "the day after the settlement"),
                ("month_end", last, "the month's last day (current cell bypassed)"),
            ]
            cases.extend(
                next_case(
                    f"next_{cls}_{year}_{month:02d}_{tag}",
                    f"Class {cls.upper()} strict next from {text}, {year}-{month:02d}",
                    query,
                    cls,
                    table.next_after(query, cls),
                )
                for tag, query, text in probes
            )
    return cases


def gap_cases(table: Table) -> list[dict[str, Any]]:
    """Queries in the month before each class's coverage starts."""
    cases: list[dict[str, Any]] = []
    for cls in CLASSES:
        year, month = table.months(cls)[0]
        prev_year, prev_month = (year - 1, 12) if month == 1 else (year, month - 1)
        last = datetime.date(year, month, 1) - datetime.timedelta(days=1)
        cases.extend([
            next_case(
                f"gap_{cls}_mid_month_before_coverage",
                f"Class {cls.upper()} from {prev_year}-{prev_month:02d}-15 needs the unmaintained current cell",
                datetime.date(prev_year, prev_month, 15),
                cls,
                table.next_after(datetime.date(prev_year, prev_month, 15), cls),
            ),
            next_case(
                f"gap_{cls}_month_end_before_coverage",
                f"Class {cls.upper()} from {last} bypasses the unmaintained current cell",
                last,
                cls,
                table.next_after(last, cls),
            ),
            lookup_case(
                f"lookup_{cls}_before_coverage",
                f"Class {cls.upper()} {prev_year}-{prev_month:02d} is published but not maintained",
                prev_year,
                prev_month,
                cls,
                {"error": "not_found", "message": f"settlement for {prev_year}-{prev_month:02d}"},
            ),
            lookup_case(
                f"lookup_{cls}_after_coverage",
                f"Class {cls.upper()} 2028-01 is beyond the published edition",
                2028,
                1,
                cls,
                {"error": "not_found", "message": "settlement for 2028-01"},
            ),
        ])
    return cases


def limit_cases() -> list[dict[str, Any]]:
    """Requests at and beyond the engine's -9999..9999 year range."""
    no_month = {"error": "validation", "message": "no SIFMA settlement month after"}
    out_of_range = {"error": "validation", "message": "outside the supported date range"}
    return [
        next_case("next_date_max", "Date::MAX has no later month", "9999-12-31", "a", no_month),
        next_case(
            "next_day_before_date_max",
            "9999-12-30 needs the unmaintained December 9999 cell",
            "9999-12-30",
            "d",
            {"error": "not_found", "message": "settlement for 9999-12"},
        ),
        next_case(
            "next_date_min",
            "Date::MIN needs the unmaintained January -9999 cell",
            "-9999-01-01",
            "b",
            {"error": "not_found", "message": "settlement for -9999-01"},
        ),
        next_case(
            "next_month_end_before_year_zero",
            "-0001-12-31 looks up January of year 0",
            "-0001-12-31",
            "c",
            {"error": "not_found", "message": "settlement for 0-01"},
        ),
        lookup_case(
            "lookup_year_max",
            "Year 9999 is representable but not maintained",
            9999,
            12,
            "a",
            {"error": "not_found", "message": "settlement for 9999-12"},
        ),
        lookup_case(
            "lookup_year_min",
            "Year -9999 is representable but not maintained",
            -9999,
            1,
            "b",
            {"error": "not_found", "message": "settlement for -9999-01"},
        ),
        lookup_case("lookup_year_above_range", "Year 10000 is rejected before coverage", 10000, 1, "a", out_of_range),
        lookup_case("lookup_year_below_range", "Year -10000 is rejected before coverage", -10000, 1, "a", out_of_range),
        lookup_case(
            "lookup_1990",
            "A historical month before the edition",
            1990,
            3,
            "a",
            {"error": "not_found", "message": "settlement for 1990-03"},
        ),
    ]


def sha256(path: Path) -> str:
    """SHA-256 of an input file."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build() -> dict[str, Any]:
    """Assemble the fixture."""
    source = json.loads(SOURCE.read_text(encoding="utf-8"))
    provenance = json.loads(PROVENANCE.read_text(encoding="utf-8"))
    table = Table(source, provenance)
    cases = month_cases(table) + gap_cases(table) + limit_cases()
    return {
        "meta": {
            "description": "Strict-next SIFMA settlement search and exact-lookup limits (CORE-CONVENTIONS-010 #2, #4, #11)",
            "generator": "goldens/generators/academic/sifma_settlement_reference.py",
            "inputs": {
                "finstack-quant/core/tests/golden/data/sifma_settlement_source.json": sha256(SOURCE),
                "finstack-quant/core/data/sifma_settlements.provenance.json": sha256(PROVENANCE),
            },
            "source_sha256": source["meta"]["sha256"],
        },
        "cases": cases,
    }


def main() -> None:
    """Print the case count, or write the fixture with ``--write``."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="write the fixture")
    args = parser.parse_args()
    fixture = build()
    if args.write:
        OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")
    else:
        print(f"{len(fixture['cases'])} cases")


if __name__ == "__main__":
    main()
