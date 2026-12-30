"""Cited-formula day counts for ``core/tests/golden/data/daycount_formula.json``.

Run from the repository root with
``uv run --no-sync python goldens/generators/academic/daycount_formula_reference.py --write``.
Without ``--write`` the script only prints the cases. It does not import the
engine. Every case is computed with exact ``fractions.Fraction`` arithmetic from
the published definition named in its ``reference`` field and rounded once to
IEEE binary64. Dates are proleptic Gregorian; day numbers come from Hinnant's
``days_from_civil`` so that the engine's whole ``-9999-01-01`` to
``9999-12-31`` date range is reachable (Python's ``datetime`` stops at year 1).

Conventions covered, with the cases QuantLib cannot produce:

- ACT/365L: actual days over 366 when the enclosing period's end date is in a
  leap year, else 365, for every frequency (ISDA's October 2022 GLEIS response,
  answer A009, under the amended 2006 ISDA Definitions and 2021 ISDA
  Definitions section 4.6.1(ix); ISO 15022 code A009).
- 30U/360 EOM: OpenGamma Strata's published ``30U/360 EOM`` rules, the
  Securities Industry Association's *Standard Securities Calculation Methods*
  (1993) 30/360 with its February month-end rule.
- 30/360 bond basis, 30E/360 and 30E/360 ISDA: 2006 ISDA Definitions sections
  4.16(f), (g) and (h) (2006), including signed reversal of the chronological
  interval with its termination fact (CORE-CONVENTIONS-003 decision 6).
- Actual/360, Actual/365 (Fixed), Actual/Actual (ISDA): 2006 ISDA Definitions
  sections 4.16(e), (d) and (b) (2006); NL/365 by Strata's ``NL/365``
  definition (actual days less every 29 February in the start-exclusive,
  end-inclusive period, over 365). These appear only at the engine's date
  limits, outside QuantLib's 1901-2199 range.

References:
- International Swaps and Derivatives Association (2006), *2006 ISDA
  Definitions*, section 4.16.
- International Swaps and Derivatives Association (2022), response to the
  GLEIF/ROC consultation on day count conventions, answer A009,
  https://www.leiroc.org/publications/gls/isda-response-09-22.pdf.
- Securities Industry Association (1993), *Standard Securities Calculation
  Methods*, Volume 1, third edition.
- OpenGamma Strata day-count definitions, https://strata.opengamma.io/day_counts/
  (retrieved 2026-12-28).
- Hinnant, H. (2013), "chrono-Compatible Low-Level Date Algorithms",
  https://howardhinnant.github.io/date_algorithms.html.
"""

from __future__ import annotations

import argparse
from fractions import Fraction
import json
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
FIXTURE = REPO_ROOT / "finstack-quant/core/tests/golden/data/daycount_formula.json"
RETRIEVED = "2026-12-28"

ISDA_2006 = "2006 ISDA Definitions section 4.16"
ISDA_A009 = "ISDA October 2022 GLEIS response A009; ISO 15022 A009"
STRATA_US = "Strata 30U/360 EOM; SIA Standard Securities Calculation Methods (1993)"
STRATA_NL = "Strata NL/365"

Ymd = tuple[int, int, int]


def parse(text: str) -> Ymd:
    """Parse ``[-]YYYY-MM-DD``."""
    sign = -1 if text.startswith("-") else 1
    year, month, day = text.lstrip("-").split("-")
    return sign * int(year), int(month), int(day)


def is_leap(year: int) -> bool:
    """Proleptic Gregorian leap year."""
    return year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)


def month_length(year: int, month: int) -> int:
    """Days in a proleptic Gregorian month."""
    if month == 2:
        return 29 if is_leap(year) else 28
    return 30 if month in (4, 6, 9, 11) else 31


def days_from_civil(date: Ymd) -> int:
    """Hinnant (2013) serial day number, 1970-01-01 = 0."""
    year, month, day = date
    year -= month <= 2
    era = year // 400  # Python floor division; Hinnant adjusts C truncation
    yoe = year - era * 400
    doy = (153 * (month + (-3 if month > 2 else 9)) + 2) // 5 + day - 1
    doe = yoe * 365 + yoe // 4 - yoe // 100 + doy
    return era * 146097 + doe - 719468


def actual_days(start: Ymd, end: Ymd) -> int:
    """Calendar days from start (inclusive) to end (exclusive)."""
    return days_from_civil(end) - days_from_civil(start)


def leap_days_after_start(start: Ymd, end: Ymd) -> int:
    """February 29 occurrences in the start-exclusive, end-inclusive period."""
    count = 0
    for year in range(start[0], end[0] + 1):
        if is_leap(year) and start < (year, 2, 29) <= end:
            count += 1
    return count


def act_act_isda(start: Ymd, end: Ymd) -> Fraction:
    """2006 ISDA 4.16(b): days in each calendar year over that year's length."""
    if start[0] == end[0]:
        return Fraction(actual_days(start, end), 366 if is_leap(start[0]) else 365)
    first = Fraction(actual_days(start, (start[0] + 1, 1, 1)), 366 if is_leap(start[0]) else 365)
    last = Fraction(actual_days((end[0], 1, 1), end), 366 if is_leap(end[0]) else 365)
    return first + (end[0] - start[0] - 1) + last


def act_365l(start: Ymd, end: Ymd, period_end: Ymd) -> Fraction:
    """ISDA A009: actual days over 366 if the enclosing period ends in a leap year."""
    return Fraction(actual_days(start, end), 366 if is_leap(period_end[0]) else 365)


def is_february_end(date: Ymd) -> bool:
    """Last day of February."""
    return date[1] == 2 and date[2] == month_length(date[0], 2)


def thirty_numerator(start: Ymd, end: Ymd, d1: int, d2: int) -> int:
    """``360*(Y2-Y1) + 30*(M2-M1) + D2 - D1`` on adjusted day numbers."""
    return 360 * (end[0] - start[0]) + 30 * (end[1] - start[1]) + d2 - d1


def thirty_us_eom(start: Ymd, end: Ymd) -> int:
    """Strata 30U/360 EOM, applying its four rules in their published order."""
    d1, d2 = start[2], end[2]
    if is_february_end(start) and is_february_end(end):
        d2 = 30
    if is_february_end(start):
        d1 = 30
    if d2 == 31 and d1 in (30, 31):
        d2 = 30
    if d1 == 31:
        d1 = 30
    return thirty_numerator(start, end, d1, d2)


def thirty_bond_basis(start: Ymd, end: Ymd) -> int:
    """2006 ISDA 4.16(f)."""
    d1 = 30 if start[2] == 31 else start[2]
    d2 = 30 if end[2] == 31 and d1 > 29 else end[2]
    return thirty_numerator(start, end, d1, d2)


def thirty_e(start: Ymd, end: Ymd) -> int:
    """2006 ISDA 4.16(g)."""
    return thirty_numerator(start, end, min(start[2], 30), min(end[2], 30))


def thirty_e_isda(start: Ymd, end: Ymd, terminal: bool) -> int:
    """2006 ISDA 4.16(h); ``terminal`` says the end date is the termination date."""
    d1 = 30 if start[2] == month_length(start[0], start[1]) else start[2]
    d2 = end[2]
    if d2 == 31 or (is_february_end(end) and not terminal):
        d2 = 30
    return thirty_numerator(start, end, d1, d2)


def thirty(convention: str, start: Ymd, end: Ymd, terminal: bool) -> int:
    """Synthetic day count of one 30/360 convention on a forward interval."""
    if convention == "30_360":
        return thirty_us_eom(start, end)
    if convention == "30_360_isda":
        return thirty_bond_basis(start, end)
    if convention == "30e_360":
        return thirty_e(start, end)
    return thirty_e_isda(start, end, terminal)


# (id, description, convention, start, end, extra). ``signed`` marks a reversed
# query; its value is the negated chronological interval's value.
CASES = [
    # ACT/365L.
    (
        "act365l_contains_feb29",
        "ACT/365L: period ending in leap year 2024 uses 366.",
        "act_365l",
        "2024-01-01",
        "2024-03-01",
        {"coupon_period": ["2024-01-01", "2024-03-01"]},
    ),
    (
        "act365l_leap_end_year_without_feb29",
        "ACT/365L: a period ending in a leap year uses 366 even without 29 February.",
        "act_365l",
        "2024-03-01",
        "2024-06-01",
        {"coupon_period": ["2024-03-01", "2024-06-01"]},
    ),
    (
        "act365l_period_before_feb29_in_leap_year",
        "ACT/365L: a period before 29 February ending in a leap year uses 366.",
        "act_365l",
        "2024-01-01",
        "2024-02-28",
        {"coupon_period": ["2024-01-01", "2024-02-28"]},
    ),
    (
        "act365l_common_end_year",
        "ACT/365L: a period ending in a common year uses 365.",
        "act_365l",
        "2024-07-01",
        "2025-01-01",
        {"coupon_period": ["2024-07-01", "2025-01-01"]},
    ),
    (
        "act365l_annual_period_ending_in_leap_year",
        "ACT/365L: a whole annual period ending 2024-01-01 is 365/366 at any frequency.",
        "act_365l",
        "2023-01-01",
        "2024-01-01",
        {"frequency": "1Y", "coupon_period": ["2023-01-01", "2024-01-01"]},
    ),
    (
        "act365l_annual_period_containing_feb29_ending_in_common_year",
        "ACT/365L: a whole annual period containing 29 February but ending in 2025 is 366/365.",
        "act_365l",
        "2024-01-01",
        "2025-01-01",
        {"frequency": "1Y", "coupon_period": ["2024-01-01", "2025-01-01"]},
    ),
    (
        "act365l_partial_slice_keeps_period_denominator",
        "ACT/365L: a partial slice keeps its enclosing period's 366 denominator.",
        "act_365l",
        "2023-07-01",
        "2023-12-01",
        {"coupon_period": ["2023-07-01", "2024-07-01"]},
    ),
    (
        "act365l_partial_second_slice",
        "ACT/365L: the rest of the same enclosing period.",
        "act_365l",
        "2023-12-01",
        "2024-07-01",
        {"coupon_period": ["2023-07-01", "2024-07-01"]},
    ),
    (
        "act365l_equal_dates_inside_period",
        "ACT/365L: equal dates inside a valid enclosing period are zero.",
        "act_365l",
        "2023-12-01",
        "2023-12-01",
        {"coupon_period": ["2023-07-01", "2024-07-01"]},
    ),
    (
        "act365l_signed_reverse",
        "ACT/365L: reversed dates give the negated chronological slice.",
        "act_365l",
        "2023-12-01",
        "2023-07-01",
        {"signed": True, "coupon_period": ["2023-07-01", "2024-07-01"]},
    ),
    (
        "act365l_century_common_end_year",
        "ACT/365L: a period ending in 2100 uses 365.",
        "act_365l",
        "2099-07-01",
        "2100-01-01",
        {"coupon_period": ["2099-07-01", "2100-01-01"]},
    ),
    (
        "act365l_century_leap_end_year",
        "ACT/365L: a period ending in 2000 uses 366.",
        "act_365l",
        "1999-07-01",
        "2000-01-01",
        {"coupon_period": ["1999-07-01", "2000-01-01"]},
    ),
    # 30U/360 EOM.
    (
        "thirty_us_eom_feb_end_to_mar31",
        "30U/360 EOM: February month-end start and adjusted day-31 end.",
        "30_360",
        "2025-02-28",
        "2025-03-31",
        {},
    ),
    (
        "thirty_us_eom_paired_feb_ends",
        "30U/360 EOM: both February month-ends become 30.",
        "30_360",
        "2024-02-29",
        "2025-02-28",
        {},
    ),
    (
        "thirty_us_eom_feb28_not_month_end_in_leap_year",
        "30U/360 EOM: 2024-02-28 is not month-end, so day 31 stays.",
        "30_360",
        "2024-02-28",
        "2024-03-31",
        {},
    ),
    (
        "thirty_us_eom_end_only_feb_end",
        "30U/360 EOM: a February month-end end alone stays.",
        "30_360",
        "2024-01-15",
        "2024-02-29",
        {},
    ),
    (
        "thirty_us_eom_century_common_feb_end",
        "30U/360 EOM: 2100-02-28 is February month-end.",
        "30_360",
        "2100-02-28",
        "2100-03-31",
        {},
    ),
    (
        "thirty_us_eom_century_leap_feb28",
        "30U/360 EOM: 2000-02-28 is not February month-end.",
        "30_360",
        "2000-02-28",
        "2000-03-31",
        {},
    ),
    (
        "thirty_us_eom_nonadditive_first",
        "30U/360 EOM: first split slice, 29 to 31 January.",
        "30_360",
        "2025-01-29",
        "2025-01-31",
        {},
    ),
    (
        "thirty_us_eom_nonadditive_second",
        "30U/360 EOM: second split slice, 31 January to 1 February.",
        "30_360",
        "2025-01-31",
        "2025-02-01",
        {},
    ),
    (
        "thirty_us_eom_nonadditive_whole",
        "30U/360 EOM: the unsplit interval is not the sum of its slices.",
        "30_360",
        "2025-01-29",
        "2025-02-01",
        {},
    ),
    (
        "thirty_us_eom_signed_reverse",
        "30U/360 EOM: reversed dates give the negated chronological interval.",
        "30_360",
        "2025-02-28",
        "2024-02-29",
        {"signed": True},
    ),
    # ISDA 4.16(f)-(h) contract boundaries outside the ISDA workbook.
    (
        "thirty_bond_basis_nonadditive_first",
        "30/360 bond basis: first split slice, 29 to 31 January.",
        "30_360_isda",
        "2025-01-29",
        "2025-01-31",
        {},
    ),
    (
        "thirty_bond_basis_nonadditive_second",
        "30/360 bond basis: second split slice.",
        "30_360_isda",
        "2025-01-31",
        "2025-02-01",
        {},
    ),
    (
        "thirty_bond_basis_nonadditive_whole",
        "30/360 bond basis: the unsplit interval.",
        "30_360_isda",
        "2025-01-29",
        "2025-02-01",
        {},
    ),
    (
        "thirty_bond_basis_signed_reverse",
        "30/360 bond basis: reversed dates give the negated chronological interval.",
        "30_360_isda",
        "2025-03-31",
        "2025-02-28",
        {"signed": True},
    ),
    (
        "thirty_e_synthetic_zero",
        "30E/360: 30 to 31 January is zero despite distinct dates.",
        "30e_360",
        "2025-01-30",
        "2025-01-31",
        {},
    ),
    (
        "thirty_e_signed_reverse",
        "30E/360: reversed dates give the negated chronological interval.",
        "30e_360",
        "2025-03-31",
        "2025-02-28",
        {"signed": True},
    ),
    (
        "thirty_e_isda_ordinary_feb_end_end",
        "30E/360 ISDA: ordinary February month-end end becomes 30.",
        "30e_360_isda",
        "2025-02-27",
        "2025-02-28",
        {"end_is_termination_date": False},
    ),
    (
        "thirty_e_isda_termination_day31_still_30",
        "30E/360 ISDA: a terminal day 31 still becomes 30.",
        "30e_360_isda",
        "2025-06-30",
        "2025-07-31",
        {"end_is_termination_date": True},
    ),
    (
        "thirty_e_isda_signed_reverse_keeps_termination",
        "30E/360 ISDA: signed reversal keeps the later endpoint's termination fact.",
        "30e_360_isda",
        "2012-02-29",
        "2011-08-31",
        {"signed": True, "end_is_termination_date": True},
    ),
    (
        "thirty_e_isda_signed_reverse_ordinary",
        "30E/360 ISDA: signed reversal of the ordinary interval.",
        "30e_360_isda",
        "2012-02-29",
        "2011-08-31",
        {"signed": True, "end_is_termination_date": False},
    ),
    (
        "thirty_e_isda_equal_feb_end_terminal",
        "30E/360 ISDA: equal February month-end dates are zero with termination true.",
        "30e_360_isda",
        "2025-02-28",
        "2025-02-28",
        {"end_is_termination_date": True},
    ),
    (
        "thirty_e_isda_equal_feb_end_ordinary",
        "30E/360 ISDA: equal February month-end dates are zero with termination false.",
        "30e_360_isda",
        "2025-02-28",
        "2025-02-28",
        {"end_is_termination_date": False},
    ),
    (
        "thirty_e_isda_century_common_feb_end_terminal",
        "30E/360 ISDA: 2100-02-28 is a terminal February month-end.",
        "30e_360_isda",
        "2099-08-31",
        "2100-02-28",
        {"end_is_termination_date": True},
    ),
    (
        "thirty_e_isda_century_leap_feb28_not_month_end",
        "30E/360 ISDA: 2000-02-28 is not February month-end.",
        "30e_360_isda",
        "1999-08-31",
        "2000-02-28",
        {"end_is_termination_date": False},
    ),
    # Engine date limits.
    ("act360_engine_date_range", "Act/360: the engine's whole date range.", "act_360", "-9999-01-01", "9999-12-31", {}),
    (
        "act365f_engine_date_range",
        "Act/365F: the engine's whole date range.",
        "act_365f",
        "-9999-01-01",
        "9999-12-31",
        {},
    ),
    (
        "actact_isda_engine_date_range",
        "Act/Act ISDA: the engine's whole date range.",
        "act_act",
        "-9999-01-01",
        "9999-12-31",
        {},
    ),
    (
        "actact_isda_engine_lower_limit_leap_year",
        "Act/Act ISDA: across year -9997 to -9996 (-9996 is leap).",
        "act_act",
        "-9997-07-01",
        "-9996-07-01",
        {},
    ),
    ("nl365_engine_date_range", "NL/365: the engine's whole date range.", "nl_365", "-9999-01-01", "9999-12-31", {}),
    (
        "act360_engine_upper_limit_signed",
        "Act/360: reversed dates ending at the upper limit.",
        "act_360",
        "9999-12-31",
        "9999-01-01",
        {"signed": True},
    ),
    (
        "thirty_e_engine_date_range",
        "30E/360: the engine's whole date range.",
        "30e_360",
        "-9999-01-01",
        "9999-12-31",
        {},
    ),
    (
        "thirty_us_eom_engine_date_range",
        "30U/360 EOM: the engine's whole date range.",
        "30_360",
        "-9999-01-01",
        "9999-12-31",
        {},
    ),
]


def compute(convention: str, start: Ymd, end: Ymd, extra: dict) -> tuple[str, dict]:
    """Reference and expected values for a forward (or equal) interval."""
    if convention == "act_360":
        days = actual_days(start, end)
        return ISDA_2006 + "(e)", {"actual_days": days, "value": Fraction(days, 360)}
    if convention == "act_365f":
        days = actual_days(start, end)
        return ISDA_2006 + "(d)", {"actual_days": days, "value": Fraction(days, 365)}
    if convention == "act_act":
        return ISDA_2006 + "(b)", {"actual_days": actual_days(start, end), "value": act_act_isda(start, end)}
    if convention == "nl_365":
        days = actual_days(start, end) - leap_days_after_start(start, end)
        return STRATA_NL, {"actual_days": days, "value": Fraction(days, 365)}
    if convention == "act_365l":
        period_end = parse(extra["coupon_period"][1])
        return ISDA_A009, {"actual_days": actual_days(start, end), "value": act_365l(start, end, period_end)}
    days = thirty(convention, start, end, extra.get("end_is_termination_date", False))
    if start == end:
        days = 0
    reference = (
        STRATA_US
        if convention == "30_360"
        else ISDA_2006 + {"30_360_isda": "(f)", "30e_360": "(g)"}.get(convention, "(h)")
    )
    return reference, {"days": days, "value": Fraction(days, 360)}


def build_case(case_id: str, description: str, convention: str, start: str, end: str, extra: dict) -> dict:
    """One fixture case."""
    first, second = parse(start), parse(end)
    signed = extra.get("signed", False)
    if signed != (first > second):
        raise ValueError(f"{case_id}: signed must be set exactly when start is after end")
    forward = (second, first) if signed else (first, second)
    reference, values = compute(convention, *forward, extra)
    sign = -1 if signed else 1
    value = values.pop("value")
    expected = {key: sign * count for key, count in values.items()}
    expected["year_fraction"] = float(sign * value)
    expected["tolerance"] = 1e-14 if abs(value) < 10 else 1e-11
    return {
        "id": case_id,
        "description": description,
        "reference": reference,
        "convention": convention,
        "start_date": start,
        "end_date": end,
        **extra,
        "expected": expected,
    }


def suite() -> dict:
    """The complete fixture document."""
    return {
        "meta": {
            "suite_id": "daycount_formula",
            "description": (
                "Day counts computed with exact rational arithmetic from the published definitions "
                "cited in each case's reference: ACT/365L, 30U/360 EOM, ISDA 30/360 signed and "
                "synthetic-zero boundaries, and the engine's -9999..9999 date limits."
            ),
            "reference_source": {
                "name": "Cited day-count definitions",
                "notes": "Generated by goldens/generators/academic/daycount_formula_reference.py.",
            },
            "generated": {
                "at": f"{RETRIEVED}T00:00:00Z",
                "by": "goldens/generators/academic/daycount_formula_reference.py",
                "command": "uv run --no-sync python goldens/generators/academic/daycount_formula_reference.py --write",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": [build_case(*row) for row in CASES],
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
