"""Regenerate ``data/fx_forward_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/golden/generate_fx_forward_quantlib.py

Each case is an FX forward value date from an open spot date on one final
settlement calendar, for ``fx_forward_date`` (record CORE-CONVENTIONS-011
#7-#10). QuantLib computes every expected date:

- Without business month-end preservation the value date is
  ``calendar.adjust(spot + tenor, convention)``: the raw target is the spot plus
  calendar days or weeks, or plus months or years clamped to the month end, and
  is rolled once.
- With preservation, for month and year tenors only, the value date is
  ``calendar.advance(spot, tenor, convention, endOfMonth=True)``. QuantLib's
  ``advance`` moves a spot that is the last business day of its month
  (``Calendar.isEndOfMonth``) to the last business day of the target month
  (``Calendar.endOfMonth``) and adjusts any other spot like the natural branch.
  With ``Unadjusted`` QuantLib's ``advance`` instead tests the calendar month
  end (``Date.isEndOfMonth``) and returns the calendar month end, which record
  #9 removes. Those rows use the same two QuantLib calls ``advance`` makes for
  every other convention: ``Calendar.endOfMonth(spot + tenor)`` when
  ``Calendar.isEndOfMonth(spot)``, and the unadjusted ``spot + tenor``
  otherwise.

Spots are the last and second-to-last business days of every month in 2024
and 2025, so each month has a business month-end spot (which need not be the
calendar month end) and a spot that is not one. The calendars are ``target2``
and the joint ``target2+usny``, paired with QuantLib ``TARGET()`` and
``JointCalendar(TARGET(), UnitedStates(FederalReserve))``; the
``calendar_quantlib.json`` suite pins both members to those QuantLib calendars.

A third case, ``bespoke``, is a weekends-only QuantLib ``BespokeCalendar`` with
29-30 September 2025 and all of November 2025 added as holidays; the test
rebuilds the same closures as its own calendar. Its spots are the last two
business days of August, September, October and December 2025, so a preserved month end lands on
26 September, a preserved target month is wholly closed, and a natural roll
out of the closed month reaches December.

Record #10 admits only an open result strictly after spot, and a preserved
month end must stay in its target month. Where QuantLib's date is closed (an
``Unadjusted`` target on a holiday), not after spot (``Preceding`` collapsing
onto spot) or, with preservation, outside the target month (QuantLib's
``endOfMonth`` falls back into the previous month when the whole target month
is closed, for a spot on its business month end), the row's ``expected`` is ``null`` and ``fx_forward_date`` must
fail.
"""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "data" / "fx_forward_quantlib.json"
YEARS = (2024, 2025)

# Finstack calendar id -> (QuantLib label, QuantLib calendar).
CALENDARS = {
    "target2": ("TARGET()", ql.TARGET()),
    "target2+usny": (
        "JointCalendar(TARGET(), UnitedStates(FederalReserve))",
        ql.JointCalendar(ql.TARGET(), ql.UnitedStates(ql.UnitedStates.FederalReserve)),
    ),
}
BESPOKE_HOLIDAYS = [
    dt.date(2025, 9, 29),
    dt.date(2025, 9, 30),
    *(dt.date(2025, 11, day) for day in range(1, 31)),
]
BESPOKE_MONTHS = [(2025, month) for month in range(8, 13)]


def bespoke_calendar() -> ql.Calendar:
    """Weekends-only calendar closed on ``BESPOKE_HOLIDAYS``."""
    calendar = ql.BespokeCalendar("fx-forward-bespoke")
    calendar.addWeekend(ql.Saturday)
    calendar.addWeekend(ql.Sunday)
    for day in BESPOKE_HOLIDAYS:
        calendar.addHoliday(ql.Date(day.day, day.month, day.year))
    return calendar


CONVENTIONS = {
    "unadjusted": ql.Unadjusted,
    "following": ql.Following,
    "modified_following": ql.ModifiedFollowing,
    "preceding": ql.Preceding,
    "modified_preceding": ql.ModifiedPreceding,
}
TENORS = {
    "1D": ql.Period(1, ql.Days),
    "1W": ql.Period(1, ql.Weeks),
    "1M": ql.Period(1, ql.Months),
    "3M": ql.Period(3, ql.Months),
    "1Y": ql.Period(1, ql.Years),
}
MONTH_TENORS = {"1M", "3M", "1Y"}


def to_iso(date: ql.Date) -> str:
    """ISO text of a QuantLib date."""
    return dt.date(date.year(), date.month(), date.dayOfMonth()).isoformat()


def spots(calendar: ql.Calendar, months: list[tuple[int, int]]) -> list[ql.Date]:
    """The last and second-to-last business days of each ``(year, month)`` with any."""
    result = []
    for year, month in months:
        last = calendar.endOfMonth(ql.Date(1, month, year))
        result.extend(
            day for day in (calendar.advance(last, -1, ql.Days), last) if (day.year(), day.month()) == (year, month)
        )
    return result


def rows(calendar: ql.Calendar, months: list[tuple[int, int]]) -> list[list[object]]:
    """``[spot, tenor, convention, preserve, expected]`` rows for one calendar."""
    out: list[list[object]] = []
    for spot in spots(calendar, months):
        for tenor, period in TENORS.items():
            for name, convention in CONVENTIONS.items():
                for preserve in (False, True) if tenor in MONTH_TENORS else (False,):
                    target = spot + period
                    business_eom = preserve and calendar.isEndOfMonth(spot)
                    if not preserve:
                        value = calendar.adjust(target, convention)
                    elif convention != ql.Unadjusted:
                        value = calendar.advance(spot, period, convention, True)
                    elif business_eom:
                        value = calendar.endOfMonth(target)
                    else:
                        value = target
                    admitted = (
                        calendar.isBusinessDay(value)
                        and value > spot
                        and (not business_eom or (value.year(), value.month()) == (target.year(), target.month()))
                    )
                    out.append([to_iso(spot), tenor, name, preserve, to_iso(value) if admitted else None])
    return out


def main() -> None:
    """Write the regenerated fixture."""
    suite = {
        "meta": {
            "suite_id": "fx_forward_quantlib_parity",
            "description": (
                "FX forward value dates from the last two business days of each month of 2024-2025 "
                "(August-December 2025 on the bespoke calendar), "
                "computed by QuantLib Calendar.adjust (natural) and Calendar.advance with endOfMonth "
                "(business month-end preservation). Rows are [spot, tenor, convention, "
                "preserve_business_eom, expected]; a null expected is a closed or not-after-spot "
                "result, or a preserved month end outside its target month, that fx_forward_date must reject."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_fx_forward_quantlib.py in this directory.",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "finstack-quant/core/tests/golden/generate_fx_forward_quantlib.py",
                "command": "uv run --no-sync python finstack-quant/core/tests/golden/generate_fx_forward_quantlib.py",
            },
            "status": "provisional",
            "schema_version": 1,
        },
        "cases": [
            {
                "id": calendar_id,
                "description": f"fx_forward_date on {calendar_id} against QuantLib {label}",
                "calendar": calendar_id,
                "quantlib_calendar": label,
                "holidays": None,
                "rows": rows(calendar, [(year, month) for year in YEARS for month in range(1, 13)]),
            }
            for calendar_id, (label, calendar) in CALENDARS.items()
        ]
        + [
            {
                "id": "bespoke",
                "description": "fx_forward_date on weekends plus the listed holidays against QuantLib BespokeCalendar",
                "calendar": None,
                "quantlib_calendar": "BespokeCalendar (Saturday, Sunday and the listed holidays)",
                "holidays": [day.isoformat() for day in BESPOKE_HOLIDAYS],
                "rows": rows(bespoke_calendar(), BESPOKE_MONTHS),
            }
        ],
    }
    # One row per line keeps the fixture reviewable: rows are serialized
    # compactly and spliced in place of placeholder strings.
    compact = {}
    for case_index, case in enumerate(suite["cases"]):
        for row_index, row in enumerate(case["rows"]):
            key = f"@row-{case_index}-{row_index}@"
            compact[json.dumps(key)] = json.dumps(row)
            case["rows"][row_index] = key
    lines = json.dumps(suite, indent=2).split("\n")
    text = "\n".join(
        line.replace(line.strip().rstrip(","), compact[line.strip().rstrip(",")])
        if line.strip().rstrip(",") in compact
        else line
        for line in lines
    )
    OUT.write_text(text + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
