"""Regenerate ``rate_risk.json`` from QuantLib calendars, schedules and interpolations.

Run from the repository root::

    uv run --no-sync python -m goldens.data.valuations.generate_rate_risk

Five bullet bonds, three payer swaps and two payer swaptions are discounted on a Hagan-West
monotone-convex curve and projected on a log-linear three-month curve. The
script imports nothing from the engine.
"""

from __future__ import annotations

from bisect import bisect_right
from collections.abc import Callable
from functools import cache
import itertools
import json
import math
from pathlib import Path
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from goldens.generators.quantlib.common import market_snapshot

OUT = Path(__file__).resolve().parent / "rate_risk.json"

AS_OF = ql.Date(1, 1, 2025)
BOND_NOTIONAL, COUPON = 1_000_000, 0.05
SWAP_NOTIONAL, FIXED_RATE = 10_000_000, 0.04
SWAPTION_EXPIRY = AS_OF + ql.Period(1, ql.Years)
VOLATILITY = 0.20
BUMP = 1e-4
BUCKETS = [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0]

SETTLEMENT = ql.UnitedStates(ql.UnitedStates.Settlement)
SOFR = ql.UnitedStates(ql.UnitedStates.SOFR)

DISCOUNT_KNOTS = [
    (0.0, 1.0),
    (0.25, 0.99),
    (0.5, 0.98),
    (1.0, 0.96),
    (2.0, 0.92),
    (3.0, 0.885),
    (5.0, 0.82),
    (7.0, 0.76),
    (10.0, 0.68),
    (15.0, 0.57),
    (20.0, 0.48),
    (30.0, 0.35),
]
# The projection curve integrates an instantaneous forward that is linear between these points.
FORWARD_POINTS = [
    (0.0, 0.035),
    (0.25, 0.036),
    (0.5, 0.037),
    (1.0, 0.038),
    (2.0, 0.040),
    (3.0, 0.042),
    (5.0, 0.045),
    (7.0, 0.047),
    (10.0, 0.050),
    (15.0, 0.053),
    (20.0, 0.055),
    (30.0, 0.057),
]
# Knot spacing up to each time.
PROJECTION_GRID = [(7.0, 0.125), (10.0, 0.1875), (20.0, 0.3125), (30.0, 0.625)]

Factor = Callable[[float], float]
Value = Callable[[Factor, Factor], float]


def projection_knots() -> list[tuple[float, float]]:
    """Projection factors on the grid, to 15 decimals."""
    times = [0.0]
    for stop, step in PROJECTION_GRID:
        while times[-1] < stop:
            times.append(times[-1] + step)
    nodes, levels = (ql.Array(list(column)) for column in zip(*FORWARD_POINTS, strict=True))
    forward = ql.LinearInterpolation(nodes, levels)
    # Every forward point is a knot, so the trapezium is exact.
    areas = itertools.accumulate((b - a) * (forward(a) + forward(b)) / 2 for a, b in itertools.pairwise(times))
    return [(0.0, 1.0), *((t, round(math.exp(-area), 15)) for t, area in zip(times[1:], areas, strict=True))]


def hagan_west(knots: list[tuple[float, float]]) -> Factor:
    """Discount factor under monotone-convex forwards, flat after the last knot."""
    times = [t for t, _ in knots]
    averages = [math.log(p / q) / (u - t) for (t, p), (u, q) in itertools.pairwise(knots)]
    # QuantLib ignores the first level. Quadraticity 0 and monotonicity 1 select the Hagan-West curve.
    forward = ql.ConvexMonotoneInterpolation(ql.Array(times), ql.Array([averages[0], *averages]), 0.0, 1.0, False)
    integral = ql.GaussKronrodAdaptive(1e-14, 100_000)

    @cache
    def factor(t: float) -> float:
        knot, value = knots[bisect_right(times, t) - 1]
        return value if t == knot else value * math.exp(-integral(lambda s: forward(s, True), knot, t))

    return factor


def log_linear(knots: list[tuple[float, float]]) -> Factor:
    """Projection factor, log-linear between and after the knots."""
    interpolation = ql.LinearInterpolation(ql.Array([t for t, _ in knots]), ql.Array([math.log(p) for _, p in knots]))
    return lambda t: math.exp(interpolation(t, True))


def years(day: ql.Date) -> float:
    """ACT/365F time from the valuation date."""
    return ql.Actual365Fixed().yearFraction(AS_OF, day)


def periods(first: ql.Date, tenor: int, months: int) -> list[tuple[ql.Date, ql.Date, float]]:
    """Unadjusted accrual dates and the time of the payment, on US settlement days."""
    schedule = ql.Schedule(
        first,
        first + ql.Period(tenor, ql.Years),
        ql.Period(months, ql.Months),
        ql.NullCalendar(),
        ql.Unadjusted,
        ql.Unadjusted,
        ql.DateGeneration.Backward,
        False,
    )
    return [(a, b, years(SETTLEMENT.adjust(b, ql.ModifiedFollowing))) for a, b in itertools.pairwise(schedule)]


def fixed_flows(first: ql.Date, tenor: int, amount: float) -> list[tuple[float, float]]:
    """Semiannual 30/360 interest on an annual amount, as payment time and cash."""
    day_count = ql.Thirty360(ql.Thirty360.BondBasis)
    return [(paid, amount * day_count.yearFraction(a, b)) for a, b, paid in periods(first, tenor, 6)]


def bond(tenor: int) -> Value:
    """Coupons and principal."""
    flows = fixed_flows(AS_OF, tenor, BOND_NOTIONAL * COUPON)
    flows.append((flows[-1][0], BOND_NOTIONAL))
    return lambda discount, _: math.fsum(cash * discount(t) for t, cash in flows)


def floating_leg(first: ql.Date, tenor: int) -> Value:
    """Quarterly term SOFR interest."""
    index = ql.IborIndex(
        "TermSOFR", ql.Period(3, ql.Months), 2, ql.USDCurrency(), SOFR, ql.ModifiedFollowing, False, ql.Actual360()
    )
    coupons = []
    for start, end, paid in periods(first, tenor, 3):
        # The rate fixes on the accrual start, or the next SOFR day, and its loan starts two days later.
        borrowed = index.valueDate(SOFR.adjust(start, ql.Following))
        repaid = index.maturityDate(borrowed)
        accrual = SWAP_NOTIONAL * ql.Actual360().yearFraction(start, end)
        loan = index.dayCounter().yearFraction(borrowed, repaid)
        coupons.append((paid, accrual / loan, years(borrowed), years(repaid)))
    return lambda discount, projection: math.fsum(
        scale * (projection(a) / projection(b) - 1) * discount(t) for t, scale, a, b in coupons
    )


def swap(tenor: int) -> Value:
    """Term SOFR received against the fixed rate."""
    fixed = fixed_flows(AS_OF, tenor, SWAP_NOTIONAL * FIXED_RATE)
    interest = floating_leg(AS_OF, tenor)
    return lambda discount, projection: (
        interest(discount, projection) - math.fsum(cash * discount(t) for t, cash in fixed)
    )


def swaption(tenor: int, discount: Factor, projection: Factor) -> dict[str, float]:
    """Annuity per unit of notional, forward swap rate and Black value of the right to pay fixed."""
    annuity = math.fsum(accrual * discount(t) for t, accrual in fixed_flows(SWAPTION_EXPIRY, tenor, 1.0))
    forward = floating_leg(SWAPTION_EXPIRY, tenor)(discount, projection) / (SWAP_NOTIONAL * annuity)
    deviation = VOLATILITY * math.sqrt(years(SWAPTION_EXPIRY))
    black = ql.blackFormula(ql.Option.Call, FIXED_RATE, forward, deviation, annuity)
    return {"annuity": annuity, "forward": forward, "pv": SWAP_NOTIONAL * black}


def weight(bucket: int, t: float) -> float:
    """Triangular key-rate weight. The first and last buckets stay at one outside the grid."""
    levels = [float(i == bucket) for i in range(len(BUCKETS))]
    inside = min(max(t, BUCKETS[0]), BUCKETS[-1])
    return ql.LinearInterpolation(ql.Array(BUCKETS), ql.Array(levels))(inside)


def shifted(factor: Factor, size: float, shape: Factor) -> Factor:
    """Curve after a continuously compounded zero-rate shift."""
    return lambda t: factor(t) * math.exp(-size * shape(t) * t)


def risk(value: Value, discount: Factor, projection: Factor) -> dict[str, float]:
    """Value, parallel DV01 with both curves moved, and the total of the key rates of each curve."""

    def move(shape: Factor, *, move_discount: bool, move_projection: bool) -> float:
        up, down = (
            value(
                shifted(discount, size, shape) if move_discount else discount,
                shifted(projection, size, shape) if move_projection else projection,
            )
            for size in (BUMP, -BUMP)
        )
        return (up - down) / 2

    key_rates = [
        move(lambda t, i=i: weight(i, t), move_discount=on_discount, move_projection=not on_discount)
        for i in range(len(BUCKETS))
        for on_discount in (True, False)
    ]
    return {
        "pv": value(discount, projection),
        "dv01": move(lambda _: 1.0, move_discount=True, move_projection=True),
        "bucketed_dv01": math.fsum(key_rates),
    }


def money(amount: int) -> dict[str, str]:
    """US dollars in wire form."""
    return {"amount": str(amount), "currency": "USD"}


def bond_spec(tenor: int) -> dict[str, Any]:
    """US corporate bond."""
    return {
        "id": f"BOND-{tenor}Y",
        "notional": money(BOND_NOTIONAL),
        "issue_date": AS_OF.ISO(),
        "maturity": (AS_OF + ql.Period(tenor, ql.Years)).ISO(),
        "cashflow_spec": {
            "fixed": {
                "coupon_type": "cash",
                "rate": str(COUPON),
                "schedule": {
                    "frequency": {"count": 6, "unit": "months"},
                    "day_count": "30_360",
                    "business_day_convention": "modified_following",
                    "calendar_id": "usny",
                    "stub": "short_front",
                    "grid": "natural",
                    "payment_lag_days": 0,
                    "adjust_accrual_dates": False,
                },
            }
        },
        "quote_compounding": {"periodic": 2},
        "discount_curve_id": "USD-OIS",
        "settlement_days": 1,
        "attributes": {},
    }


def swap_legs(first: ql.Date, tenor: int) -> tuple[dict[str, Any], dict[str, Any]]:
    """Fixed leg, and a floating leg whose rate resets on the accrual start."""
    leg = {
        "discount_curve_id": "USD-OIS",
        "start": first.ISO(),
        "end": (first + ql.Period(tenor, ql.Years)).ISO(),
        "business_day_convention": "modified_following",
        "calendar_id": "usny",
        "stub": "none",
        "end_of_month": False,
        "payment_lag_days": 0,
    }
    fixed = {
        **leg,
        "rate": str(FIXED_RATE),
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "30_360",
    }
    floating = {
        **leg,
        "index_id": "USD-SOFR-3M",
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "0",
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "compounding": "simple",
        "reset_lag_days": 0,
    }
    return fixed, floating


def swap_spec(tenor: int) -> dict[str, Any]:
    """Payer swap."""
    fixed, floating = swap_legs(AS_OF, tenor)
    return {
        "id": f"IRS-{tenor}Y",
        "notional": money(SWAP_NOTIONAL),
        "side": "pay",
        "fixed_leg": fixed,
        "float_leg": floating,
        "attributes": {},
    }


def swaption_spec(tenor: int) -> dict[str, Any]:
    """European option to enter the payer swap on expiry."""
    fixed, floating = swap_legs(SWAPTION_EXPIRY, tenor)
    return {
        "id": f"SWAPTION-12Mx{tenor}Y",
        "notional": money(SWAP_NOTIONAL),
        "option_type": "call",
        "expiry": SWAPTION_EXPIRY.ISO(),
        "settlement": "physical",
        "cash_settlement_method": "collateralized_cash_price",
        "vol_model": "black",
        "vol_surface_id": "SWAPTION-VOL",
        "underlying_fixed_leg": fixed,
        "underlying_float_leg": floating,
        "attributes": {},
    }


def envelope(kind: str, spec: dict[str, Any]) -> dict[str, Any]:
    """Instrument in wire form."""
    return {"schema": "finstack_quant.instrument/1", "instrument": {"type": kind, "spec": spec}}


def curve(kind: str, curve_id: str, interpolation: str, knots: list[tuple[float, float]]) -> dict[str, Any]:
    """Curve in wire form."""
    return {
        "type": kind,
        "id": curve_id,
        "base": AS_OF.ISO(),
        "day_count": "act_365f",
        "knot_points": knots,
        "interp_style": interpolation,
        "extrapolation": "extend",
        "rate_calibration": None,
    }


def volatility_surface() -> dict[str, Any]:
    """Flat Black volatility in wire form."""
    expiries, strikes = [0.5, 2.0], [0.02, 0.06]
    return {
        "id": "SWAPTION-VOL",
        "expiry_clock": {"reference_date": AS_OF.ISO(), "day_count": "act_365f", "context": {}},
        "expiries": expiries,
        "secondary_values": strikes,
        "secondary_axis": "strike",
        "quote_type": "black_lognormal",
        "interpolation_mode": "vol",
        "vols_row_major": [VOLATILITY] * (len(expiries) * len(strikes)),
    }


def main() -> None:
    """Write the fixture."""
    projection_points = projection_knots()
    discount, projection = hagan_west(DISCOUNT_KNOTS), log_linear(projection_points)
    products = [("bond", bond, bond_spec, tenor) for tenor in (2, 5, 10, 20, 30)]
    products += [("interest_rate_swap", swap, swap_spec, tenor) for tenor in (5, 10, 30)]
    suite = {
        "meta": {
            "suite_id": "rate_risk",
            "description": "Value and rate risk of dollar bonds and swaps to 30 years, and swaption values",
            "reference_source": {
                "name": "QuantLib calendars, schedules, curve interpolations and blackFormula",
                "version": ql.__version__,
            },
            "generated": {
                "at": "2026-12-30",
                "by": "generate_rate_risk.py",
                "command": "uv run --no-sync python -m goldens.data.valuations.generate_rate_risk",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {
                "as_of": AS_OF.ISO(),
                # US dollars. It covers the roundoff of the summed cashflows.
                "tolerance": 1e-7,
                "market": market_snapshot(
                    [
                        curve("discount", "USD-OIS", "monotone_convex", DISCOUNT_KNOTS),
                        curve("forward", "USD-SOFR-3M", "log_linear", projection_points),
                    ],
                    surfaces=[volatility_surface()],
                )["data"],
                # Annuity in years and forward rate as a decimal.
                "swaption_rate_tolerance": 1e-12,
                "swaptions": [
                    {
                        "instrument": envelope("swaption", swaption_spec(tenor)),
                        **swaption(tenor, discount, projection),
                    }
                    for tenor in (5, 10)
                ],
            },
        },
        "cases": [
            {
                "instrument": envelope(kind, spec(tenor)),
                **risk(value(tenor), discount, projection),
            }
            for kind, value, spec, tenor in products
        ],
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
