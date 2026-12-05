"""Regenerate ``data/schedule_quantlib.json`` by running QuantLib's ``Schedule``.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/golden/generate_schedule_quantlib.py

Each case is a Finstack ``ScheduleSpec`` and the QuantLib schedule that
describes the same coupon leg. Two QuantLib schedules are built per case:

- the raw grid, on ``NullCalendar`` with ``Unadjusted``, which must equal
  Finstack's unadjusted ``dates``;
- the paid schedule, on the QuantLib calendar matching the Finstack calendar
  (pinned by ``calendar_quantlib.json``) with the case's convention for every
  date, whose dates after the first must equal Finstack's ``payment_dates``.

The Finstack stub policies map to QuantLib's generation rules:

- ``none`` and ``short_back``: ``Forward``;
- ``short_front``: ``Backward``;
- ``long_front``: ``Backward`` with ``firstDate`` on the second regular roll;
- ``long_back``: ``Forward`` with ``nextToLastDate`` on the second-to-last
  regular roll.

QuantLib has no long-stub rule of its own: it forms a long stub only from an
explicit ``firstDate`` or ``nextToLastDate``. Those dates are read from the
short-stub QuantLib schedule of the same leg, so they come from QuantLib, not
from Finstack.

Grids map to ``endOfMonth`` (``end_of_month``) and the ``ThirdWednesday``
rule (``quarterly_imm``). QuantLib's ``ThirdWednesday`` rule rolls forward
only, so IMM cases use ``none`` or ``short_back``. End-of-month cases with an
adjusting convention use Modified Following: QuantLib then moves each
month-end to the calendar's last business day, which Modified Following of a
calendar month-end also gives.
"""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path
from typing import Any

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "data" / "schedule_quantlib.json"

US = ql.UnitedStates
CALENDARS = {
    "target2": ql.TARGET(),
    "usny": US(US.FederalReserve),
    "gblo": ql.UnitedKingdom(ql.UnitedKingdom.Settlement),
}
CONVENTIONS = {
    "following": ql.Following,
    "modified_following": ql.ModifiedFollowing,
    "preceding": ql.Preceding,
    "unadjusted": ql.Unadjusted,
}
UNITS = {"days": ql.Days, "weeks": ql.Weeks, "months": ql.Months, "years": ql.Years}

# Each case: id, description, start, end, frequency as count and unit, stub, grid, convention, calendar.
CASES: list[tuple[str, str, str, str, tuple[int, str], str, str, str, str]] = [
    (
        "quarterly_5y_no_stub",
        "Five-year quarterly leg with no stub, Modified Following on TARGET2",
        "2025-03-17",
        "2030-03-17",
        (3, "months"),
        "none",
        "natural",
        "modified_following",
        "target2",
    ),
    (
        "semiannual_short_front",
        "Semiannual leg with a short first period, Modified Following on the NY Fed calendar",
        "2025-01-10",
        "2030-06-15",
        (6, "months"),
        "short_front",
        "natural",
        "modified_following",
        "usny",
    ),
    (
        "semiannual_long_front",
        "Semiannual leg with a long first period, Modified Following on the NY Fed calendar",
        "2025-01-10",
        "2030-06-15",
        (6, "months"),
        "long_front",
        "natural",
        "modified_following",
        "usny",
    ),
    (
        "quarterly_short_back",
        "Quarterly leg with a short final period, Following on London",
        "2025-01-10",
        "2027-11-20",
        (3, "months"),
        "short_back",
        "natural",
        "following",
        "gblo",
    ),
    (
        "quarterly_long_back",
        "Quarterly leg with a long final period, Following on London",
        "2025-01-10",
        "2027-11-20",
        (3, "months"),
        "long_back",
        "natural",
        "following",
        "gblo",
    ),
    (
        "semiannual_backward_from_aug31",
        "Backward semiannual rolls from 31 August keep the 31st after February",
        "2024-11-15",
        "2029-08-31",
        (6, "months"),
        "short_front",
        "natural",
        "preceding",
        "usny",
    ),
    (
        "annual_forward_from_feb29",
        "Annual rolls from 29 February clamp to the 28th and return to the 29th in leap years",
        "2024-02-29",
        "2032-06-30",
        (1, "years"),
        "short_back",
        "natural",
        "modified_following",
        "target2",
    ),
    (
        "monthly_end_of_month",
        "Monthly end-of-month leg from 31 January, Modified Following on the NY Fed calendar",
        "2025-01-31",
        "2027-01-31",
        (1, "months"),
        "none",
        "end_of_month",
        "modified_following",
        "usny",
    ),
    (
        "semiannual_end_of_month_from_feb29",
        "Semiannual end-of-month leg anchored on 29 February",
        "2024-02-29",
        "2029-02-28",
        (6, "months"),
        "none",
        "end_of_month",
        "modified_following",
        "target2",
    ),
    (
        "quarterly_end_of_month_short_front",
        "Quarterly end-of-month leg with a short first period",
        "2025-03-10",
        "2030-06-30",
        (3, "months"),
        "short_front",
        "end_of_month",
        "modified_following",
        "gblo",
    ),
    (
        "quarterly_imm_no_stub",
        "Quarterly IMM leg between two IMM dates",
        "2025-03-19",
        "2030-03-20",
        (3, "months"),
        "none",
        "quarterly_imm",
        "modified_following",
        "usny",
    ),
    (
        "quarterly_imm_short_back",
        "Quarterly IMM leg from an IMM date to an off-cycle maturity",
        "2025-06-18",
        "2027-05-14",
        (3, "months"),
        "short_back",
        "quarterly_imm",
        "following",
        "target2",
    ),
    (
        "weekly_no_stub",
        "Weekly leg with no stub",
        "2025-01-06",
        "2025-06-30",
        (1, "weeks"),
        "none",
        "natural",
        "following",
        "usny",
    ),
    (
        "twenty_eight_day_short_back",
        "28-day leg with a short final period",
        "2025-01-02",
        "2025-12-31",
        (28, "days"),
        "short_back",
        "natural",
        "modified_following",
        "target2",
    ),
]


def ql_date(iso: str) -> ql.Date:
    """QuantLib date from an ISO string."""
    day = dt.date.fromisoformat(iso)
    return ql.Date(day.day, day.month, day.year)


def iso(date: ql.Date) -> str:
    """ISO string from a QuantLib date."""
    return dt.date(date.year(), date.month(), date.dayOfMonth()).isoformat()


def ql_schedule(case: dict[str, Any], calendar: ql.Calendar, convention: int) -> list[str]:
    """QuantLib schedule of a case on ``calendar`` with ``convention`` for every date."""
    stub, grid = case["stub"], case["grid"]
    tenor = ql.Period(case["frequency"]["count"], UNITS[case["frequency"]["unit"]])
    if grid == "quarterly_imm":
        rule = ql.DateGeneration.ThirdWednesday
    elif stub in ("short_front", "long_front"):
        rule = ql.DateGeneration.Backward
    else:
        rule = ql.DateGeneration.Forward
    first, next_to_last = ql.Date(), ql.Date()
    if stub in ("long_front", "long_back"):
        short = "short_front" if stub == "long_front" else "short_back"
        regular = ql_schedule({**case, "stub": short}, ql.NullCalendar(), ql.Unadjusted)
        if stub == "long_front":
            first = ql_date(regular[2])
        else:
            next_to_last = ql_date(regular[-3])
    schedule = ql.Schedule(
        ql_date(case["start"]),
        ql_date(case["end"]),
        tenor,
        calendar,
        convention,
        convention,
        rule,
        grid == "end_of_month",
        first,
        next_to_last,
    )
    return [iso(d) for d in schedule]


def build_case(raw: tuple[str, str, str, str, tuple[int, str], str, str, str, str]) -> dict[str, Any]:
    """One fixture case: the Finstack spec and the QuantLib dates it must reproduce."""
    case_id, description, start, end, (count, unit), stub, grid, convention, calendar_id = raw
    spec = {
        "start": start,
        "end": end,
        "frequency": {"count": count, "unit": unit},
        "stub": stub,
        "grid": grid,
        "business_day_convention": convention,
        "calendar_id": calendar_id,
        "payment_lag_days": 0,
        "fixing_lag_business_days": None,
    }
    paid = ql_schedule(spec, CALENDARS[calendar_id], CONVENTIONS[convention])
    return {
        "id": case_id,
        "description": description,
        "spec": spec,
        "dates": ql_schedule(spec, ql.NullCalendar(), ql.Unadjusted),
        "payment_dates": paid[1:],
    }


def main() -> None:
    """Write the regenerated fixture."""
    suite = {
        "meta": {
            "suite_id": "schedule_quantlib_parity",
            "description": (
                "Coupon schedules generated by Finstack's ScheduleSpec against QuantLib's Schedule: the "
                "unadjusted grid and the adjusted payment dates of each leg."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_schedule_quantlib.py in this directory.",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "finstack-quant/core/tests/golden/generate_schedule_quantlib.py",
                "command": "uv run --no-sync python finstack-quant/core/tests/golden/generate_schedule_quantlib.py",
            },
            "status": "provisional",
            "schema_version": 1,
        },
        "cases": [build_case(raw) for raw in CASES],
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
