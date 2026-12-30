"""Cited-rule schedules for ``core/tests/golden/data/schedule_formula.json``.

Run from the repository root with
``uv run --no-sync python goldens/generators/academic/schedule_formula_reference.py --write``.
Without ``--write`` the script only prints the cases. It does not import the
engine; dates come from Python's proleptic Gregorian ``datetime`` (years 1 to
9999, the engine's upper date limit included).

The rules are those of the accepted record CORE-CONVENTIONS-008
(``docs/decisions/financial/core-conventions/008-schedule-generation.md``):

- #3: every regular roll is ``anchor + n * frequency`` from the original
  anchor (start for none/back stubs, end for front stubs); months and years
  clamp to the last day of the target month, days and weeks are calendar days.
- #4: none requires an exact grid hit at the end; a short stub closes the
  residual; a long stub merges a real residual into the adjacent regular period.
- #5/#6: end-of-month grids snap each roll to the calendar month-end and
  quarterly IMM grids to the third Wednesday of March, June, September and
  December (CME Group, *IMM dates*); the anchor side must lie on the grid.
- #8/#9/#10: Unadjusted payments with no lag are the period ends, an identity
  operation classifies no date, and a positive lag or an adjusting convention
  queries the calendar, whose coverage and identity errors propagate.
- #11: at most 100,000 final grid dates, both endpoints included; a long-stub
  boundary that is merged away does not count, and a roll beyond 9999-12-31
  is not needed when the end is reached first.
- #12/#13: equal or reversed ranges, missing choices, negative lags and
  malformed restored schedules are errors; payment and fixing collisions stay.

Cases cover what ``generate_schedule_quantlib.py`` cannot produce: QuantLib's
``ThirdWednesday`` rule only generates forward and its dates stop at
2199-12-31, and QuantLib accepts specifications the record rejects.

References:
- Finstack (2026), CORE-CONVENTIONS-008, *Anchored coupon grids, stubs,
  payment/fixing lags and failure policy*, accepted 2026-11-07.
- CME Group, *IMM dates*: the third Wednesday of March, June, September and
  December.
"""

from __future__ import annotations

import argparse
import calendar
from collections.abc import Callable
import datetime as dt
import json
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[3]
FIXTURE = REPO_ROOT / "finstack-quant/core/tests/golden/data/schedule_formula.json"
GENERATED = "2026-12-28"
RECORD = "CORE-CONVENTIONS-008"
MAX_DATES = 100_000
SUMMARY = 3
WEDNESDAY = 2

Spec = dict[str, Any]


class UnalignedError(Exception):
    """A none stub whose end is not on the regular grid."""


def month_end(year: int, month: int) -> dt.date:
    """Last calendar day of a month."""
    return dt.date(year, month, calendar.monthrange(year, month)[1])


def third_wednesday(year: int, month: int) -> dt.date:
    """Third Wednesday of a month."""
    first = dt.date(year, month, 1)
    return first + dt.timedelta(days=(WEDNESDAY - first.weekday()) % 7 + 14)


def roll(anchor: dt.date, count: int, unit: str, n: int, grid: str) -> dt.date:
    """``anchor + n * frequency`` on the selected grid; ``OverflowError`` past the date range."""
    if unit in ("days", "weeks"):
        return anchor + dt.timedelta(days=n * count * (7 if unit == "weeks" else 1))
    months = n * count * (12 if unit == "years" else 1)
    index = anchor.year * 12 + anchor.month - 1 + months
    year, month = divmod(index, 12)
    month += 1
    if not dt.MINYEAR <= year <= dt.MAXYEAR:
        raise OverflowError(year)
    if grid == "end_of_month":
        return month_end(year, month)
    if grid == "quarterly_imm":
        return third_wednesday(year, month)
    return dt.date(year, month, min(anchor.day, calendar.monthrange(year, month)[1]))


def grid_dates(spec: Spec) -> list[dt.date]:
    """Unadjusted grid of a specification by record 008 #3-#6."""
    start, end = dt.date.fromisoformat(spec["start"]), dt.date.fromisoformat(spec["end"])
    count, unit = spec["frequency"]["count"], spec["frequency"]["unit"]
    stub, grid = spec["stub"], spec["grid"]
    front = stub in ("short_front", "long_front")
    anchor, step, target = (end, -1, start) if front else (start, 1, end)
    rolls: list[dt.date] = []
    aligned = False
    n = 1
    while True:
        try:
            date = roll(anchor, count, unit, step * n, grid)
        except OverflowError:
            break  # beyond 9999-12-31, so past the endpoint
        if (date <= start) if front else (date >= end):
            aligned = date == target
            break
        rolls.append(date)
        n += 1
    if stub == "none" and not aligned:
        raise UnalignedError
    # A long stub merges a real residual; the last roll generated borders it.
    if stub in ("long_back", "long_front") and not aligned and rolls:
        rolls.pop()
    interior = sorted(rolls)
    return [start, *interior, end]


def iso(dates: list[dt.date]) -> list[str]:
    """ISO strings of dates."""
    return [d.isoformat() for d in dates]


def spec(
    start: str,
    end: str,
    frequency: tuple[int, str],
    stub: str,
    grid: str = "natural",
    convention: str = "unadjusted",
    calendar_id: str | None = None,
    **lags: int,
) -> Spec:
    """A complete specification in the engine's wire form."""
    count, unit = frequency
    return {
        "start": start,
        "end": end,
        "frequency": {"count": count, "unit": unit},
        "stub": stub,
        "grid": grid,
        "business_day_convention": convention,
        "calendar_id": calendar_id,
        "payment_lag_days": lags.get("payment_lag", 0),
        "fixing_lag_business_days": lags.get("fixing_lag"),
    }


def generated(case_id: str, description: str, reference: str, value: Spec) -> dict[str, Any]:
    """A generation case whose Unadjusted, lag-free payments are the period ends."""
    dates = grid_dates(value)
    expected: dict[str, Any] = {"payment_dates": iso(dates[1:])}
    expected["fixing_dates"] = [] if value["fixing_lag_business_days"] is None else iso(dates[:-1])
    if len(dates) > 2 * SUMMARY + 2:
        expected |= {"count": len(dates), "head": iso(dates[:SUMMARY]), "tail": iso(dates[-SUMMARY:])}
        del expected["payment_dates"], expected["fixing_dates"]
    else:
        expected["dates"] = iso(dates)
    return {"id": case_id, "description": description, "reference": reference, "spec": value, "expected": expected}


def rejected(case_id: str, description: str, reference: str, value: Any, error: str, message: str) -> dict[str, Any]:
    """A generation case the record rejects with ``error`` and a message containing ``message``."""
    return {
        "id": case_id,
        "description": description,
        "reference": reference,
        "spec": value,
        "expected": {"error": error, "message": message},
    }


def restored(case_id: str, description: str, value: Any, message: str | None = None) -> dict[str, Any]:
    """A restored schedule, admitted unchanged or rejected with ``message``."""
    expected = {"accepted": True} if message is None else {"error": "wire", "message": message}
    return {
        "id": case_id,
        "description": description,
        "reference": f"{RECORD} #13",
        "schedule": value,
        "expected": expected,
    }


def limit_cases() -> list[dict[str, Any]]:
    """The 100,000-date ceiling in both directions and with merged long-stub boundaries."""
    origin = dt.date(1, 1, 1)
    reference = f"{RECORD} #11"
    cases = []
    for days, admitted in ((MAX_DATES - 1, True), (MAX_DATES, False)):
        end = (origin + dt.timedelta(days=days)).isoformat()
        for stub in ("none", "short_back", "short_front"):
            value = spec(origin.isoformat(), end, (1, "days"), stub)
            case_id = f"daily_{stub}_{days + 1}_dates"
            description = f"Daily {stub} grid of {days + 1} dates"
            if admitted:
                cases.append(generated(case_id, description, reference, value))
            else:
                cases.append(rejected(case_id, description, reference, value, "validation", "exceeds 100000"))
    # 100,000 regular weekly rolls plus a three-day residual: 100,001 short-stub dates, 100,000 long.
    span = dt.timedelta(days=7 * (MAX_DATES - 1) + 3)
    back = spec(origin.isoformat(), (origin + span).isoformat(), (1, "weeks"), "short_back")
    last = dt.date(2000, 1, 3)
    front = spec((last - span).isoformat(), last.isoformat(), (1, "weeks"), "short_front")
    for value, short, long in ((back, "short_back", "long_back"), (front, "short_front", "long_front")):
        description = "Weekly grid of 100,000 regular rolls and a three-day residual"
        cases.append(
            rejected(f"weekly_{short}_over_limit", description, reference, value, "validation", "exceeds 100000")
        )
        cases.append(generated(f"weekly_{long}_at_limit", description, reference, {**value, "stub": long}))
    return cases


def date_limit_cases() -> list[dict[str, Any]]:
    """Grids finishing at 9999-12-31 without materialising an unrepresentable successor."""
    reference = f"{RECORD} #11"
    rows = [
        ("max_monthly_short_back", "9999-10-15", "9999-12-31", (1, "months"), "short_back", "natural"),
        ("max_monthly_long_back", "9999-10-15", "9999-12-31", (1, "months"), "long_back", "natural"),
        ("max_monthly_none_aligned", "9999-10-15", "9999-12-15", (1, "months"), "none", "natural"),
        ("max_eom_none", "9999-09-30", "9999-12-31", (1, "months"), "none", "end_of_month"),
        ("max_eom_short_front", "9999-11-15", "9999-12-31", (1, "months"), "short_front", "end_of_month"),
        ("max_daily_none", "9999-12-25", "9999-12-31", (1, "days"), "none", "natural"),
        ("max_annual_short_back", "9990-06-30", "9999-12-31", (1, "years"), "short_back", "natural"),
        ("max_annual_long_back", "9990-06-30", "9999-12-31", (1, "years"), "long_back", "natural"),
    ]
    sep = third_wednesday(9999, 9).isoformat()
    rows += [
        ("max_imm_short_back", sep, "9999-12-31", (3, "months"), "short_back", "quarterly_imm"),
        ("max_imm_long_back", sep, "9999-12-31", (3, "months"), "long_back", "quarterly_imm"),
    ]
    return [
        generated(case_id, f"{stub} {grid} grid ending on or near 9999-12-31", reference, spec(s, e, f, stub, grid))
        for case_id, s, e, f, stub, grid in rows
    ]


def imm_front_cases() -> list[dict[str, Any]]:
    """Quarterly IMM grids generated backward from an IMM maturity."""
    reference = f"{RECORD} #6; CME IMM dates"
    rows = [
        ("imm_short_front_3m", "2025-01-15", "2025-12-17", (3, "months"), "short_front"),
        ("imm_long_front_3m", "2025-01-15", "2025-12-17", (3, "months"), "long_front"),
        ("imm_short_front_6m", "2025-01-15", "2026-03-18", (6, "months"), "short_front"),
        ("imm_long_front_6m", "2025-01-15", "2026-03-18", (6, "months"), "long_front"),
        ("imm_aligned_long_front", "2025-03-19", "2025-12-17", (3, "months"), "long_front"),
        ("imm_annual_short_front", "2023-02-01", "2026-06-17", (1, "years"), "short_front"),
    ]
    return [
        generated(
            case_id,
            f"IMM {f[0]}{f[1][0].upper()} {stub} from {s} to {e}",
            reference,
            spec(s, e, f, stub, "quarterly_imm"),
        )
        for case_id, s, e, f, stub in rows
    ]


def calendar_cases() -> list[dict[str, Any]]:
    """Calendar use by role: identity operations classify nothing; required queries propagate errors."""
    reference = f"{RECORD} #8-#10; record 004 coverage"
    early = ("1998-01-15", "2000-01-15", (6, "months"), "none")
    cases = [
        generated(
            "unadjusted_zero_lags_before_target2_coverage",
            "Unadjusted payments and zero fixing lag classify no date before TARGET2 starts",
            reference,
            spec(*early, calendar_id="target2", fixing_lag=0),
        ),
        rejected(
            "following_before_target2_coverage",
            "Following payment needs TARGET2 classification before its 1999-01-04 start",
            reference,
            spec(*early, convention="following", calendar_id="target2"),
            "validation",
            "does not support",
        ),
        rejected(
            "fixing_lag_before_target2_coverage",
            "A positive fixing lag counts TARGET2 business days before its start",
            reference,
            spec(*early, calendar_id="target2", fixing_lag=1),
            "validation",
            "does not support",
        ),
        rejected(
            "unknown_calendar_with_identity_operations",
            "A supplied calendar identifier is resolved strictly even when unused",
            reference,
            spec("2025-01-15", "2025-07-15", (6, "months"), "none", calendar_id="no_such_calendar"),
            "calendar_not_found",
            "no_such_calendar",
        ),
        rejected(
            "unknown_joint_member",
            "Every joint calendar member is resolved strictly",
            reference,
            spec(
                "2025-01-15",
                "2025-07-15",
                (6, "months"),
                "none",
                convention="following",
                calendar_id="target2+no_such_calendar",
            ),
            "calendar_not_found",
            "no_such_calendar",
        ),
    ]
    return cases


def rejection_cases() -> list[dict[str, Any]]:
    """Specifications the record rejects."""
    base = spec("2025-01-15", "2025-07-15", (3, "months"), "none")
    rows: list[tuple[str, str, str, Any, str, str]] = [
        (
            "none_unaligned_quarterly",
            "None stub with 15 Sep not on the 3M grid from 15 Jan",
            "#4",
            spec("2025-01-15", "2025-09-15", (3, "months"), "none"),
            "non_integer_tenor",
            "",
        ),
        (
            "none_shorter_than_frequency",
            "None stub over five days of a 1M grid",
            "#4",
            spec("2025-01-15", "2025-01-20", (1, "months"), "none"),
            "non_integer_tenor",
            "",
        ),
        (
            "eom_none_midmonth_start",
            "EOM with a mid-month regular start",
            "#5",
            spec("2025-01-15", "2025-03-31", (1, "months"), "none", "end_of_month"),
            "validation",
            "start 2025-01-15",
        ),
        (
            "eom_short_back_midmonth_start",
            "EOM back stub anchored on a mid-month start",
            "#5",
            spec("2025-01-15", "2025-03-31", (1, "months"), "short_back", "end_of_month"),
            "validation",
            "start 2025-01-15",
        ),
        (
            "eom_short_front_midmonth_end",
            "EOM front stub anchored on a mid-month end",
            "#5",
            spec("2025-01-31", "2025-03-15", (1, "months"), "short_front", "end_of_month"),
            "validation",
            "end 2025-03-15",
        ),
        (
            "eom_none_midmonth_end",
            "EOM none requires a month-end maturity",
            "#5",
            spec("2025-01-31", "2025-03-15", (1, "months"), "none", "end_of_month"),
            "validation",
            "end 2025-03-15",
        ),
        (
            "eom_weekly",
            "EOM permits only month and year frequencies",
            "#5",
            spec("2025-01-31", "2025-03-31", (1, "weeks"), "short_back", "end_of_month"),
            "validation",
            "",
        ),
        (
            "imm_short_back_off_cycle_start",
            "IMM back stub from an off-cycle start",
            "#6",
            spec("2025-01-15", "2025-12-17", (3, "months"), "short_back", "quarterly_imm"),
            "validation",
            "start 2025-01-15",
        ),
        (
            "imm_none_off_cycle_end",
            "IMM none with an off-cycle maturity",
            "#6",
            spec("2025-03-19", "2025-12-15", (3, "months"), "none", "quarterly_imm"),
            "validation",
            "end 2025-12-15",
        ),
        (
            "imm_monthly",
            "IMM requires a multiple of three months",
            "#6",
            spec("2025-03-19", "2025-12-17", (1, "months"), "short_back", "quarterly_imm"),
            "invalid_tenor",
            "whole number of quarters",
        ),
        (
            "imm_two_months",
            "IMM rejects a two-month frequency",
            "#6",
            spec("2025-03-19", "2025-12-17", (2, "months"), "short_back", "quarterly_imm"),
            "invalid_tenor",
            "whole number of quarters",
        ),
        (
            "imm_weekly",
            "IMM rejects a weekly frequency",
            "#6",
            spec("2025-03-19", "2025-12-17", (13, "weeks"), "short_back", "quarterly_imm"),
            "invalid_tenor",
            "whole number of quarters",
        ),
        (
            "equal_endpoints",
            "Equal endpoints are not a schedule",
            "#2",
            {**base, "end": base["start"]},
            "invalid_date_range",
            "",
        ),
        (
            "reversed_endpoints",
            "Reversed endpoints",
            "#2",
            {**base, "start": base["end"], "end": base["start"]},
            "invalid_date_range",
            "",
        ),
        (
            "negative_payment_lag",
            "Payment lag below zero",
            "#9",
            {**base, "calendar_id": "weekends_only", "payment_lag_days": -1},
            "validation",
            "non-negative",
        ),
        (
            "negative_fixing_lag",
            "Fixing lag below zero",
            "#10",
            {**base, "calendar_id": "weekends_only", "fixing_lag_business_days": -1},
            "validation",
            "non-negative",
        ),
        (
            "payment_lag_without_calendar",
            "Unadjusted with a positive payment lag and no calendar",
            "#8",
            {**base, "payment_lag_days": 1},
            "validation",
            "requires a holiday calendar",
        ),
        (
            "fixing_lag_without_calendar",
            "Unadjusted with a positive fixing lag and no calendar",
            "#8",
            {**base, "fixing_lag_business_days": 1},
            "validation",
            "requires a holiday calendar",
        ),
        (
            "following_without_calendar",
            "An adjusting convention needs a calendar",
            "#8",
            {**base, "business_day_convention": "following"},
            "validation",
            "needs a calendar",
        ),
        (
            "zero_frequency",
            "A zero-count frequency",
            "#2",
            {**base, "frequency": {"count": 0, "unit": "months"}},
            "wire",
            "",
        ),
        (
            "missing_stub",
            "The stub choice is required",
            "#2",
            {k: v for k, v in base.items() if k != "stub"},
            "wire",
            "missing field `stub`",
        ),
        (
            "missing_grid",
            "The grid choice is required",
            "#2",
            {k: v for k, v in base.items() if k != "grid"},
            "wire",
            "missing field `grid`",
        ),
        (
            "missing_convention",
            "The payment convention is required",
            "#2",
            {k: v for k, v in base.items() if k != "business_day_convention"},
            "wire",
            "missing field `business_day_convention`",
        ),
        (
            "retired_cds_mode",
            "The removed CDS mode is an unknown field",
            "#7",
            {**base, "cds_imm": True},
            "wire",
            "unknown field `cds_imm`",
        ),
        (
            "retired_error_policy",
            "The removed error policy is an unknown field",
            "#12",
            {**base, "error_policy": "graceful_empty"},
            "wire",
            "unknown field `error_policy`",
        ),
        (
            "lag_beyond_i32",
            "A lag beyond i32::MAX",
            "#9",
            {**base, "calendar_id": "weekends_only", "payment_lag_days": 2**31},
            "wire",
            "",
        ),
    ]
    return [
        rejected(case_id, description, f"{RECORD} {clause}", value, error, message)
        for case_id, description, clause, value, error, message in rows
    ]


def restore_cases() -> list[dict[str, Any]]:
    """Stored schedules: shape admission without regeneration."""
    weekend = ["2025-01-03", "2025-01-04", "2025-01-05", "2025-01-06"]
    monday = ["2025-01-06"] * 3

    def schedule(dates: list[str], payments: list[str], fixings: list[str]) -> dict[str, list[str]]:
        return {"dates": dates, "payment_dates": payments, "fixing_dates": fixings}

    def drop(key: str) -> dict[str, list[str]]:
        return {k: v for k, v in schedule(weekend, monday, []).items() if k != key}

    rows: list[tuple[str, str, Any, str | None]] = [
        (
            "collisions_kept",
            "Colliding payment and fixing dates stay one per period",
            schedule(weekend, monday, ["2025-01-03", "2025-01-06", "2025-01-06"]),
            None,
        ),
        ("no_fixing_series", "An empty fixing array is the omitted series", schedule(weekend, monday, []), None),
        ("single_date", "One grid date is not a schedule", schedule(weekend[:1], [], []), "at least two"),
        (
            "duplicate_date",
            "Grid dates must strictly increase",
            schedule(["2025-01-03", "2025-01-03"], ["2025-01-03"], []),
            "strictly increasing",
        ),
        (
            "backward_date",
            "A backward grid date",
            schedule(["2025-01-06", "2025-01-03"], ["2025-01-03"], []),
            "strictly increasing",
        ),
        ("short_payments", "One payment date per period", schedule(weekend, monday[:2], []), "payment dates"),
        (
            "partial_fixings",
            "No fixing dates or one per period",
            schedule(weekend, monday, ["2025-01-03"]),
            "fixing dates",
        ),
        ("missing_fixing_array", "All three arrays are required", drop("fixing_dates"), "missing field `fixing_dates`"),
        (
            "missing_payment_array",
            "All three arrays are required",
            drop("payment_dates"),
            "missing field `payment_dates`",
        ),
        (
            "unknown_field",
            "Retired warning carriers are unknown fields",
            {**schedule(weekend, monday, []), "warnings": []},
            "unknown field `warnings`",
        ),
        (
            "impossible_date",
            "An impossible calendar date",
            schedule(["2025-02-27", "2025-02-30"], ["2025-02-30"], []),
            "",
        ),
    ]
    return [restored(case_id, description, value, message) for case_id, description, value, message in rows]


def cases() -> list[dict[str, Any]]:
    """Every reference case."""
    groups: list[Callable[[], list[dict[str, Any]]]] = [
        imm_front_cases,
        date_limit_cases,
        limit_cases,
        calendar_cases,
        rejection_cases,
        restore_cases,
    ]
    return [case for group in groups for case in group()]


def suite() -> dict[str, Any]:
    """The complete fixture document."""
    return {
        "meta": {
            "suite_id": "schedule_formula",
            "description": (
                "Schedule grids, rejections and restored shapes from the accepted CORE-CONVENTIONS-008 rules: "
                "backward quarterly IMM grids, grids at the 9999-12-31 date limit, the 100,000-date ceiling, "
                "calendar use by role, rejected specifications and restored schedule shapes."
            ),
            "reference_source": {
                "name": "CORE-CONVENTIONS-008 schedule rules",
                "notes": "Generated by goldens/generators/academic/schedule_formula_reference.py.",
            },
            "generated": {
                "at": f"{GENERATED}T00:00:00Z",
                "by": "goldens/generators/academic/schedule_formula_reference.py",
                "command": "uv run --no-sync python goldens/generators/academic/schedule_formula_reference.py --write",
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
