"""Cited-formula roll dates for ``core/tests/golden/data/roll_date_formula.json``.

Run from the repository root with
``uv run --no-sync python goldens/generators/academic/roll_date_formula_reference.py --write``.
Without ``--write`` the script only prints the cases. It does not import the
engine. Dates are proleptic Gregorian; weekdays and day numbers come from
Hinnant's civil algorithms so that the engine's whole ``-9999-01-01`` to
``9999-12-31`` date range is reachable (QuantLib stops at 1901-2199 and
Python's ``datetime`` at year 1).

Cases cover what ``generate_roll_date_quantlib.py`` cannot produce:

- The standard CDS roll-date lattice, the 20th of March, June, September and
  December (ISDA Standard North American / Standard European CDS contract
  specifications, 2009), with strict next/previous search, the inclusive
  March/September floor and June/December ceiling of the semiannual roll
  (ISDA, *Amending when single name CDS roll to new on-the-run contracts*,
  December 2015), membership and year transitions. ``is_cds_date`` is a pure
  lattice test, so a twentieth on a weekend remains a roll date.
- The third Wednesday (IMM date, quarterly months) and third Friday of a month
  at the engine's date limits and across year 0, where the required candidate
  is either representable or the operation fails with a validation error.

References:
- International Swaps and Derivatives Association (2009), *Standard North
  American Corporate CDS Contract Specification* and *Standard European
  Corporate CDS Contract Specification*: quarterly roll dates on the 20th of
  March, June, September and December.
- International Swaps and Derivatives Association (2015), *Amending when single
  name CDS roll to new on-the-run contracts*: semiannual rolls on 20 March and
  20 September with scheduled terminations on 20 June and 20 December.
- CME Group, *IMM dates*: the third Wednesday of March, June, September and
  December.
- Hinnant, H. (2013), "chrono-Compatible Low-Level Date Algorithms",
  https://howardhinnant.github.io/date_algorithms.html.
"""

from __future__ import annotations

import argparse
from collections.abc import Callable
import json
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
FIXTURE = REPO_ROOT / "finstack-quant/core/tests/golden/data/roll_date_formula.json"
GENERATED = "2026-12-28"
MIN_YEAR, MAX_YEAR = -9999, 9999
QUARTERLY = (3, 6, 9, 12)

ISDA_CDS = "ISDA 2009 standard CDS contract specifications: 20 Mar/Jun/Sep/Dec"
ISDA_SEMI = "ISDA December 2015 semiannual roll: 20 Mar/Sep rolls, 20 Jun/Dec maturities"
CME_IMM = "CME IMM dates: third Wednesday of Mar/Jun/Sep/Dec"
NTH_WEEKDAY = "Gregorian third weekday of a month (Hinnant 2013 weekday)"

Ymd = tuple[int, int, int]
WEDNESDAY, FRIDAY = 3, 5


class OutOfRangeError(Exception):
    """The required candidate is outside the engine's date range."""


def parse(text: str) -> Ymd:
    """Parse ``[-]YYYY-MM-DD``."""
    sign = -1 if text.startswith("-") else 1
    year, month, day = text.lstrip("-").split("-")
    return sign * int(year), int(month), int(day)


def fmt(date: Ymd) -> str:
    """Format ``[-]YYYY-MM-DD``."""
    year, month, day = date
    sign = "-" if year < 0 else ""
    return f"{sign}{abs(year):04d}-{month:02d}-{day:02d}"


def days_from_civil(date: Ymd) -> int:
    """Hinnant (2013) serial day number, 1970-01-01 = 0."""
    year, month, day = date
    year -= month <= 2
    era = year // 400
    yoe = year - era * 400
    doy = (153 * (month + (-3 if month > 2 else 9)) + 2) // 5 + day - 1
    doe = yoe * 365 + yoe // 4 - yoe // 100 + doy
    return era * 146097 + doe - 719468


def weekday(date: Ymd) -> int:
    """Hinnant (2013) weekday, Sunday = 0."""
    return (days_from_civil(date) + 4) % 7


def third_weekday(target: int, month: int, year: int) -> Ymd:
    """Third ``target`` weekday of a month, day 15 to 21."""
    if not MIN_YEAR <= year <= MAX_YEAR:
        raise OutOfRangeError
    first = weekday((year, month, 1))
    return year, month, 15 + (target - first) % 7


def month_steps(start: Ymd, forward: bool) -> Callable[[], tuple[int, int]]:
    """Successive (year, month) pairs from ``start``'s month in one direction."""
    state = [start[0], start[1]]

    def step() -> tuple[int, int]:
        year, month = state
        if not MIN_YEAR <= year <= MAX_YEAR:
            raise OutOfRangeError
        nxt = month + (1 if forward else -1)
        state[0], state[1] = (year + (nxt - 1) // 12, (nxt - 1) % 12 + 1)
        return year, month

    return step


def search(date: Ymd, months: tuple[int, ...], forward: bool, keep: Callable, candidate: Callable) -> Ymd:
    """First lattice candidate in ``months`` from ``date`` in one direction satisfying ``keep``."""
    step = month_steps(date, forward)
    while True:
        year, month = step()
        if month in months:
            found = candidate(year, month)
            if keep(found):
                return found


def twentieth(year: int, month: int) -> Ymd:
    """The 20th of a month."""
    return year, month, 20


def third_wednesday(year: int, month: int) -> Ymd:
    """Third Wednesday."""
    return third_weekday(WEDNESDAY, month, year)


def third_friday(year: int, month: int) -> Ymd:
    """Third Friday."""
    return third_weekday(FRIDAY, month, year)


ALL_MONTHS = tuple(range(1, 13))

DATE_OPERATIONS: dict[str, Callable[[Ymd], Ymd | bool]] = {
    "next_imm": lambda d: search(d, QUARTERLY, True, lambda c: c > d, third_wednesday),
    "next_cds_date": lambda d: search(d, QUARTERLY, True, lambda c: c > d, twentieth),
    "prev_cds_date": lambda d: search(d, QUARTERLY, False, lambda c: c < d, twentieth),
    "prev_cds_semiannual_roll": lambda d: search(d, (3, 9), False, lambda c: c <= d, twentieth),
    "next_semiannual_cds_maturity": lambda d: search(d, (6, 12), True, lambda c: c >= d, twentieth),
    "next_third_friday": lambda d: search(d, ALL_MONTHS, True, lambda c: c > d, third_friday),
    "is_cds_date": lambda d: d[1] in QUARTERLY and d[2] == 20,
    "is_imm_date": lambda d: d[1] in QUARTERLY and d == third_wednesday(d[0], d[1]),
}

MONTH_OPERATIONS = {"third_wednesday": third_wednesday, "third_friday": third_friday}

LAST_IMM = fmt(third_wednesday(MAX_YEAR, 12))
LAST_THIRD_FRIDAY = fmt(third_friday(MAX_YEAR, 12))
FIRST_IMM = fmt(third_wednesday(MIN_YEAR, 3))

# Rows: operation, input date, reference, description.
DATE_CASES = [
    ("next_cds_date", "2025-03-19", ISDA_CDS, "day before a roll date"),
    ("next_cds_date", "2025-03-20", ISDA_CDS, "strict: a roll date moves to the next quarter"),
    ("next_cds_date", "2025-12-20", ISDA_CDS, "year transition from the December roll"),
    ("next_cds_date", "2025-12-21", ISDA_CDS, "year transition after the December roll"),
    ("next_cds_date", "2024-02-29", ISDA_CDS, "leap day"),
    ("prev_cds_date", "2025-03-20", ISDA_CDS, "strict: a roll date moves to the previous quarter"),
    ("prev_cds_date", "2025-03-21", ISDA_CDS, "day after a roll date"),
    ("prev_cds_date", "2026-01-05", ISDA_CDS, "year transition backwards"),
    ("prev_cds_date", "2025-01-01", ISDA_CDS, "first day of a year"),
    ("prev_cds_semiannual_roll", "2025-03-20", ISDA_SEMI, "inclusive: March 20 is its own floor"),
    ("prev_cds_semiannual_roll", "2025-03-19", ISDA_SEMI, "day before March 20 floors to September"),
    ("prev_cds_semiannual_roll", "2025-09-20", ISDA_SEMI, "inclusive: September 20 is its own floor"),
    ("prev_cds_semiannual_roll", "2025-12-31", ISDA_SEMI, "December floors to September"),
    ("prev_cds_semiannual_roll", "2026-03-19", ISDA_SEMI, "year transition backwards"),
    ("prev_cds_semiannual_roll", "2025-06-20", ISDA_SEMI, "June 20 is not a semiannual roll"),
    ("next_semiannual_cds_maturity", "2025-06-20", ISDA_SEMI, "inclusive: June 20 is its own ceiling"),
    ("next_semiannual_cds_maturity", "2025-06-21", ISDA_SEMI, "day after June 20 ceils to December"),
    ("next_semiannual_cds_maturity", "2028-09-20", ISDA_SEMI, "September 20 ceils to December"),
    ("next_semiannual_cds_maturity", "2025-12-21", ISDA_SEMI, "year transition forwards"),
    ("next_semiannual_cds_maturity", "2025-01-01", ISDA_SEMI, "January ceils to June"),
    ("is_cds_date", "2025-03-20", ISDA_CDS, "March 20"),
    ("is_cds_date", "2025-09-20", ISDA_CDS, "September 20, a Saturday: membership ignores closure"),
    ("is_cds_date", "2025-12-20", ISDA_CDS, "December 20, a Saturday"),
    ("is_cds_date", "2025-04-20", ISDA_CDS, "20th of a non-quarterly month"),
    ("is_cds_date", "2025-06-21", ISDA_CDS, "day after a roll date"),
    ("is_cds_date", "2025-06-19", ISDA_CDS, "day before a roll date"),
    # Year 0 and negative years.
    ("next_cds_date", "-0001-12-25", ISDA_CDS, "year -1 to year 0"),
    ("prev_cds_date", "0000-01-01", ISDA_CDS, "year 0 to year -1"),
    ("next_imm", "-0001-12-31", CME_IMM, "year -1 to year 0"),
    ("next_third_friday", "-0001-12-31", NTH_WEEKDAY, "year -1 to year 0"),
    ("is_imm_date", FIRST_IMM, CME_IMM, "first quarterly third Wednesday of year -9999"),
    ("is_cds_date", "-9999-03-20", ISDA_CDS, "first quarterly twentieth of year -9999"),
    # Engine date limits.
    ("next_imm", "9999-12-01", CME_IMM, "last representable IMM date"),
    ("next_imm", LAST_IMM, CME_IMM, "strict search beyond the last IMM date fails"),
    ("next_imm", "9999-12-31", CME_IMM, "last representable date"),
    ("next_cds_date", "9999-12-19", ISDA_CDS, "last representable roll date"),
    ("next_cds_date", "9999-12-20", ISDA_CDS, "strict search beyond the last roll date fails"),
    ("prev_cds_date", "-9999-03-21", ISDA_CDS, "first representable roll date"),
    ("prev_cds_date", "-9999-03-20", ISDA_CDS, "strict search before the first roll date fails"),
    ("prev_cds_date", "-9999-01-01", ISDA_CDS, "first representable date"),
    ("prev_cds_semiannual_roll", "-9999-03-20", ISDA_SEMI, "inclusive floor on the first March 20"),
    ("prev_cds_semiannual_roll", "-9999-03-19", ISDA_SEMI, "required earlier floor is below the range"),
    ("next_semiannual_cds_maturity", "9999-12-20", ISDA_SEMI, "inclusive ceiling on the last December 20"),
    ("next_semiannual_cds_maturity", "9999-12-21", ISDA_SEMI, "required later ceiling is above the range"),
    ("next_third_friday", "9999-12-01", NTH_WEEKDAY, "last representable third Friday"),
    ("next_third_friday", LAST_THIRD_FRIDAY, NTH_WEEKDAY, "strict search beyond the last third Friday fails"),
]

# Rows: operation, month number, year, reference, description.
MONTH_CASES = [
    ("third_wednesday", 1, MIN_YEAR, NTH_WEEKDAY, "first month of the range"),
    ("third_wednesday", 12, MAX_YEAR, NTH_WEEKDAY, "last month of the range"),
    ("third_wednesday", 2, 0, NTH_WEEKDAY, "February of leap year 0"),
    ("third_wednesday", 3, MAX_YEAR + 1, NTH_WEEKDAY, "year above the range"),
    ("third_wednesday", 3, MIN_YEAR - 1, NTH_WEEKDAY, "year below the range"),
    ("third_friday", 1, MIN_YEAR, NTH_WEEKDAY, "first month of the range"),
    ("third_friday", 12, MAX_YEAR, NTH_WEEKDAY, "last month of the range"),
    ("third_friday", 2, 0, NTH_WEEKDAY, "February of leap year 0"),
    ("third_friday", 3, MAX_YEAR + 1, NTH_WEEKDAY, "year above the range"),
    ("third_friday", 3, MIN_YEAR - 1, NTH_WEEKDAY, "year below the range"),
]


def expected(compute: Callable[[], Ymd | bool]) -> dict:
    """The expected-result object for one computation."""
    try:
        value = compute()
    except OutOfRangeError:
        return {"error": "validation"}
    return {"bool": value} if isinstance(value, bool) else {"date": fmt(value)}


def cases() -> list[dict]:
    """Every reference case."""
    rows = []
    for operation, date, reference, description in DATE_CASES:
        rows.append({
            "id": f"{operation}_{date}",
            "description": description,
            "reference": reference,
            "operation": operation,
            "date": date,
            "expected": expected(lambda op=operation, d=date: DATE_OPERATIONS[op](parse(d))),
        })
    for operation, month, year, reference, description in MONTH_CASES:
        rows.append({
            "id": f"{operation}_{year}_{month:02d}",
            "description": description,
            "reference": reference,
            "operation": operation,
            "month": month,
            "year": year,
            "expected": expected(lambda op=operation, m=month, y=year: MONTH_OPERATIONS[op](y, m)),
        })
    return rows


def suite() -> dict:
    """The complete fixture document."""
    return {
        "meta": {
            "suite_id": "roll_date_formula",
            "description": (
                "Unadjusted roll dates from the cited lattice definitions: the CDS twentieth-of-month lattice "
                "with strict and inclusive searches, and third-weekday and IMM searches at the engine's "
                "-9999..9999 date limits and across year 0."
            ),
            "reference_source": {
                "name": "Cited roll-date definitions",
                "notes": "Generated by goldens/generators/academic/roll_date_formula_reference.py.",
            },
            "generated": {
                "at": f"{GENERATED}T00:00:00Z",
                "by": "goldens/generators/academic/roll_date_formula_reference.py",
                "command": "uv run --no-sync python goldens/generators/academic/roll_date_formula_reference.py --write",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": cases(),
    }


def main() -> None:
    """Print, and with ``--write`` store, the reference cases."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--write", action="store_true", help="Refresh the fixture")
    document = suite()
    if not parser.parse_args().write:
        for case in document["cases"]:
            print(case["id"], case["expected"])
        return
    FIXTURE.write_text(json.dumps(document, indent=2) + "\n")


if __name__ == "__main__":
    main()
