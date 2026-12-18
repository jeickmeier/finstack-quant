"""Canonical typed market data used by notebook examples."""

from __future__ import annotations

from datetime import date, timedelta

from finstack_quant.core.market_data import (
    DiscountCurve,
    ForwardCurve,
    FxMatrix,
    HazardCurve,
    MarketContext,
    ScalarTimeSeries,
)

DEMO_AS_OF = date(2025, 1, 15)


def build_demo_market(as_of: date = DEMO_AS_OF) -> MarketContext:
    """Build the deterministic cross-asset market used by shared fixtures."""
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            as_of,
            [
                (0.0, 1.0),
                (0.25, 0.9888),
                (0.5, 0.9775),
                (1.0, 0.955),
                (2.0, 0.91),
                (3.0, 0.87),
                (5.0, 0.80),
                (10.0, 0.65),
            ],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    market.insert(
        DiscountCurve(
            "EUR-OIS",
            as_of,
            [(0.0, 1.0), (1.0, 0.97), (3.0, 0.91), (5.0, 0.85)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    market.insert(
        ForwardCurve(
            id="USD-SOFR-3M",
            base_date=as_of,
            # Projection factors for the 4.5%, 4.7%, 4.9%, 5.2% linear forward curve.
            knots=[
                (0.0, 1.0),
                (1.0, 0.9550419621907147),
                (3.0, 0.867621256485914),
                (10.0, 0.6092661980263268),
            ],
            interp="log_linear",
            extrapolation="extend",
            day_count="act_360",
            index_tenor="3M",
        )
    )
    market.insert(
        HazardCurve(
            "CORP-HAZARD",
            as_of,
            [(1.0, 0.02), (3.0, 0.024), (5.0, 0.028), (10.0, 0.032)],
            recovery_rate=0.40,
            day_count="act_365f",
        )
    )

    fixing_start = date(2023, 12, 1)
    fixings: list[tuple[date, float]] = []
    current = fixing_start
    while current <= as_of:
        elapsed = max((current - date(2024, 1, 1)).days, 0) / 365.0
        fixings.append((current, 0.045 + 0.003 * min(elapsed, 1.0)))
        current += timedelta(days=1)
    market.insert_fixing("USD-SOFR-3M", ScalarTimeSeries("USD-SOFR-3M", fixings, "step", "error"))

    market.insert_price("AAPL-SPOT", 185.0, "USD")
    market.insert_price("AAPL-DIV", 0.005)
    market.insert_price("SPX-SPOT", 5200.0, "USD")
    market.insert_price("SPX-DIV", 0.015)

    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.08)])
    market.insert_fx(fx)
    return market


def usd_sofr_curve(as_of: date) -> ForwardCurve:
    """Return the 5-knot downward-sloping USD-SOFR-3M forward curve."""
    return ForwardCurve(
        id="USD-SOFR-3M",
        base_date=as_of,
        # Integrated linear forwards of 5.2%, 4.8%, 4.5%, 4.3% and 4.1%.
        knots=[
            (0.0, 1.0),
            (1.0, 0.951229424500714),
            (3.0, 0.8667540688954889),
            (5.0, 0.7937394660352427),
            (10.0, 0.6433927065729562),
        ],
        interp="log_linear",
        extrapolation="extend",
        day_count="act_360",
        index_tenor="3M",
    )


def usd_sofr_fixings(as_of: date) -> ScalarTimeSeries:
    """Return flat 5% daily USD-SOFR-3M fixings from 2024-01-01 through *as_of*."""
    fixing_start = date(2024, 1, 1)
    return ScalarTimeSeries(
        "FIXING:USD-SOFR-3M",
        [
            (fixing_start + timedelta(days=offset), 0.05)
            for offset in range((as_of - fixing_start).days + 1)
        ],
        "step",
        "error",
    )
