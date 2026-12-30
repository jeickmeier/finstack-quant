"""Regenerate ``data/schedule_quantlib.json`` by running QuantLib's ``Schedule``.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/golden/generate_schedule_quantlib.py

Each case is a Finstack ``ScheduleSpec`` and the QuantLib dates of the same
coupon leg:

- ``dates``: QuantLib's ``Schedule`` on ``NullCalendar`` with ``Unadjusted``,
  which must equal Finstack's unadjusted grid;
- ``payment_dates``: each period end adjusted with the case convention on the
  QuantLib calendar matching the Finstack calendar (pinned by
  ``calendar_quantlib.json``), then advanced by the payment lag in business
  days, as QuantLib's coupon legs set payment dates;
- ``fixing_dates``: each period start adjusted the same way, then moved back
  by the fixing lag, as ``IborCoupon::fixingDate`` does; empty when the case
  has no fixing lag.

Payment and fixing dates are taken per period rather than from QuantLib's
adjusted ``Schedule``, which drops a date that adjusts onto its neighbour;
Finstack keeps one payment per period, so colliding payments stay.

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
only, so IMM cases use back stubs; front-stub IMM grids are derived in
``goldens/generators/academic/schedule_formula_reference.py``. A long stub merges
only a genuine residual: when QuantLib marks the short schedule's stub period
regular, or the leg has a single period, the short schedule is kept.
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
    "weekends_only": ql.WeekendsOnly(),
}
CONVENTIONS = {
    "following": ql.Following,
    "modified_following": ql.ModifiedFollowing,
    "preceding": ql.Preceding,
    "unadjusted": ql.Unadjusted,
}


def leg(
    case_id: str,
    description: str,
    start: str,
    end: str,
    frequency: tuple[int, str],
    stub: str,
    grid: str,
    convention: str,
    calendar: str | None,
    *,
    payment_lag: int = 0,
    fixing_lag: int | None = None,
) -> dict[str, Any]:
    """One leg: the Finstack specification fields of a case."""
    count, unit = frequency
    return {
        "id": case_id,
        "description": description,
        "spec": {
            "start": start,
            "end": end,
            "frequency": {"count": count, "unit": unit},
            "stub": stub,
            "grid": grid,
            "business_day_convention": convention,
            "calendar_id": calendar,
            "payment_lag_days": payment_lag,
            "fixing_lag_business_days": fixing_lag,
        },
    }


UNITS = {"days": ql.Days, "weeks": ql.Weeks, "months": ql.Months, "years": ql.Years}

# Each case: id, description, start, end, frequency as count and unit, stub, grid,
# convention, calendar (None for none) and optional payment and fixing lags.
CASES: list[dict[str, Any]] = [
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    leg(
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
    # Record 008 boundary examples, explicit Unadjusted payments without a calendar.
    leg(
        "record_monthly_none_from_jan31",
        "1M from 31 January rolls from the anchor, not the clamped date",
        "2025-01-31",
        "2025-04-30",
        (1, "months"),
        "none",
        "natural",
        "unadjusted",
        None,
    ),
    *(
        leg(
            f"record_quarterly_{stub}",
            f"3M 15 January to 15 September, {stub} stub",
            "2025-01-15",
            "2025-09-15",
            (3, "months"),
            stub,
            "natural",
            "unadjusted",
            None,
        )
        for stub in ("short_back", "long_back", "short_front", "long_front")
    ),
    *(
        leg(
            f"record_aligned_{stub}",
            f"3M grid already aligned to the {stub} anchor keeps every boundary",
            "2025-01-15",
            "2025-10-15",
            (3, "months"),
            stub,
            "natural",
            "unadjusted",
            None,
        )
        for stub in ("long_back", "long_front")
    ),
    *(
        leg(
            f"record_monthly_{stub}_from_apr30",
            f"1M generated backward from 30 April, {stub} stub",
            "2025-01-31",
            "2025-04-30",
            (1, "months"),
            stub,
            "natural",
            "unadjusted",
            None,
        )
        for stub in ("short_front", "long_front")
    ),
    *(
        leg(
            f"record_sub_period_{stub}",
            f"Term shorter than 1M with {stub}: the two endpoints",
            "2025-01-15",
            "2025-01-20",
            (1, "months"),
            stub,
            "natural",
            "unadjusted",
            None,
        )
        for stub in ("short_back", "long_back", "short_front", "long_front")
    ),
    leg(
        "record_eom_none_from_feb28",
        "EOM 1M from 28 February snaps every roll to the month-end",
        "2025-02-28",
        "2025-04-30",
        (1, "months"),
        "none",
        "end_of_month",
        "unadjusted",
        None,
    ),
    *(
        leg(
            f"record_eom_{stub}_to_mar31",
            f"EOM 1M backward from 31 March, {stub} stub from 15 January",
            "2025-01-15",
            "2025-03-31",
            (1, "months"),
            stub,
            "end_of_month",
            "unadjusted",
            None,
        )
        for stub in ("short_front", "long_front")
    ),
    *(
        leg(
            f"eom_{stub}_from_feb29",
            f"EOM 3M forward from 29 February 2024 to an off-grid end, {stub} stub",
            "2024-02-29",
            "2025-01-15",
            (3, "months"),
            stub,
            "end_of_month",
            "unadjusted",
            None,
        )
        for stub in ("short_back", "long_back")
    ),
    leg(
        "record_imm_none_2025",
        "Quarterly IMM 3M between two IMM dates of 2025",
        "2025-03-19",
        "2025-12-17",
        (3, "months"),
        "none",
        "quarterly_imm",
        "unadjusted",
        None,
    ),
    leg(
        "record_imm_semiannual_short_back",
        "Quarterly IMM 6M from March: the start month sets the phase",
        "2025-03-19",
        "2026-01-15",
        (6, "months"),
        "short_back",
        "quarterly_imm",
        "unadjusted",
        None,
    ),
    leg(
        "imm_long_back",
        "Quarterly IMM 3M with a long final period to an off-cycle maturity",
        "2025-06-18",
        "2027-05-14",
        (3, "months"),
        "long_back",
        "quarterly_imm",
        "following",
        "target2",
    ),
    leg(
        "record_natural_twentieths",
        "Explicit Natural 3M on the twentieth, no start backshift",
        "2024-12-20",
        "2025-12-20",
        (3, "months"),
        "none",
        "natural",
        "unadjusted",
        None,
    ),
    # Payment adjustment then payment lag, and fixing lag from the adjusted start.
    leg(
        "record_payment_lag_after_following",
        "End Saturday 11 January: Following to Monday, then one business day",
        "2025-01-04",
        "2025-01-11",
        (1, "weeks"),
        "none",
        "natural",
        "following",
        "weekends_only",
        payment_lag=1,
    ),
    *(
        leg(
            f"record_fixing_lag_{lag}_from_sunday",
            f"Start Sunday 12 January, Unadjusted, fixing lag {lag}",
            "2025-01-12",
            "2025-01-19",
            (1, "weeks"),
            "none",
            "natural",
            "unadjusted",
            "weekends_only",
            fixing_lag=lag,
        )
        for lag in (0, 1)
    ),
    leg(
        "record_unadjusted_payment_lag_with_calendar",
        "Unadjusted payment with a positive lag counts on the calendar",
        "2025-01-04",
        "2025-01-11",
        (1, "weeks"),
        "none",
        "natural",
        "unadjusted",
        "weekends_only",
        payment_lag=2,
    ),
    leg(
        "record_daily_payment_collisions",
        "Daily grid over a weekend: three periods all paid on Monday",
        "2025-01-03",
        "2025-01-06",
        (1, "days"),
        "none",
        "natural",
        "following",
        "weekends_only",
        fixing_lag=0,
    ),
    leg(
        "preceding_payment_before_raw_end",
        "Preceding puts a Saturday maturity's payment before the raw end",
        "2025-01-31",
        "2025-05-31",
        (1, "months"),
        "none",
        "natural",
        "preceding",
        "gblo",
        fixing_lag=0,
    ),
    leg(
        "quarterly_usny_two_day_lags",
        "Quarterly NY Fed leg with two-day payment and fixing lags",
        "2025-01-15",
        "2027-01-15",
        (3, "months"),
        "none",
        "natural",
        "modified_following",
        "usny",
        payment_lag=2,
        fixing_lag=2,
    ),
    leg(
        "semiannual_target2_from_christmas",
        "Semiannual TARGET2 leg starting on Christmas: reset adjusts before the lag",
        "2025-12-25",
        "2027-12-25",
        (6, "months"),
        "none",
        "natural",
        "modified_following",
        "target2",
        payment_lag=1,
        fixing_lag=2,
    ),
    leg(
        "monthly_eom_lags_over_year_end",
        "Monthly EOM leg on London with lags across the year end",
        "2025-09-30",
        "2026-03-31",
        (1, "months"),
        "none",
        "end_of_month",
        "modified_following",
        "gblo",
        payment_lag=2,
        fixing_lag=5,
    ),
    leg(
        "quarterly_joint_gblo_target2",
        "Quarterly leg on the joint London and TARGET2 calendar with lags",
        "2025-01-17",
        "2026-04-17",
        (3, "months"),
        "short_back",
        "natural",
        "modified_following",
        "gblo+target2",
        payment_lag=2,
        fixing_lag=2,
    ),
    leg(
        "weekly_long_front_with_lags",
        "Weekly leg with a long first period and lags on the NY Fed calendar",
        "2025-03-03",
        "2025-05-30",
        (1, "weeks"),
        "long_front",
        "natural",
        "following",
        "usny",
        payment_lag=1,
        fixing_lag=1,
    ),
]


def ql_date(iso: str) -> ql.Date:
    """QuantLib date from an ISO string."""
    day = dt.date.fromisoformat(iso)
    return ql.Date(day.day, day.month, day.year)


def iso(date: ql.Date) -> str:
    """ISO string from a QuantLib date."""
    return dt.date(date.year(), date.month(), date.dayOfMonth()).isoformat()


def ql_calendar(calendar_id: str | None) -> ql.Calendar:
    """QuantLib calendar matching a Finstack calendar identifier."""
    if calendar_id is None:
        return ql.NullCalendar()
    members = [CALENDARS[member] for member in calendar_id.split("+")]
    if len(members) == 1:
        return members[0]
    return ql.JointCalendar(members[0], members[1], ql.JoinHolidays)


def ql_schedule(spec: dict[str, Any]) -> ql.Schedule:
    """QuantLib's unadjusted schedule of a leg on ``NullCalendar``."""
    stub, grid = spec["stub"], spec["grid"]
    tenor = ql.Period(spec["frequency"]["count"], UNITS[spec["frequency"]["unit"]])
    if grid == "quarterly_imm":
        rule = ql.DateGeneration.ThirdWednesday
    elif stub in ("short_front", "long_front"):
        rule = ql.DateGeneration.Backward
    else:
        rule = ql.DateGeneration.Forward
    first, next_to_last = ql.Date(), ql.Date()
    if stub in ("long_front", "long_back"):
        short = ql_schedule({**spec, "stub": "short_front" if stub == "long_front" else "short_back"})
        periods = len(short) - 1
        # Merge only a genuine residual: an aligned or single-period leg stays as it is.
        if periods >= 2 and stub == "long_front" and not short.isRegular(1):
            first = short[2]
        if periods >= 2 and stub == "long_back" and not short.isRegular(periods):
            next_to_last = short[periods - 2]
    return ql.Schedule(
        ql_date(spec["start"]),
        ql_date(spec["end"]),
        tenor,
        ql.NullCalendar(),
        ql.Unadjusted,
        ql.Unadjusted,
        rule,
        grid == "end_of_month",
        first,
        next_to_last,
    )


def build_case(case: dict[str, Any]) -> dict[str, Any]:
    """One fixture case: the Finstack spec and the QuantLib dates it must reproduce.

    Payment dates follow QuantLib's coupon legs: each unadjusted period end is
    adjusted with the case convention, then advanced by the payment lag in
    business days. Fixing dates follow ``IborCoupon::fixingDate``: each
    period start is adjusted, then moved back by the fixing lag. A zero lag
    keeps the adjusted date, since ``Calendar::advance`` by zero days would
    roll it Following.
    """
    spec = case["spec"]
    calendar = ql_calendar(spec["calendar_id"])
    convention = CONVENTIONS[spec["business_day_convention"]]
    grid = list(ql_schedule(spec))

    def shifted(date: ql.Date, lag: int) -> str:
        adjusted = calendar.adjust(date, convention)
        return iso(adjusted if lag == 0 else calendar.advance(adjusted, lag, ql.Days))

    fixing_lag = spec["fixing_lag_business_days"]
    return {
        **case,
        "dates": [iso(d) for d in grid],
        "payment_dates": [shifted(d, spec["payment_lag_days"]) for d in grid[1:]],
        "fixing_dates": [] if fixing_lag is None else [shifted(d, -fixing_lag) for d in grid[:-1]],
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
        "cases": [build_case(case) for case in CASES],
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
