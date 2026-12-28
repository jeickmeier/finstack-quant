"""Regenerate ``data/npv_quantlib.json`` and ``data/icma_stub_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/golden/generate_cashflow_quantlib.py

``npv_quantlib.json`` (record CORE-CONVENTIONS-016): each case values a leg of
``SimpleCashFlow`` rows with ``CashFlows.npv(leg, curve, includeSettlementDateFlows,
settlementDate=as_of, npvDate=as_of)`` on a QuantLib ``DiscountCurve`` (log-linear
discount interpolation, Actual/365 Fixed). QuantLib drops flows dated before the
settlement date, applies ``includeSettlementDateFlows`` to flows on it, and divides
by the discount factor at the NPV date, so every value is relative to ``as_of``.
Knot dates sit a whole number of 365-day years after the curve reference date, so
the recorded knot times are exact integers on both sides.

``icma_stub_quantlib.json`` (record CORE-CONVENTIONS-015 #7/#8): ACT/ACT (ISMA)
year fractions of long first and last coupons from QuantLib's
``ActualActual(ActualActual.ISMA).yearFraction(start, end, refStart, refEnd)``,
which splits an irregular coupon across its nominal reference periods.
"""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

DATA = Path(__file__).resolve().parent / "data"
NPV_OUT = DATA / "npv_quantlib.json"
ICMA_OUT = DATA / "icma_stub_quantlib.json"
COMMAND = "uv run --no-sync python finstack-quant/core/tests/golden/generate_cashflow_quantlib.py"
SCRIPT = "finstack-quant/core/tests/golden/generate_cashflow_quantlib.py"

CURVES = {
    "positive": {
        "base_date": "2025-01-01",
        "knots": [(0, 1.0), (1, 0.96), (2, 0.92), (5, 0.78), (10, 0.58)],
    },
    "negative_rates": {
        "base_date": "2025-01-01",
        "knots": [(0, 1.0), (1, 1.004), (3, 1.009), (5, 1.0125)],
    },
}

# Each case lists id, curve name, valuation date, include-today flag, dated amounts and a description.
NPV_CASES = [
    (
        "base_date_mixed_signs",
        "positive",
        "2025-01-01",
        False,
        [
            ("2025-07-01", 2500.0),
            ("2026-01-01", 2500.0),
            ("2027-03-15", -1250.5),
            ("2029-11-30", 103750.25),
            ("2034-06-30", 1000.0),
        ],
        "Valuation on the curve base date; signed rows between and on knots.",
    ),
    (
        "forward_valuation_relative_factor",
        "positive",
        "2026-03-15",
        False,
        [
            ("2025-09-01", 999.0),
            ("2026-09-15", 1500.0),
            ("2028-03-15", 1500.0),
            ("2031-03-15", 101500.0),
        ],
        "Valuation after the curve base: the past row is excluded and future rows use D(as_of, t).",
    ),
    (
        "same_day_included",
        "positive",
        "2026-03-15",
        True,
        [("2026-03-15", 7.25), ("2027-03-15", 100.0), ("2025-12-31", 50.0)],
        "A row on as_of counts at factor 1 when include_today is true.",
    ),
    (
        "same_day_excluded",
        "positive",
        "2026-03-15",
        False,
        [("2026-03-15", 7.25), ("2027-03-15", 100.0), ("2025-12-31", 50.0)],
        "The same rows with include_today false drop the as_of row.",
    ),
    (
        "duplicate_dates_not_netted",
        "positive",
        "2025-01-01",
        False,
        [("2027-06-30", 102.0), ("2027-06-30", -2.0), ("2027-06-30", 100.0), ("2028-06-30", 3.5)],
        "Rows sharing a date are each discounted and added in input order.",
    ),
    (
        "negative_rates_accrete",
        "negative_rates",
        "2025-06-30",
        False,
        [("2026-06-30", 1000.0), ("2028-12-31", 1000.0), ("2029-12-31", 1000.0)],
        "Discount factors above 1 (negative rates) are valid and raise PV above face.",
    ),
]

# Each case lists id, frequency label, months per period, accrual start and end,
# nominal reference dates and a description.
ICMA_CASES = [
    (
        "regular_semiannual",
        "6M",
        6,
        "2025-02-15",
        "2025-08-15",
        ["2025-02-15", "2025-08-15"],
        "Regular coupon equal to its reference period.",
    ),
    (
        "long_first_semiannual",
        "6M",
        6,
        "2024-11-15",
        "2025-08-15",
        ["2024-08-15", "2025-02-15", "2025-08-15"],
        "Long first coupon spanning one partial and one full nominal period.",
    ),
    (
        "long_last_semiannual",
        "6M",
        6,
        "2025-02-15",
        "2025-11-15",
        ["2025-02-15", "2025-08-15", "2026-02-15"],
        "Long last coupon spanning one full and one partial nominal period.",
    ),
    (
        "long_first_quarterly_three_periods",
        "3M",
        3,
        "2024-05-20",
        "2025-01-15",
        ["2024-04-15", "2024-07-15", "2024-10-15", "2025-01-15"],
        "Long first quarterly coupon spanning one partial and two full nominal periods.",
    ),
    (
        "long_first_annual_leap",
        "1Y",
        12,
        "2023-09-01",
        "2025-03-01",
        ["2023-03-01", "2024-03-01", "2025-03-01"],
        "Long first annual coupon whose first nominal period contains 29 February 2024.",
    ),
]


def qd(text: str) -> ql.Date:
    """Parse an ISO date into a QuantLib date."""
    d = dt.date.fromisoformat(text)
    return ql.Date(d.day, d.month, d.year)


def build_curve(spec: dict) -> ql.DiscountCurve:
    """Build the QuantLib log-linear discount curve for ``spec``."""
    base = qd(spec["base_date"])
    dates = [base + 365 * years for years, _ in spec["knots"]]
    dfs = [df for _, df in spec["knots"]]
    return ql.DiscountCurve(dates, dfs, ql.Actual365Fixed())


def npv_case(
    case_id: str,
    curve_name: str,
    as_of: str,
    include_today: bool,
    flows: list[tuple[str, float]],
    description: str,
) -> dict[str, object]:
    """Value one case with QuantLib ``CashFlows.npv``."""
    spec = CURVES[curve_name]
    ql.Settings.instance().evaluationDate = qd(spec["base_date"])
    curve = build_curve(spec)
    leg = [ql.SimpleCashFlow(amount, qd(date)) for date, amount in flows]
    value = ql.CashFlows.npv(leg, curve, include_today, qd(as_of), qd(as_of))
    return {
        "id": case_id,
        "description": description,
        "curve": curve_name,
        "as_of": as_of,
        "include_today": include_today,
        "flows": [{"date": date, "amount": amount} for date, amount in flows],
        "expected": {"npv": value, "tolerance": 1e-8},
    }


def icma_case(
    case_id: str,
    frequency: str,
    months: int,
    start: str,
    end: str,
    nominal_dates: list[str],
    description: str,
) -> dict[str, object]:
    """Year fraction of one coupon from QuantLib ACT/ACT (ISMA)."""
    day_counter = ql.ActualActual(ql.ActualActual.ISMA)
    # The reference period QuantLib receives is the nominal period containing
    # the coupon end for a long first coupon and the first full nominal
    # period for a long last coupon; its own recursion supplies the others.
    if nominal_dates[0] < start:
        ref_start, ref_end = nominal_dates[-2], nominal_dates[-1]
    else:
        ref_start, ref_end = nominal_dates[0], nominal_dates[1]
    value = day_counter.yearFraction(qd(start), qd(end), qd(ref_start), qd(ref_end))
    return {
        "id": case_id,
        "description": description,
        "frequency": frequency,
        "frequency_months": months,
        "start": start,
        "end": end,
        "nominal_dates": nominal_dates,
        "quantlib_reference_period": [ref_start, ref_end],
        "expected": {"year_fraction": value, "tolerance": 1e-15},
    }


def meta(suite_id: str, description: str) -> dict:
    """Suite metadata recording QuantLib provenance."""
    return {
        "suite_id": suite_id,
        "description": description,
        "reference_source": {
            "name": "QuantLib",
            "version": ql.__version__,
            "vendor": "QuantLib Project",
            "url": "https://www.quantlib.org/",
            "notes": "Generated by generate_cashflow_quantlib.py in this directory.",
        },
        "generated": {
            "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
            "by": SCRIPT,
            "command": COMMAND,
        },
        "status": "certified",
        "schema_version": 1,
    }


def main() -> None:
    """Write both regenerated fixtures."""
    npv_suite = {
        "meta": meta(
            "npv_quantlib",
            "Dated cash NPV relative to as_of from QuantLib CashFlows.npv on a log-linear "
            "Actual/365F DiscountCurve (record CORE-CONVENTIONS-016).",
        ),
        "curves": {
            name: {
                "base_date": spec["base_date"],
                "day_count": "act_365f",
                "interpolation": "log_linear",
                "knots": [[float(years), df] for years, df in spec["knots"]],
            }
            for name, spec in CURVES.items()
        },
        "cases": [npv_case(*row) for row in NPV_CASES],
    }
    icma_suite = {
        "meta": meta(
            "icma_stub_quantlib",
            "ACT/ACT (ISMA) year fractions of regular and long coupons split across their "
            "nominal reference periods (record CORE-CONVENTIONS-015 #7/#8).",
        ),
        "cases": [icma_case(*row) for row in ICMA_CASES],
    }
    NPV_OUT.write_text(json.dumps(npv_suite, indent=2) + "\n")
    ICMA_OUT.write_text(json.dumps(icma_suite, indent=2) + "\n")


if __name__ == "__main__":
    main()
