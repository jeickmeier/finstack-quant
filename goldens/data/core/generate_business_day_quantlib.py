"""Regenerate ``business_day_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python goldens/data/core/generate_business_day_quantlib.py

Each case is one QuantLib calendar operation on a Finstack calendar that agrees
with a QuantLib calendar (``calendar_quantlib.json`` pins every weekday of the
registered pairs), a ``JoinHolidays`` joint of two such calendars, or a custom
calendar that closes Saturdays, Sundays and the listed ``closed`` ranges
(a QuantLib ``BespokeCalendar`` with the same closures):

- ``adjust``: ``Calendar.adjust(date, convention)`` for the six conventions.
  QuantLib's ``Nearest`` takes the smaller calendar-day distance and
  ``Following`` on a tie; its modified conventions reverse from the original
  date when the first search leaves the month. No case has a closure long
  enough for QuantLib's month-only comparison to differ from a year-and-month
  comparison.
- ``add_business_days``: ``Calendar.advance(date, n, Days)`` for ``n != 0``.
  QuantLib excludes the start and does not pre-roll a closed start; it adjusts
  the start for ``n == 0``, which CORE-CONVENTIONS-006 rejects, so no zero
  case is generated.
- ``add_weekdays``: ``WeekendsOnly().advance(date, n, Days)`` for ``n != 0``.
- ``count_business_days``: ``Calendar.businessDaysBetween(start, end, True,
  False)``, the half-open ``[start, end)`` count.

QuantLib's date range is 1901-01-01 to 2199-12-31; the range cases use a
custom weekend calendar at both ends.
"""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "business_day_quantlib.json"

REGISTERED = {
    "target2": ("TARGET()", ql.TARGET()),
    "gblo": ("UnitedKingdom(Settlement)", ql.UnitedKingdom(ql.UnitedKingdom.Settlement)),
    "usny": ("UnitedStates(FederalReserve)", ql.UnitedStates(ql.UnitedStates.FederalReserve)),
    "nyse": ("UnitedStates(NYSE)", ql.UnitedStates(ql.UnitedStates.NYSE)),
    "jpto": ("Japan()", ql.Japan()),
    "weekends_only": ("WeekendsOnly()", ql.WeekendsOnly()),
}

CONVENTIONS = {
    "unadjusted": ql.Unadjusted,
    "following": ql.Following,
    "preceding": ql.Preceding,
    "modified_following": ql.ModifiedFollowing,
    "modified_preceding": ql.ModifiedPreceding,
    "nearest": ql.Nearest,
}

# Custom calendars: closed date ranges on top of Saturday/Sunday.
CUSTOM = {
    "tie": [("2025-01-08", "2025-01-08")],
    "long_closure": [("2025-01-01", "2025-04-30")],
    "closed_june": [("2025-06-01", "2025-06-30")],
    "year_end": [("2025-12-29", "2026-01-02")],
    "weekends": [],
}


def qd(text: str) -> ql.Date:
    """QuantLib date from ISO text."""
    return ql.Date(text, "%Y-%m-%d")


def iso(date: ql.Date) -> str:
    """ISO text of a QuantLib date."""
    return dt.date(date.year(), date.month(), date.dayOfMonth()).isoformat()


def calendar(spec: str | dict) -> tuple[dict, ql.Calendar]:
    """Case calendar fields and the QuantLib calendar they pair with."""
    if isinstance(spec, dict):
        bespoke = ql.BespokeCalendar(spec["custom"])
        bespoke.addWeekend(ql.Saturday)
        bespoke.addWeekend(ql.Sunday)
        closed = CUSTOM[spec["custom"]]
        for first, last in closed:
            day = dt.date.fromisoformat(first)
            while day <= dt.date.fromisoformat(last):
                bespoke.addHoliday(ql.Date(day.day, day.month, day.year))
                day += dt.timedelta(days=1)
        fields = {"closed": [list(r) for r in closed], "quantlib_calendar": "BespokeCalendar (Saturday, Sunday)"}
        return fields, bespoke
    members = spec.split("+")
    if len(members) == 1:
        label, cal = REGISTERED[spec]
        return {"calendar": spec, "quantlib_calendar": label}, cal
    labels, calendars = zip(*(REGISTERED[m] for m in members), strict=True)
    joint = ql.JointCalendar(*calendars, ql.JoinHolidays)
    return {"calendar": spec, "quantlib_calendar": f"JointCalendar({', '.join(labels)}, JoinHolidays)"}, joint


def adjust_cases(case_id: str, spec: str | dict, date: str, description: str) -> list[dict]:
    """One ``adjust`` case per convention."""
    fields, cal = calendar(spec)
    return [
        {
            "id": f"{case_id}_{name}",
            "description": description,
            "operation": "adjust",
            **fields,
            "date": date,
            "convention": name,
            "expected": {"date": iso(cal.adjust(qd(date), convention))},
        }
        for name, convention in CONVENTIONS.items()
    ]


def advance_case(case_id: str, spec: str | dict, date: str, n: int, description: str) -> dict:
    """An ``add_business_days`` case."""
    if n == 0:
        raise ValueError("QuantLib adjusts a zero advance; the contract returns the start")
    fields, cal = calendar(spec)
    return {
        "id": case_id,
        "description": description,
        "operation": "add_business_days",
        **fields,
        "date": date,
        "n": n,
        "expected": {"date": iso(cal.advance(qd(date), n, ql.Days))},
    }


def weekday_case(case_id: str, date: str, n: int, description: str) -> dict:
    """An ``add_weekdays`` case."""
    if n == 0:
        raise ValueError("QuantLib adjusts a zero advance; the contract returns the start")
    return {
        "id": case_id,
        "description": description,
        "operation": "add_weekdays",
        "quantlib_calendar": "WeekendsOnly()",
        "date": date,
        "n": n,
        "expected": {"date": iso(ql.WeekendsOnly().advance(qd(date), n, ql.Days))},
    }


def count_case(case_id: str, spec: str | dict, start: str, end: str, description: str) -> dict:
    """A ``count_business_days`` case over ``[start, end)``."""
    fields, cal = calendar(spec)
    return {
        "id": case_id,
        "description": description,
        "operation": "count_business_days",
        **fields,
        "date": start,
        "end_date": end,
        "expected": {"count": ql.Calendar.businessDaysBetween(cal, qd(start), qd(end), True, False)},
    }


TIE = {"custom": "tie"}
LONG = {"custom": "long_closure"}
JUNE = {"custom": "closed_june"}
YEAR_END = {"custom": "year_end"}
WEEKENDS = {"custom": "weekends"}

CASES: list[dict] = [
    *adjust_cases("target2_new_year", "target2", "2025-01-01", "TARGET2 New Year's Day, a Wednesday."),
    *adjust_cases("target2_good_friday", "target2", "2025-04-18", "TARGET2 Good Friday to Easter Monday."),
    *adjust_cases("target2_saturday_month_end", "target2", "2025-05-31", "Saturday at month end."),
    *adjust_cases("target2_sunday_month_start", "target2", "2025-06-01", "Sunday at month start."),
    *adjust_cases("target2_sunday_november_end", "target2", "2025-11-30", "Sunday at month end."),
    *adjust_cases("target2_open_date", "target2", "2025-01-02", "An open date is unchanged."),
    *adjust_cases("gblo_christmas", "gblo", "2025-12-25", "London Christmas and Boxing Day before a weekend."),
    *adjust_cases("gblo_summer_bank_holiday", "gblo", "2025-08-25", "London summer bank holiday."),
    *adjust_cases("usny_thanksgiving", "usny", "2025-11-27", "Federal Reserve Thanksgiving."),
    *adjust_cases("nyse_national_mourning", "nyse", "2025-01-09", "NYSE closure for a national day of mourning."),
    *adjust_cases("joint_gblo_target2_early_may", "gblo+target2", "2025-05-05", "London-only early May bank holiday."),
    *adjust_cases("joint_gblo_target2_labour_day", "gblo+target2", "2025-05-01", "TARGET2-only Labour Day."),
    *adjust_cases("joint_gblo_target2_easter", "gblo+target2", "2025-04-18", "Good Friday in both members."),
    *adjust_cases("joint_gblo_nyse_memorial_day", "gblo+nyse", "2025-05-26", "Spring bank holiday and Memorial Day."),
    *adjust_cases("joint_gblo_nyse_independence", "gblo+nyse", "2026-07-03", "Observed Independence Day."),
    *adjust_cases("custom_nearest_tie", TIE, "2025-01-08", "Closed Wednesday between open neighbours."),
    *adjust_cases("custom_long_closure_start", LONG, "2025-01-01", "First day of a 120-day closure."),
    *adjust_cases("custom_long_closure_mid_january", LONG, "2025-01-15", "Inside a closure covering January."),
    *adjust_cases("custom_long_closure_march_first", LONG, "2025-03-01", "Nearer the open date before the closure."),
    *adjust_cases("custom_long_closure_march_second", LONG, "2025-03-02", "Nearer the open date after the closure."),
    *adjust_cases("custom_long_closure_mid_april", LONG, "2025-04-15", "Inside a closure covering April."),
    *adjust_cases("custom_closed_june_first", JUNE, "2025-06-01", "First day of a fully closed month."),
    *adjust_cases("custom_closed_june_mid", JUNE, "2025-06-15", "Equidistant from May 30 and July 1."),
    *adjust_cases("custom_closed_june_last", JUNE, "2025-06-30", "Last day of a fully closed month."),
    *adjust_cases("custom_year_end_closure", YEAR_END, "2025-12-31", "Closure across a year end."),
    *adjust_cases("custom_year_end_closure_new_year", YEAR_END, "2026-01-01", "Closure across a year end."),
    *adjust_cases("custom_range_start", WEEKENDS, "1901-01-06", "Sunday in QuantLib's first week."),
    *adjust_cases("custom_range_end", WEEKENDS, "2199-12-28", "Saturday in QuantLib's last week."),
    advance_case("target2_plus_one_from_saturday", "target2", "2025-01-04", 1, "Closed start is not pre-rolled."),
    advance_case("target2_minus_one_from_saturday", "target2", "2025-01-04", -1, "Closed start, backwards."),
    advance_case("target2_plus_five_from_saturday", "target2", "2025-01-04", 5, "One business week."),
    advance_case("target2_minus_five_from_saturday", "target2", "2025-01-04", -5, "One business week back."),
    advance_case("target2_plus_one_from_christmas", "target2", "2025-12-25", 1, "From a closed holiday."),
    advance_case("target2_minus_one_from_christmas", "target2", "2025-12-25", -1, "From a closed holiday."),
    advance_case("target2_plus_250", "target2", "2025-01-02", 250, "About one year forward."),
    advance_case("target2_minus_250", "target2", "2025-01-02", -250, "About one year back."),
    advance_case("target2_plus_2520", "target2", "2025-01-02", 2520, "About ten years forward."),
    advance_case("target2_minus_2520", "target2", "2025-01-02", -2520, "About ten years back."),
    advance_case("usny_plus_ten_over_thanksgiving", "usny", "2025-11-20", 10, "Across Thanksgiving."),
    advance_case("joint_gblo_target2_over_easter", "gblo+target2", "2025-04-17", 1, "Across Easter."),
    advance_case("joint_gblo_target2_plus_twenty", "gblo+target2", "2025-04-17", 20, "Across May holidays."),
    advance_case("joint_gblo_nyse_over_memorial_day", "gblo+nyse", "2025-05-23", 1, "Across a shared holiday."),
    advance_case("joint_gblo_nyse_minus_sixty", "gblo+nyse", "2026-01-02", -60, "Back across year-end holidays."),
    advance_case("joint_usny_target2_jpto_plus_two", "usny+target2+jpto", "2025-01-02", 2, "Over a Tokyo holiday."),
    advance_case("custom_long_closure_forward", LONG, "2024-12-31", 1, "Over a 120-day closure."),
    advance_case("custom_long_closure_backward", LONG, "2025-05-01", -1, "Back over a 120-day closure."),
    advance_case("custom_long_closure_closed_start", LONG, "2025-02-01", 1, "From inside the closure."),
    advance_case("custom_long_closure_closed_start_back", LONG, "2025-02-01", -2, "Back from inside the closure."),
    advance_case("custom_range_start_back", WEEKENDS, "1901-01-10", -5, "Back to QuantLib's first week."),
    advance_case("custom_range_end_forward", WEEKENDS, "2199-12-20", 6, "Forward into QuantLib's last week."),
    weekday_case("weekdays_plus_one_from_saturday", "2025-01-04", 1, "Saturday plus one weekday."),
    weekday_case("weekdays_minus_one_from_saturday", "2025-01-04", -1, "Saturday minus one weekday."),
    weekday_case("weekdays_plus_one_from_sunday", "2025-01-05", 1, "Sunday plus one weekday."),
    weekday_case("weekdays_minus_three_from_sunday", "2025-01-05", -3, "Sunday minus three weekdays."),
    weekday_case("weekdays_plus_seven_from_friday", "2025-01-03", 7, "Friday plus seven weekdays."),
    weekday_case("weekdays_minus_seven_from_monday", "2025-01-06", -7, "Monday minus seven weekdays."),
    weekday_case("weekdays_holiday_ignored", "2025-12-24", 1, "Christmas Day counts as a weekday."),
    weekday_case("weekdays_plus_1000", "2025-01-08", 1000, "A thousand weekdays forward."),
    weekday_case("weekdays_minus_1000", "2025-01-08", -1000, "A thousand weekdays back."),
    weekday_case("weekdays_range_end", "2199-12-20", 6, "Into QuantLib's last week."),
    weekday_case("weekdays_range_start", "1901-01-10", -5, "Back to QuantLib's first week."),
    count_case("count_target2_2025", "target2", "2025-01-01", "2026-01-01", "TARGET2 business days in 2025."),
    count_case("count_target2_2000_2050", "target2", "2000-01-01", "2051-01-01", "TARGET2, 51 years."),
    count_case("count_target2_saturday_to_monday", "target2", "2025-01-04", "2025-01-06", "Weekend only."),
    count_case("count_target2_friday_to_monday", "target2", "2025-01-03", "2025-01-06", "Friday only."),
    count_case("count_target2_equal", "target2", "2025-01-06", "2025-01-06", "Equal dates."),
    count_case("count_gblo_2025", "gblo", "2025-01-01", "2026-01-01", "London business days in 2025."),
    count_case("count_usny_2001_2030", "usny", "2001-01-01", "2031-01-01", "Federal Reserve, 30 years."),
    count_case("count_nyse_2025", "nyse", "2025-01-01", "2026-01-01", "NYSE sessions in 2025."),
    count_case("count_joint_gblo_target2_2025", "gblo+target2", "2025-01-01", "2026-01-01", "Joint 2025."),
    count_case("count_joint_gblo_nyse_2020_2030", "gblo+nyse", "2020-01-01", "2031-01-01", "Joint, 11 years."),
    count_case("count_joint_usny_target2_jpto_2025", "usny+target2+jpto", "2025-01-01", "2026-01-01", "Three members."),
    count_case("count_custom_long_closure", LONG, "2024-12-01", "2025-06-01", "Across a 120-day closure."),
    count_case("count_custom_closed_june", JUNE, "2025-05-26", "2025-07-08", "Across a fully closed month."),
    count_case("count_custom_inside_closure", LONG, "2025-02-01", "2025-03-01", "Entirely closed."),
    count_case("count_weekends_only_range", "weekends_only", "1901-01-01", "2199-12-31", "QuantLib's range."),
]


def main() -> None:
    """Write the regenerated fixture."""
    suite = {
        "meta": {
            "suite_id": "business_day_quantlib_parity",
            "description": (
                "Business-day adjustment, signed business-day and weekday offsets, and half-open business-day "
                "counts from QuantLib calendars paired with Finstack calendars."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_business_day_quantlib.py in this directory.",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "goldens/data/core/generate_business_day_quantlib.py",
                "command": "uv run --no-sync python goldens/data/core/generate_business_day_quantlib.py",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": CASES,
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
