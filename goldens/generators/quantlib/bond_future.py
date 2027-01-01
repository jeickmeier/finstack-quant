"""Native QuantLib bond future golden builder.

Finstack's ``BondFuture`` values the cheapest bond of its deliverable basket, here
a single bond, by carrying its spot dirty price forward to ``delivery_start`` on the financing
curve (``repo_curve_id``), subtracting the carried interim coupons received in
``(as_of, delivery_start]``, removing accrued interest at delivery, and
dividing the forward clean price (per 100 face) by the stored conversion
factor. QuantLib's ``BondForward`` implements the exact same carry-adjusted
forward clean price with distinct bond-discount and repo curves.

The bond issue/maturity dates (2024-05-15 to 2034-05-15) intentionally place a
semi-annual coupon on 2026-05-15 strictly between the valuation date
(2026-04-30) and delivery (2026-06-22), exercising both ``spotIncome`` and
accrued interest at delivery. Both the bond and ``BondForward`` use zero
settlement days so evaluation date, value date, and spot settlement coincide.
"""

from __future__ import annotations

from collections.abc import Callable
import math
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from .common import SCHEMA, VALUATION_DATE, central_difference, market_snapshot, metadata, ql_date, tolerance

CAPTURED_ON = "2026-12-18"
LAST_TRADING_DATE = "2026-06-19"
DELIVERY_START = "2026-06-22"
SETTLEMENT_DATE = "2026-06-30"
ISSUE_DATE = "2024-05-15"
MATURITY_DATE = "2034-05-15"
COUPON_RATE = 0.0425
TREASURY_RATE = 0.042
REPO_RATE = 0.040
CONVERSION_FACTOR = 0.8548
CONTRACTS = 10.0
MULTIPLIER = 1000.0
ENTRY_PRICE = 115.0


def _bond_discount_curve(curve_id: str, rate: float) -> dict[str, Any]:
    """Build a flat continuously compounded 30/360 discount curve."""
    return {
        "type": "discount",
        "id": curve_id,
        "base": VALUATION_DATE,
        "day_count": "30_360",
        "knot_points": [[0.0, 1.0], [30.0, math.exp(-rate * 30.0)]],
        "interp_style": "log_linear",
        "extrapolation": "extend",
        "rate_calibration": None,
    }


def _bond_future_metrics(treasury_rate: float, repo_rate: float) -> tuple[float, float]:
    """Return ``(npv, futures_price)`` from QuantLib ``BondForward``."""
    evaluation_date = ql_date(VALUATION_DATE)
    delivery_date = ql_date(DELIVERY_START)
    day_count = ql.Thirty360(ql.Thirty360.BondBasis)
    calendar = ql.WeekendsOnly()
    ql.Settings.instance().evaluationDate = evaluation_date

    schedule = ql.Schedule(
        ql_date(ISSUE_DATE),
        ql_date(MATURITY_DATE),
        ql.Period(6, ql.Months),
        calendar,
        ql.Following,
        ql.Following,
        ql.DateGeneration.Backward,
        False,
    )
    bond = ql.FixedRateBond(0, 100.0, schedule, [COUPON_RATE], day_count, ql.Following)
    treasury_curve = ql.YieldTermStructureHandle(
        ql.FlatForward(evaluation_date, treasury_rate, day_count, ql.Continuous)
    )
    repo_curve = ql.YieldTermStructureHandle(ql.FlatForward(evaluation_date, repo_rate, day_count, ql.Continuous))
    bond.setPricingEngine(ql.DiscountingBondEngine(treasury_curve))

    bond_forward = ql.BondForward(
        evaluation_date,
        delivery_date,
        ql.Position.Long,
        0.0,
        0,
        day_count,
        calendar,
        ql.Following,
        bond,
        repo_curve,
        repo_curve,
    )
    futures_price = bond_forward.cleanForwardPrice() / CONVERSION_FACTOR
    npv = CONTRACTS * MULTIPLIER * (futures_price - ENTRY_PRICE)
    return npv, futures_price


def build_bond_future() -> dict[str, Any]:
    """Build a UST 10Y bond future fixture backed by QuantLib ``BondForward``."""
    npv, futures_price = _bond_future_metrics(TREASURY_RATE, REPO_RATE)
    dv01 = central_difference(lambda shift: _bond_future_metrics(TREASURY_RATE + shift, REPO_RATE + shift)[0], 0.0)

    reason = (
        "QuantLib BondForward and Finstack BondFuture evaluate the identical carry-adjusted forward "
        "clean CTD price on matched 30/360 continuous curves with zero settlement days and an interim "
        "coupon on 2026-05-15; only floating-point evaluation order differs."
    )
    meta = metadata(
        name="ust_10y_bond_future_quantlib",
        domain="fixed_income.bond_future",
        description="QuantLib native BondForward benchmark for a 10Y bond future on a one-bond basket with a repo curve.",
        product="bond_future",
        source_detail=(
            f"QuantLib {ql.__version__} BondForward over FixedRateBond (4.25% semi-annual, 30/360 "
            f"BondBasis, Following, WeekendsOnly, 0 settlement days). Bond curve USD-TREASURY={TREASURY_RATE}, "
            f"financing/income curve USD-REPO={REPO_RATE}, fixed conversion factor {CONVERSION_FACTOR}. "
            "DV01 is a simultaneous ±1 bp parallel shift of both USD-TREASURY and USD-REPO."
        ),
    )
    meta["captured_on"] = meta["last_reviewed_on"] = CAPTURED_ON
    return {
        "schema": SCHEMA,
        "metadata": meta,
        "kind": "pricing",
        "model": "bond_future_clean_price_proxy",
        "market": market_snapshot([
            _bond_discount_curve("USD-TREASURY", TREASURY_RATE),
            _bond_discount_curve("USD-REPO", REPO_RATE),
        ]),
        "instrument": {
            "schema": "finstack_quant.instrument/1",
            "instrument": {
                "type": "bond_future",
                "spec": {
                    "id": "UST-10Y-BOND-FUTURE-QUANTLIB",
                    "terms": {
                        "contracts": CONTRACTS,
                        "currency": "USD",
                        "entry_price": ENTRY_PRICE,
                        "last_trading_date": LAST_TRADING_DATE,
                        "multiplier": MULTIPLIER,
                        "position": "long",
                        "settlement": {"type": "cash"},
                        "settlement_date": SETTLEMENT_DATE,
                    },
                    "delivery_start": DELIVERY_START,
                    "repo_day_count": "act_360",
                    "deliverable_basket": [
                        {
                            "bond": {
                                "id": "US-CTD-10Y-QL",
                                "notional": {"amount": "100000", "currency": "USD"},
                                "issue_date": ISSUE_DATE,
                                "maturity": MATURITY_DATE,
                                "cashflow_spec": {
                                    "fixed": {
                                        "coupon_type": "cash",
                                        "rate": str(COUPON_RATE),
                                        "schedule": {
                                            "frequency": {"count": 6, "unit": "months"},
                                            "day_count": "30_360",
                                            "business_day_convention": "following",
                                            "calendar_id": "weekends_only",
                                            "stub": "short_front",
                                            "adjust_accrual_dates": True,
                                            "grid": "natural",
                                        },
                                    }
                                },
                                "quote_compounding": {"periodic": 2},
                                "discount_curve_id": "USD-TREASURY",
                                "credit_curve_id": None,
                                "call_put": None,
                                "settlement_days": 0,
                                "settlement_calendar_id": "weekends_only",
                                "ex_coupon_days": 0,
                                "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                            },
                            "conversion_factor": CONVERSION_FACTOR,
                        }
                    ],
                    "discount_curve_id": "USD-TREASURY",
                    "repo_curve_id": "USD-REPO",
                    "attributes": {"tags": ["golden", "quantlib"], "meta": {}},
                },
            },
        },
        "expected": {"npv": npv, "futures_price": futures_price, "dv01": dv01},
        "tolerances": {
            "npv": tolerance(1e-2, reason),
            "futures_price": tolerance(1e-6, reason),
            "dv01": {"rel": 1e-4, "tolerance_reason": reason},
        },
    }


BOND_FUTURE_BUILDERS: dict[str, tuple[str, Callable[[], dict[str, Any]]]] = {
    "bond_future": ("bond_future/ust_10y_bond_future_quantlib.json", build_bond_future),
}
