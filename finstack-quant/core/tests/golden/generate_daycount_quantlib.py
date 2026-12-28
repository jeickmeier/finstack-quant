"""Regenerate ``data/daycount_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/golden/generate_daycount_quantlib.py

Every case is computed by QuantLib itself: ``quantlib_convention`` names the
exact QuantLib day counter. 30E/360 ISDA cases record ``end_is_termination_date``,
the termination input passed to it (``Thirty360(ISDA, terminationDate)`` with
``terminationDate`` equal to the later endpoint for ``true``). ACT/ACT ICMA
cases record ``frequency`` and the regular nominal ``coupon_period`` passed to
QuantLib as its reference period. Bus/252 cases record the Finstack
``calendar`` paired with its QuantLib calendar (``TARGET()`` agrees with
``target2`` on every weekday, see ``calendar_quantlib.json``) or the listed
``holidays`` of a QuantLib ``BespokeCalendar`` with Saturday and Sunday
closed; ``expected.business_days`` is QuantLib's ``businessDaysBetween`` and a
case with ``bus_basis`` divides that count by the stated basis. A ``signed``
case has ``start_date`` after ``end_date`` and records QuantLib's negative
year fraction. Day counts are QuantLib's ``dayCount`` and year fractions its
``yearFraction``.

ACT/365L (not implemented by QuantLib) and the 30/360 qualification against
the ISDA worked examples live in ``daycount_formula.json`` and
``daycount_isda_30_360.json``.
"""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "data" / "daycount_quantlib.json"

# Local convention -> (QuantLib label, day-counter factory taking the end date).
QUANTLIB = {
    "30_360": ("Thirty360(Thirty360.USA)", lambda _end, _term: ql.Thirty360(ql.Thirty360.USA)),
    "30_360_isda": (
        "Thirty360(Thirty360.BondBasis)",
        lambda _end, _term: ql.Thirty360(ql.Thirty360.BondBasis),
    ),
    "30e_360": ("Thirty360(Thirty360.European)", lambda _end, _term: ql.Thirty360(ql.Thirty360.European)),
    "30e_360_isda": (
        "Thirty360(Thirty360.ISDA, terminationDate)",
        lambda end, term: ql.Thirty360(ql.Thirty360.ISDA, end if term else ql.Date()),
    ),
    "30_360_it": ("Thirty360(Thirty360.Italian)", lambda _end, _term: ql.Thirty360(ql.Thirty360.Italian)),
    "act_act": ("ActualActual(ActualActual.ISDA)", lambda _end, _term: ql.ActualActual(ql.ActualActual.ISDA)),
    "act_act_afb": ("ActualActual(ActualActual.AFB)", lambda _end, _term: ql.ActualActual(ql.ActualActual.AFB)),
    "act_360": ("Actual360()", lambda _end, _term: ql.Actual360()),
    "act_365f": ("Actual365Fixed()", lambda _end, _term: ql.Actual365Fixed()),
    "nl_365": (
        "Actual365Fixed(Actual365Fixed.NoLeap)",
        lambda _end, _term: ql.Actual365Fixed(ql.Actual365Fixed.NoLeap),
    ),
    "one_one": ("OneDayCounter()", lambda _end, _term: ql.OneDayCounter()),
    "act_act_isma": (
        "ActualActual(ActualActual.ISMA) with refPeriodStart/refPeriodEnd",
        lambda _end, _term: ql.ActualActual(ql.ActualActual.ISMA),
    ),
}
# Finstack calendar id -> (QuantLib label, QuantLib calendar).
CALENDARS = {"target2": ("TARGET()", ql.TARGET())}
SYNTHETIC = {"30_360", "30_360_isda", "30e_360", "30e_360_isda", "30_360_it"}

# (id, description, convention, start, end, extra) — QuantLib-computed cases.
QL_CASES = [
    (
        "thirty360_us_eom_feb28_to_mar31_non_leap",
        "30U/360 EOM: February month-end start becomes 30.",
        "30_360",
        "2025-02-28",
        "2025-03-31",
        {},
    ),
    (
        "thirty360_us_eom_feb29_to_mar31_leap",
        "30U/360 EOM: leap February month-end start becomes 30.",
        "30_360",
        "2024-02-29",
        "2024-03-31",
        {},
    ),
    (
        "thirty360_us_not_eom_feb27_to_mar31",
        "30U/360 EOM: February 27 is not month-end and is kept.",
        "30_360",
        "2025-02-27",
        "2025-03-31",
        {},
    ),
    (
        "thirty360_us_leap_feb28_not_eom_to_feb28",
        "30U/360 EOM: 2024-02-28 is not leap-year February month-end; "
        "the 2025-02-28 month-end end is kept because the start is not February month-end.",
        "30_360",
        "2024-02-28",
        "2025-02-28",
        {},
    ),
    (
        "thirty360_us_eom_feb29_to_feb28_next_year",
        "30U/360 EOM: both ends February month-end, both become 30.",
        "30_360",
        "2024-02-29",
        "2025-02-28",
        {},
    ),
    (
        "thirty360_us_jan31_to_feb28",
        "30U/360 EOM: day-31 start becomes 30; February end kept (start not Feb EOM).",
        "30_360",
        "2025-01-31",
        "2025-02-28",
        {},
    ),
    (
        "thirty360_us_jan15_to_mar31",
        "30U/360 EOM: day-31 end kept after an unadjusted start.",
        "30_360",
        "2025-01-15",
        "2025-03-31",
        {},
    ),
    (
        "thirty360_isda_bond_basis_feb28_to_mar31",
        "30/360 ISDA bond basis: no February rule, day-31 end kept.",
        "30_360_isda",
        "2025-02-28",
        "2025-03-31",
        {},
    ),
    (
        "thirty360_isda_bond_basis_jan31_to_mar31",
        "30/360 ISDA bond basis: day-31 start and end become 30.",
        "30_360_isda",
        "2025-01-31",
        "2025-03-31",
        {},
    ),
    (
        "thirty360_isda_bond_basis_feb29_to_feb28",
        "30/360 ISDA bond basis: February month-ends are kept.",
        "30_360_isda",
        "2024-02-29",
        "2025-02-28",
        {},
    ),
    (
        "thirty360_e_feb28_not_adjusted",
        "30E/360: no February rule; day-31 end becomes 30.",
        "30e_360",
        "2025-02-28",
        "2025-03-31",
        {},
    ),
    ("thirty360_e_jan15_to_mar31", "30E/360: day-31 end always becomes 30.", "30e_360", "2025-01-15", "2025-03-31", {}),
    (
        "thirty_e_360_isda_feb29_ordinary_end",
        "30E/360 ISDA: February month-end end becomes 30 when not the termination date.",
        "30e_360_isda",
        "2011-08-31",
        "2012-02-29",
        {"end_is_termination_date": False},
    ),
    (
        "thirty_e_360_isda_feb29_termination_end",
        "30E/360 ISDA: a February month-end termination date is kept.",
        "30e_360_isda",
        "2011-08-31",
        "2012-02-29",
        {"end_is_termination_date": True},
    ),
    (
        "thirty_e_360_isda_feb28_termination_end",
        "30E/360 ISDA: non-leap February month-end termination kept.",
        "30e_360_isda",
        "2011-01-28",
        "2011-02-28",
        {"end_is_termination_date": True},
    ),
    (
        "thirty_e_360_isda_day31_termination_end",
        "30E/360 ISDA: a terminal day 31 still becomes 30.",
        "30e_360_isda",
        "2025-01-15",
        "2025-03-31",
        {"end_is_termination_date": True},
    ),
    (
        "thirty360_italian_jan31_to_feb28",
        "30/360 Italian: February day after the 27th becomes 30.",
        "30_360_it",
        "2025-01-31",
        "2025-02-28",
        {},
    ),
    (
        "thirty360_italian_leap_feb29_to_mar31",
        "30/360 Italian: leap February 29 start becomes 30.",
        "30_360_it",
        "2024-02-29",
        "2024-03-31",
        {},
    ),
    (
        "actact_isda_spanning_leap_year",
        "Act/Act ISDA: 184/366 + one complete year.",
        "act_act",
        "2024-07-01",
        "2026-01-01",
        {},
    ),
    (
        "actact_isda_within_leap_year",
        "Act/Act ISDA: 182/366 within a leap year.",
        "act_act",
        "2024-01-01",
        "2024-07-01",
        {},
    ),
    (
        "actact_isda_within_non_leap_year",
        "Act/Act ISDA: 181/365 within a common year.",
        "act_act",
        "2025-01-01",
        "2025-07-01",
        {},
    ),
    (
        "act_act_afb_short_leap_february",
        "Act/Act AFB: residual containing 29 February uses 366.",
        "act_act_afb",
        "2024-02-01",
        "2024-03-01",
        {},
    ),
    (
        "act_act_afb_short_non_leap_february",
        "Act/Act AFB: residual without 29 February uses 365.",
        "act_act_afb",
        "2025-02-01",
        "2025-03-01",
        {},
    ),
    (
        "act_act_afb_multi_year_whole_year_walk",
        "Act/Act AFB: two whole years walked back from the end.",
        "act_act_afb",
        "2023-03-15",
        "2025-09-15",
        {},
    ),
    ("act360_standard", "Act/360: 90 actual days.", "act_360", "2025-01-01", "2025-04-01", {}),
    ("act365f_standard", "Act/365F: 365 actual days.", "act_365f", "2025-01-01", "2026-01-01", {}),
]

ICMA_6M_2025 = {"frequency": "6M", "coupon_period": ["2025-01-15", "2025-07-15"]}

# CORE-CONVENTIONS-001/002 qualification: leap/century/QuantLib date-range limits,
# signed reversal, Bus/252 cached and custom-calendar counts, and contained
# ACT/ACT ICMA coupons, slices and reference-period choices.
QL_CASES += [
    ("act360_across_leap_day", "Act/360: the leap day stays in the count.", "act_360", "2024-02-28", "2024-03-01", {}),
    ("act360_leap_year", "Act/360: a whole leap year.", "act_360", "2024-01-01", "2025-01-01", {}),
    (
        "act360_century_common_february",
        "Act/360: 2100 is not a leap year.",
        "act_360",
        "2100-02-28",
        "2100-03-01",
        {},
    ),
    (
        "act360_quantlib_date_range",
        "Act/360: QuantLib's whole date range.",
        "act_360",
        "1901-01-01",
        "2199-12-31",
        {},
    ),
    (
        "act365f_across_leap_day",
        "Act/365F: the leap day stays in the count.",
        "act_365f",
        "2024-02-28",
        "2024-03-01",
        {},
    ),
    ("act365f_leap_year", "Act/365F: a whole leap year exceeds one.", "act_365f", "2024-01-01", "2025-01-01", {}),
    (
        "act365f_century_leap_february",
        "Act/365F: 2000 is a leap year.",
        "act_365f",
        "2000-02-28",
        "2000-03-01",
        {},
    ),
    (
        "act365f_quantlib_date_range",
        "Act/365F: QuantLib's whole date range.",
        "act_365f",
        "1901-01-01",
        "2199-12-31",
        {},
    ),
    (
        "act360_signed_reverse_across_leap_day",
        "Act/360: reversed dates give the negated forward fraction.",
        "act_360",
        "2024-03-01",
        "2024-02-28",
        {"signed": True},
    ),
    (
        "act365f_signed_reverse_leap_year",
        "Act/365F: reversed dates give the negated forward fraction.",
        "act_365f",
        "2025-01-01",
        "2024-01-01",
        {"signed": True},
    ),
    ("actact_isda_across_leap_day", "Act/Act ISDA: 2/366.", "act_act", "2024-02-28", "2024-03-01", {}),
    (
        "actact_isda_whole_leap_year",
        "Act/Act ISDA: a whole leap year is one.",
        "act_act",
        "2024-01-01",
        "2025-01-01",
        {},
    ),
    (
        "actact_isda_two_partial_years",
        "Act/Act ISDA: 1/365 + 1/366 across a year end.",
        "act_act",
        "2023-12-31",
        "2024-01-02",
        {},
    ),
    (
        "actact_isda_century_leap_year_2000",
        "Act/Act ISDA: 1/365 + one leap year 2000 + 0/366.",
        "act_act",
        "1999-12-31",
        "2001-01-01",
        {},
    ),
    (
        "actact_isda_century_common_year_2100",
        "Act/Act ISDA: 2100 is a common year.",
        "act_act",
        "2099-12-31",
        "2101-01-01",
        {},
    ),
    (
        "actact_isda_century_common_february",
        "Act/Act ISDA: 1/365 across 2100-02-28.",
        "act_act",
        "2100-02-28",
        "2100-03-01",
        {},
    ),
    (
        "actact_isda_quantlib_date_range",
        "Act/Act ISDA: QuantLib's whole date range.",
        "act_act",
        "1901-01-01",
        "2199-12-31",
        {},
    ),
    (
        "actact_isda_signed_reverse",
        "Act/Act ISDA: reversed dates give the negated forward fraction.",
        "act_act",
        "2026-01-01",
        "2024-07-01",
        {"signed": True},
    ),
    (
        "act_act_afb_one_year_from_feb28_leap_start",
        "Act/Act AFB: one whole year plus a one-day residual ending on 29 February (365 basis).",
        "act_act_afb",
        "2004-02-28",
        "2005-02-28",
        {},
    ),
    (
        "act_act_afb_four_years_from_feb28_leap_start",
        "Act/Act AFB: four whole years plus a one-day residual ending on 29 February.",
        "act_act_afb",
        "2004-02-28",
        "2008-02-28",
        {},
    ),
    (
        "act_act_afb_century_leap_february",
        "Act/Act AFB: residual containing 2000-02-29 uses 366.",
        "act_act_afb",
        "2000-02-01",
        "2000-03-01",
        {},
    ),
    (
        "act_act_afb_century_common_february",
        "Act/Act AFB: 2100 has no 29 February.",
        "act_act_afb",
        "2100-02-01",
        "2100-03-01",
        {},
    ),
    (
        "act_act_afb_quantlib_date_range",
        "Act/Act AFB: QuantLib's date range from 1902 (its whole-year step-back needs the prior year).",
        "act_act_afb",
        "1902-01-01",
        "2199-12-31",
        {},
    ),
    (
        "act_act_afb_signed_reverse",
        "Act/Act AFB: reversed dates give the negated forward fraction.",
        "act_act_afb",
        "2005-02-28",
        "2004-02-28",
        {"signed": True},
    ),
    (
        "nl365_end_leap_day_removed",
        "NL/365: a period ending on 29 February is empty.",
        "nl_365",
        "2024-02-28",
        "2024-02-29",
        {},
    ),
    (
        "nl365_start_leap_day_kept",
        "NL/365: a period starting on 29 February counts one day.",
        "nl_365",
        "2024-02-29",
        "2024-03-01",
        {},
    ),
    (
        "nl365_across_leap_day",
        "NL/365: 29 February inside the period is removed.",
        "nl_365",
        "2024-02-28",
        "2024-03-01",
        {},
    ),
    ("nl365_whole_leap_year", "NL/365: a whole leap year is one.", "nl_365", "2024-01-01", "2025-01-01", {}),
    ("nl365_century_leap_year_2000", "NL/365: 2000-02-29 is removed.", "nl_365", "2000-02-28", "2000-03-01", {}),
    ("nl365_century_common_year_2100", "NL/365: 2100 has no 29 February.", "nl_365", "2100-02-28", "2100-03-01", {}),
    ("nl365_quantlib_date_range", "NL/365: QuantLib's whole date range.", "nl_365", "1901-01-01", "2199-12-31", {}),
    (
        "nl365_signed_reverse",
        "NL/365: reversed dates give the negated forward fraction.",
        "nl_365",
        "2024-03-01",
        "2024-02-28",
        {"signed": True},
    ),
    ("one_one_one_day", "1/1: one for a one-day period.", "one_one", "2024-01-01", "2024-01-02", {}),
    ("one_one_multi_year", "1/1: one for a period longer than a year.", "one_one", "2020-01-01", "2030-06-15", {}),
    (
        "bus252_target2_friday_to_monday",
        "Bus/252: Friday counted, Monday excluded.",
        "bus_252",
        "2024-03-01",
        "2024-03-04",
        {"calendar": "target2"},
    ),
    (
        "bus252_target2_weekend_only",
        "Bus/252: an interval with no business day is zero.",
        "bus_252",
        "2024-03-02",
        "2024-03-04",
        {"calendar": "target2"},
    ),
    (
        "bus252_target2_year_end_closures",
        "Bus/252: TARGET2 closes 25-26 December and 1 January.",
        "bus_252",
        "2024-12-20",
        "2025-01-06",
        {"calendar": "target2"},
    ),
    (
        "bus252_target2_easter",
        "Bus/252: TARGET2 closes Good Friday and Easter Monday 2024.",
        "bus_252",
        "2024-03-25",
        "2024-04-08",
        {"calendar": "target2"},
    ),
    (
        "bus252_target2_whole_year",
        "Bus/252: the 2024 TARGET2 business days over 252.",
        "bus_252",
        "2024-01-01",
        "2025-01-01",
        {"calendar": "target2"},
    ),
    (
        "bus252_target2_multi_decade",
        "Bus/252: TARGET2 business days over 2000-2050.",
        "bus_252",
        "2000-01-03",
        "2050-12-30",
        {"calendar": "target2"},
    ),
    (
        "bus252_target2_explicit_basis_260",
        "Bus/252 with an explicit 260-day basis: the same 2024 count over 260.",
        "bus_252",
        "2024-01-01",
        "2025-01-01",
        {"calendar": "target2", "bus_basis": 260},
    ),
    (
        "bus252_custom_calendar_listed_holidays",
        "Bus/252 on a custom calendar: weekends and two listed holidays closed.",
        "bus_252",
        "2024-03-01",
        "2024-03-11",
        {"holidays": ["2024-03-04", "2024-03-05"]},
    ),
    (
        "bus252_custom_calendar_fully_closed_week",
        "Bus/252 on a custom calendar: a fully closed week counts zero.",
        "bus_252",
        "2024-03-04",
        "2024-03-09",
        {"holidays": ["2024-03-04", "2024-03-05", "2024-03-06", "2024-03-07", "2024-03-08"]},
    ),
    (
        "actact_icma_full_semi_annual_period",
        "Act/Act ICMA: one regular semi-annual coupon.",
        "act_act_isma",
        "2025-01-15",
        "2025-07-15",
        ICMA_6M_2025,
    ),
    (
        "actact_icma_full_quarterly_period",
        "Act/Act ICMA: one regular quarterly coupon.",
        "act_act_isma",
        "2025-01-01",
        "2025-04-01",
        {"frequency": "3M", "coupon_period": ["2025-01-01", "2025-04-01"]},
    ),
    (
        "actact_icma_full_annual_period",
        "Act/Act ICMA: one regular annual coupon.",
        "act_act_isma",
        "2025-01-01",
        "2026-01-01",
        {"frequency": "1Y", "coupon_period": ["2025-01-01", "2026-01-01"]},
    ),
    (
        "actact_icma_full_annual_period_12m",
        "Act/Act ICMA: 12M is the annual frequency.",
        "act_act_isma",
        "2024-01-01",
        "2025-01-01",
        {"frequency": "12M", "coupon_period": ["2024-01-01", "2025-01-01"]},
    ),
    (
        "actact_icma_full_bimonthly_period",
        "Act/Act ICMA: one regular two-month coupon.",
        "act_act_isma",
        "2025-01-31",
        "2025-03-31",
        {"frequency": "2M", "coupon_period": ["2025-01-31", "2025-03-31"]},
    ),
    (
        "actact_icma_full_four_month_eom_period",
        "Act/Act ICMA: one regular four-month coupon on a month-end grid.",
        "act_act_isma",
        "2025-02-28",
        "2025-06-30",
        {"frequency": "4M", "coupon_period": ["2025-02-28", "2025-06-30"]},
    ),
    (
        "actact_icma_monthly_frequency",
        "Act/Act ICMA: one monthly coupon.",
        "act_act_isma",
        "2025-01-01",
        "2025-02-01",
        {"frequency": "1M", "coupon_period": ["2025-01-01", "2025-02-01"]},
    ),
    (
        "actact_icma_monthly_february",
        "Act/Act ICMA: a 28-day February coupon is still 1/12.",
        "act_act_isma",
        "2025-02-01",
        "2025-03-01",
        {"frequency": "1M", "coupon_period": ["2025-02-01", "2025-03-01"]},
    ),
    (
        "actact_icma_spanning_leap_year",
        "Act/Act ICMA: one semi-annual coupon across 29 February.",
        "act_act_isma",
        "2024-01-15",
        "2024-07-15",
        {"frequency": "6M", "coupon_period": ["2024-01-15", "2024-07-15"]},
    ),
    (
        "actact_icma_short_front_stub",
        "Act/Act ICMA: short front stub over its regular reference coupon.",
        "act_act_isma",
        "2025-03-15",
        "2025-07-15",
        ICMA_6M_2025,
    ),
    (
        "actact_icma_short_back_stub",
        "Act/Act ICMA: short back stub over its regular reference coupon.",
        "act_act_isma",
        "2025-01-15",
        "2025-04-15",
        ICMA_6M_2025,
    ),
    (
        "actact_icma_partial_first_slice",
        "Act/Act ICMA: first slice of a split coupon (additivity with the next case).",
        "act_act_isma",
        "2025-01-15",
        "2025-03-15",
        ICMA_6M_2025,
    ),
    (
        "actact_icma_long_first_coupon_prior_slice",
        "Act/Act ICMA: the slice of a long first coupon inside the prior nominal period.",
        "act_act_isma",
        "2024-11-15",
        "2025-01-15",
        {"frequency": "6M", "coupon_period": ["2024-07-15", "2025-01-15"]},
    ),
    (
        "actact_icma_eom_semi_annual_reference",
        "Act/Act ICMA: a month-end reference period 28 February to 31 August.",
        "act_act_isma",
        "2025-02-28",
        "2025-08-31",
        {"frequency": "6M", "coupon_period": ["2025-02-28", "2025-08-31"]},
    ),
    (
        "actact_icma_feb28_fixed_day_annual_reference",
        "Act/Act ICMA: a fixed-day annual reference 2023-02-28 to 2024-02-28.",
        "act_act_isma",
        "2023-02-28",
        "2024-02-28",
        {"frequency": "1Y", "coupon_period": ["2023-02-28", "2024-02-28"]},
    ),
    (
        "actact_icma_feb28_eom_annual_reference",
        "Act/Act ICMA: the month-end reading of the same roll, 2023-02-28 to 2024-02-29.",
        "act_act_isma",
        "2023-06-30",
        "2024-02-28",
        {"frequency": "1Y", "coupon_period": ["2023-02-28", "2024-02-29"]},
    ),
    (
        "actact_icma_feb28_fixed_day_partial",
        "Act/Act ICMA: the same accrual on the fixed-day reference.",
        "act_act_isma",
        "2023-06-30",
        "2024-02-28",
        {"frequency": "1Y", "coupon_period": ["2023-02-28", "2024-02-28"]},
    ),
    (
        "actact_icma_signed_reverse",
        "Act/Act ICMA: reversed dates give the negated forward fraction on the same reference.",
        "act_act_isma",
        "2025-07-15",
        "2025-03-15",
        {"signed": True, **ICMA_6M_2025},
    ),
]


def qdate(text: str) -> ql.Date:
    """Convert an ISO date string to a QuantLib date."""
    d = dt.date.fromisoformat(text)
    return ql.Date(d.day, d.month, d.year)


def tolerance(fraction: float) -> float:
    """Absolute tolerance: 1e-14, widened to a few ulps for multi-decade fractions."""
    return 1e-14 if abs(fraction) < 10 else 1e-11


def bus252_counter(extra: dict) -> tuple[str, ql.Calendar]:
    """Return the QuantLib label and calendar of a Bus/252 case."""
    if "calendar" in extra:
        label, calendar = CALENDARS[extra["calendar"]]
        return f"Business252({label})", calendar
    calendar = ql.BespokeCalendar("listed")
    calendar.addWeekend(ql.Saturday)
    calendar.addWeekend(ql.Sunday)
    for holiday in extra["holidays"]:
        calendar.addHoliday(qdate(holiday))
    return "Business252(BespokeCalendar: Saturday, Sunday and listed holidays)", calendar


def year_fraction(counter: ql.DayCounter, convention: str, start: str, end: str, extra: dict) -> float:
    """QuantLib's year fraction, with the reference period for ACT/ACT ICMA."""
    if convention == "act_act_isma":
        ref_start, ref_end = extra["coupon_period"]
        return counter.yearFraction(qdate(start), qdate(end), qdate(ref_start), qdate(ref_end))
    return counter.yearFraction(qdate(start), qdate(end))


def quantlib_case(case_id: str, description: str, convention: str, start: str, end: str, extra: dict) -> dict:
    """Build one fixture case from QuantLib's own day count and year fraction."""
    if extra.get("signed", False) != (start > end):
        raise ValueError(f"{case_id}: signed must be set exactly when start is after end")
    if convention == "bus_252":
        label, calendar = bus252_counter(extra)
        business_days = calendar.businessDaysBetween(qdate(start), qdate(end))
        basis = extra.get("bus_basis", 252)
        if basis == 252:
            fraction = ql.Business252(calendar).yearFraction(qdate(start), qdate(end))
        else:
            fraction = business_days / basis
        expected: dict = {"business_days": business_days, "year_fraction": fraction, "tolerance": tolerance(fraction)}
    else:
        label, factory = QUANTLIB[convention]
        terminal = extra.get("end_is_termination_date", False)
        later = max(start, end)
        counter = factory(qdate(later), terminal)
        fraction = year_fraction(counter, convention, start, end, extra)
        expected = {"year_fraction": fraction, "tolerance": tolerance(fraction)}
        if convention in SYNTHETIC:
            expected = {"days": counter.dayCount(qdate(start), qdate(end)), **expected}
        elif convention not in {"one_one", "act_act_isma"}:
            expected = {"actual_days": counter.dayCount(qdate(start), qdate(end)), **expected}
    return {
        "id": case_id,
        "description": description,
        "source": "quantlib",
        "convention": convention,
        "quantlib_convention": label,
        "start_date": start,
        "end_date": end,
        **extra,
        "expected": expected,
    }


def main() -> None:
    """Write the regenerated fixture."""
    suite = {
        "meta": {
            "suite_id": "daycount_quantlib_parity",
            "description": (
                "Day-count cases. Cases with source 'quantlib' were computed by running QuantLib "
                "(quantlib_convention names the exact day counter; 30E/360 ISDA records its "
                "termination input, ACT/ACT ICMA its reference period and Bus/252 its calendar)."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_daycount_quantlib.py in this directory.",
            },
            "extra": {
                "isda_reference": {
                    "document": "2006 ISDA Definitions",
                    "sections": [
                        "4.16(b) Actual/Actual (ISDA)",
                        "4.16(d) Actual/365 (Fixed)",
                        "4.16(e) Actual/360",
                        "4.16(f) 30/360 (bond basis)",
                        "4.16(g) 30E/360",
                        "4.16(h) 30E/360 (ISDA)",
                    ],
                }
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "finstack-quant/core/tests/golden/generate_daycount_quantlib.py",
                "command": "uv run --no-sync python finstack-quant/core/tests/golden/generate_daycount_quantlib.py",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": [quantlib_case(*row) for row in QL_CASES],
    }
    OUT.write_text(json.dumps(suite, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
