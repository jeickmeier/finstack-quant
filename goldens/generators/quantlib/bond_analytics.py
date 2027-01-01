"""Bond analytics golden builders: yield, duration, convexity and accrued interest.

QuantLib's ``BondFunctions`` solve the street yield from a quoted clean price
at the settlement date and evaluate Macaulay and modified duration and
convexity at that yield, compounded semiannually on the bond's 30/360 day
count, the conventions Finstack's ``ytm``, ``duration_mac``, ``duration_mod``
and ``convexity`` use. Finstack quotes unscaled convexity (1/P) d²P/dy²,
matching QuantLib directly.

DV01 is the yield-basis value Finstack documents for a quoted bond,
``-dirty price x modified duration x 1bp``, built from QuantLib's dirty price
and modified duration. QuantLib's own ``BondFunctions.basisPointValue`` is not
that product: it implies a price a few millionths below the dirty price. NPV is not compared: with a quoted price
Finstack values the bond at the quote carried from settlement to the
valuation date, a valuation convention rather than an analytic.

Three bonds: a seasoned fixed bullet with accrued interest, a zero-coupon
bond, and a fixed bond amortizing 10% of its original notional each period.
The bullet and the zero pay on unadjusted dates: Finstack's street yield
counts coupon periods on the unadjusted schedule, as Bloomberg's does, while
QuantLib times each cashflow to its payment date, so a coupon falling on a
weekend would separate them by its one-day shift. The amortizing bond's yield
is a plain IRR on payment dates in both libraries, so it keeps Following.
"""

from __future__ import annotations

from collections.abc import Callable
import math
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import SCHEMA, VALUATION_DATE, market_snapshot, metadata, ql_date

CAPTURED_ON = "2026-12-05"
CURVE_RATE = 0.04
FACE = 100.0
DAY_COUNT = ql.Thirty360(ql.Thirty360.BondBasis)
CALENDAR = ql.WeekendsOnly()


def _curve() -> dict[str, Any]:
    return {
        "type": "discount",
        "id": "USD-OIS",
        "base": VALUATION_DATE,
        "day_count": "30_360",
        "knot_points": [[0.0, 1.0], [30.0, math.exp(-CURVE_RATE * 30.0)]],
        "interp_style": "log_linear",
        "extrapolation": "extend",
        "rate_calibration": None,
    }


def _schedule(issue: ql.Date, maturity: ql.Date, convention: int) -> ql.Schedule:
    return ql.Schedule(
        issue,
        maturity,
        ql.Period(6, ql.Months),
        CALENDAR,
        convention,
        convention,
        ql.DateGeneration.Backward,
        False,
    )


def _expected(bond: ql.Bond, quoted_clean: float, *, accrued: bool) -> dict[str, float]:
    """Yield analytics and yield-basis DV01 at the quoted clean price."""
    ql.Settings.instance().evaluationDate = ql_date(VALUATION_DATE)
    settlement = bond.settlementDate()
    price = ql.BondPrice(quoted_clean, ql.BondPrice.Clean)
    ytm = ql.BondFunctions.bondYield(bond, price, DAY_COUNT, ql.Compounded, ql.Semiannual, settlement)
    rate = ql.InterestRate(ytm, DAY_COUNT, ql.Compounded, ql.Semiannual)
    expected = {
        "convexity": ql.BondFunctions.convexity(bond, rate, settlement),
        "duration_mac": ql.BondFunctions.duration(bond, rate, ql.Duration.Macaulay, settlement),
        "duration_mod": ql.BondFunctions.duration(bond, rate, ql.Duration.Modified, settlement),
        "ytm": ytm,
    }
    accrued_amount = ql.BondFunctions.accruedAmount(bond, settlement)
    expected["yield_dv01"] = -(quoted_clean + accrued_amount) * expected["duration_mod"] * 1e-4
    if accrued:
        expected["accrued"] = accrued_amount
    return expected


def _fixture(
    *,
    product: str,
    name: str,
    description: str,
    issue: str,
    maturity: str,
    cashflow_spec: dict[str, Any],
    quoted_clean: float,
    expected: dict[str, float],
) -> dict[str, Any]:
    reason = (
        "QuantLib BondFunctions and Finstack solve and differentiate the same street yield on the same "
        "cashflows; tolerance permits only the yield solvers' residual."
    )
    meta = metadata(name=name, domain="fixed_income.bond", description=description, product=product)
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    tolerances: dict[str, Any] = {
        metric: {"abs": 1e-6 if metric == "convexity" else 1e-8, "tolerance_reason": reason} for metric in expected
    }
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": "discounting",
        "market": market_snapshot([_curve()]),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "bond",
                "spec": {
                    "id": name.upper().replace("_", "-"),
                    "notional": {"amount": "100", "currency": "USD"},
                    "issue_date": issue,
                    "maturity": maturity,
                    "cashflow_spec": cashflow_spec,
                    "quote_compounding": {"periodic": 2},
                    "discount_curve_id": "USD-OIS",
                    "credit_curve_id": None,
                    "settlement_days": 2,
                    "settlement_calendar_id": "weekends_only",
                    "ex_coupon_days": 0,
                    "instrument_pricing_overrides": {"market_quotes": {"quoted_clean_price_pct": quoted_clean}},
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": expected,
        "tolerances": tolerances,
    }


def _fixed_spec(rate: str, convention: str) -> dict[str, Any]:
    return {
        "fixed": {
            "coupon_type": "cash",
            "rate": rate,
            "schedule": {
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": convention,
                "calendar_id": "weekends_only",
                "stub": "short_front",
                "adjust_accrual_dates": True,
                "grid": "natural",
            },
        }
    }


def build_seasoned_fixed_bond_analytics() -> dict[str, Any]:
    """Build a seasoned 5% ten-year bullet quoted at 98.25, settling mid-coupon."""
    issue, maturity = ql.Date(15, 2, 2025), ql.Date(15, 2, 2035)
    ql.Settings.instance().evaluationDate = ql_date(VALUATION_DATE)
    bond = ql.FixedRateBond(2, FACE, _schedule(issue, maturity, ql.Unadjusted), [0.05], DAY_COUNT, ql.Unadjusted)
    quoted = 98.25
    return _fixture(
        product="seasoned_fixed_bond_analytics",
        name="usd_fixed_5pct_2035_seasoned_analytics_quantlib",
        description="Seasoned 5% semiannual 30/360 bullet quoted at 98.25: yield, durations, convexity, accrued.",
        issue="2025-02-15",
        maturity="2035-02-15",
        cashflow_spec=_fixed_spec("0.05", "unadjusted"),
        quoted_clean=quoted,
        expected=_expected(bond, quoted, accrued=True),
    )


def build_zero_coupon_bond_analytics() -> dict[str, Any]:
    """Build a seven-year zero-coupon bond quoted at 76.40."""
    issue, maturity = ql.Date(15, 2, 2025), ql.Date(15, 2, 2032)
    ql.Settings.instance().evaluationDate = ql_date(VALUATION_DATE)
    bond = ql.ZeroCouponBond(2, CALENDAR, FACE, maturity, ql.Unadjusted, 100.0, issue)
    quoted = 76.40
    return _fixture(
        product="zero_coupon_bond_analytics",
        name="usd_zero_coupon_2032_analytics_quantlib",
        description="Seven-year zero-coupon bond quoted at 76.40: yield, durations and convexity.",
        issue="2025-02-15",
        maturity="2032-02-15",
        cashflow_spec=_fixed_spec("0", "unadjusted"),
        quoted_clean=quoted,
        expected=_expected(bond, quoted, accrued=False),
    )


def build_amortizing_bond_analytics() -> dict[str, Any]:
    """Build a 4% five-year bond repaying 10% of its original notional each semiannual period."""
    issue, maturity = ql.Date(15, 2, 2026), ql.Date(15, 2, 2031)
    ql.Settings.instance().evaluationDate = ql_date(VALUATION_DATE)
    schedule = _schedule(issue, maturity, ql.Following)
    periods = len(schedule) - 1
    notionals = [FACE * (1.0 - 0.1 * i) for i in range(periods)]
    bond = ql.AmortizingFixedRateBond(2, notionals, schedule, [0.04], DAY_COUNT, ql.Following, issue)
    quoted = 99.10
    return _fixture(
        product="amortizing_bond_analytics",
        name="usd_amortizing_4pct_2031_analytics_quantlib",
        description="4% five-year semiannual bond amortizing 10% of original notional per period, quoted at 99.10.",
        issue="2026-02-15",
        maturity="2031-02-15",
        cashflow_spec={
            "amortizing": {
                "base": _fixed_spec("0.04", "following"),
                "schedule": {"percent_of_original_per_period": {"fraction": "0.1"}},
            }
        },
        quoted_clean=quoted,
        expected=_expected(bond, quoted, accrued=True),
    )


BOND_ANALYTICS_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "seasoned_fixed_bond_analytics": (
        "bond/usd_fixed_5pct_2035_seasoned_analytics_quantlib.json",
        build_seasoned_fixed_bond_analytics,
    ),
    "zero_coupon_bond_analytics": (
        "bond/usd_zero_coupon_2032_analytics_quantlib.json",
        build_zero_coupon_bond_analytics,
    ),
    "amortizing_bond_analytics": (
        "bond/usd_amortizing_4pct_2031_analytics_quantlib.json",
        build_amortizing_bond_analytics,
    ),
}
