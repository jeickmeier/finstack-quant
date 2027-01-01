"""Regenerate ``future_option_american.json`` from QuantLib's Leisen-Reimer tree.

Run from the repository root::

    uv run --no-sync python -m goldens.data.valuations.generate_future_option_american

A Black-Scholes process whose dividend and risk-free curves are the same has no
drift, so its spot is a futures price. The script imports nothing from the engine.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from goldens.generators.quantlib.common import market_snapshot

OUT = Path(__file__).resolve().parent / "future_option_american.json"

AS_OF, EXPIRY = ql.Date(1, 1, 2026), ql.Date(14, 12, 2026)
FUTURES_PRICE, STRIKE, VOLATILITY = 100.0, 100.0, 0.20
DISCOUNT_KNOTS = [(0.0, 1.0), (2.0, 0.90)]
# Futures price shift of the delta, relative to the price.
DELTA_SHIFT = 1e-4


def unit_price(futures_price: float, steps: int) -> float:
    """American call on one unit of the future."""
    time, factor = DISCOUNT_KNOTS[-1]
    clock = ql.Actual365Fixed()
    rate = ql.YieldTermStructureHandle(ql.FlatForward(AS_OF, -math.log(factor) / time, clock))
    volatility = ql.BlackVolTermStructureHandle(ql.BlackConstantVol(AS_OF, ql.NullCalendar(), VOLATILITY, clock))
    process = ql.BlackScholesMertonProcess(ql.QuoteHandle(ql.SimpleQuote(futures_price)), rate, rate, volatility)
    option = ql.VanillaOption(ql.PlainVanillaPayoff(ql.Option.Call, STRIKE), ql.AmericanExercise(AS_OF, EXPIRY))
    option.setPricingEngine(ql.BinomialVanillaEngine(process, "lr", steps))
    return option.NPV()


def delta(steps: int) -> float:
    """Central difference of the value."""
    shift = FUTURES_PRICE * DELTA_SHIFT
    up, down = unit_price(FUTURES_PRICE + shift, steps), unit_price(FUTURES_PRICE - shift, steps)
    return (up - down) / (2 * shift)


def instrument() -> dict[str, Any]:
    """Call that delivers the future on exercise, without a tree size."""
    return {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "interest_rate_future_option",
            "spec": {
                "id": "AMERICAN-FUTURE-CALL",
                "terms": {
                    "underlying": "UNDERLYING-FUTURE",
                    "futures_price": FUTURES_PRICE,
                    "strike": STRIKE,
                    "contracts": 1.0,
                    "multiplier": 1.0,
                    "currency": "USD",
                    "option_type": "call",
                    "position": "long",
                    "exercise_style": "american",
                    "expiry": EXPIRY.ISO(),
                    "settlement": {
                        "type": "future",
                        "underlying_last_trading_date": "2026-12-16",
                        "underlying_settlement_date": "2026-12-17",
                        "underlying_settlement_price": None,
                    },
                    "model": "black76",
                    "premium_style": "premium_paid",
                    "day_count": "act_365f",
                    "discount_curve_id": "USD-OIS",
                    "underlying_price_change_per_bp": -0.01,
                },
                "instrument_pricing_overrides": {"market_quotes": {"implied_volatility": VOLATILITY}},
                "metric_pricing_overrides": {"bump_config": {"spot_bump_decimal": DELTA_SHIFT}},
                "attributes": {},
            },
        },
    }


def main() -> None:
    """Write the fixture."""
    ql.Settings.instance().evaluationDate = AS_OF
    suite = {
        "meta": {
            "suite_id": "future_option_american",
            "description": "Value and delta of an American option on a future, by tree size",
            "reference_source": {
                "name": "QuantLib BinomialVanillaEngine, Leisen-Reimer tree",
                "version": ql.__version__,
            },
            "generated": {
                "at": "2026-12-30",
                "by": "generate_future_option_american.py",
                "command": "uv run --no-sync python -m goldens.data.valuations.generate_future_option_american",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {
                "as_of": AS_OF.ISO(),
                # Roundoff collected over the tree, and that roundoff divided by the shift.
                "tolerance": {"pv": 1e-9, "delta": 1e-8},
                "market": market_snapshot([
                    {
                        "type": "discount",
                        "id": "USD-OIS",
                        "base": AS_OF.ISO(),
                        "day_count": "act_365f",
                        "knot_points": DISCOUNT_KNOTS,
                        "interp_style": "monotone_convex",
                        "extrapolation": "extend",
                        "rate_calibration": None,
                    }
                ])["data"],
                "instrument": instrument(),
            },
        },
        "cases": [
            {"steps": 201, "pv": unit_price(FUTURES_PRICE, 201), "delta": delta(201)},
            {"steps": 401, "pv": unit_price(FUTURES_PRICE, 401), "delta": delta(401)},
            {"steps": 801, "pv": unit_price(FUTURES_PRICE, 801)},
        ],
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
