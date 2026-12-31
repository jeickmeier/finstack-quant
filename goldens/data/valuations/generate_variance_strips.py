"""Regenerate ``variance_strips.json`` from QuantLib calendars and Black premiums.

Run from the repository root::

    uv run --no-sync python -m goldens.data.valuations.generate_variance_strips

Each daily return after the valuation date has the expected square ``q + (g + c - q/2)**2``.
Here ``q`` is the variance that the option strips assign to the interval, ``c`` its log carry
and ``g`` the move since the last close when the interval has already begun. A swap that starts
later takes the difference between the strips to both ends of each interval.

A strip integrates ``2 * premium / strike**2`` by trapezoids over the quoted strikes, the
forward, and 64 strikes on each side of the forward at one eighth of a standard deviation.
Beyond the quoted range the volatility stays flat, and those two integrals are exact lognormal
moments. The engine documents the same strikes and wings, so the values check its arithmetic,
dates, carry and discounting, not its choice of mesh. The script imports nothing from it.

References:
- Demeterfi, K., Derman, E., Kamal, M. and Zou, J. (1999), "More Than You Ever Wanted
  to Know About Volatility Swaps", Goldman Sachs Quantitative Strategies.
- Broadie, M. and Jain, A. (2008), "The Effect of Jumps and Discrete Sampling on Volatility
  and Variance Swaps", *International Journal of Theoretical and Applied Finance*, 11(8).
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from datetime import date
from itertools import pairwise
import json
import math
from pathlib import Path
from statistics import NormalDist
from typing import Any

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

OUT = Path(__file__).resolve().parent / "variance_strips.json"
NORMAL = NormalDist()
TOLERANCE = 1e-5

NOTIONAL, STRIKE_VARIANCE, ANNUAL = 1_000_000.0, 0.04, 252
CENTER_NODES, NODES_PER_DEVIATION = 64, 8

USD_EQUITY = [
    (0.0, 1.0),
    (0.25, 0.995),
    (0.5, 0.990),
    (1.0, 0.980),
    (2.0, 0.960),
    (3.0, 0.940),
    (5.0, 0.900),
    (7.0, 0.860),
    (10.0, 0.800),
]
USD_FX = [(0.0, 1.0), (1.0, 0.9512), (2.0, 0.9048), (5.0, 0.7788), (10.0, 0.6065)]
EUR_FX = [(0.0, 1.0), (1.0, 0.9704), (2.0, 0.9418), (5.0, 0.8607), (10.0, 0.7408)]
SPX, SPX_YIELD, SPX_VOLATILITY = 5000.0, 0.015, 0.28
EURUSD, EURUSD_VOLATILITY = 1.10, 0.10

FED = ql.UnitedStates(ql.UnitedStates.FederalReserve)
CALENDARS = {"variance_swap": FED, "fx_variance_swap": ql.JointCalendar(ql.TARGET(), FED)}


@dataclass(frozen=True)
class Swap:
    """One contract and the strikes quoted in its market."""

    id: str
    kind: str
    as_of: date
    start: date
    maturity: date
    # Either the strikes, or a range of whole multiples of a unit.
    strikes: list[float] | dict[str, float]
    # The published close on the valuation date, when the first return has begun.
    opening_close: float | None = None


def strike_range(first: int, last: int, unit: float) -> dict[str, float]:
    """Evenly spaced strikes, from and to a whole multiple of the unit."""
    return {"first": first, "last": last, "unit": unit}


JAN1, JAN2, JUL1 = date(2025, 1, 1), date(2025, 1, 2), date(2025, 7, 1)
COARSE = [4500.0, 4800.0, 5000.0, 5200.0, 5500.0]
DENSE = strike_range(300, 2050, 0.001)
SWAPS = [
    Swap("equity_one_day_forward", "variance_swap", JAN1, JAN2, date(2025, 1, 3), COARSE),
    Swap("equity_6m", "variance_swap", JAN1, JAN2, JUL1, COARSE),
    # 125 expiries of 8,000 options, which is the engine's limit.
    Swap("equity_6m_million_options", "variance_swap", JAN1, JAN2, JUL1, strike_range(1066, 8935, 1.0)),
    Swap("fx_2y", "fx_variance_swap", date(2024, 1, 2), date(2024, 1, 2), date(2026, 1, 2), DENSE, 1.09),
    Swap("fx_one_day_in_six_months", "fx_variance_swap", JAN1, JUL1, date(2025, 7, 2), DENSE),
    Swap("fx_6m", "fx_variance_swap", JAN1, JAN2, JUL1, DENSE),
    # 100 expiries of 10,000 options.
    Swap(
        "fx_million_options",
        "fx_variance_swap",
        JAN1,
        JAN2,
        date(2025, 5, 29),
        strike_range(1500, 11369, 0.0002),
    ),
]


def quoted_strikes(strikes: list[float] | dict[str, float]) -> list[float]:
    """Write out a strike range."""
    if isinstance(strikes, list):
        return strikes
    return [i * strikes["unit"] for i in range(int(strikes["first"]), int(strikes["last"]) + 1)]


def observation_dates(swap: Swap) -> list[date]:
    """Every joint business day from the start to maturity."""
    days = CALENDARS[swap.kind].businessDayList(ql.Date.from_date(swap.start), ql.Date.from_date(swap.maturity))
    return [day.to_date() for day in days]


def log_discount(knots: list[tuple[float, float]], years: float) -> float:
    """Log discount factor, linear between the knots."""
    times, factors = zip(*knots, strict=True)
    return float(np.interp(years, times, np.log(factors)))


def log_forward(kind: str) -> Callable[[float], float]:
    """Log of the forward at each time."""
    if kind == "variance_swap":
        return lambda t: math.log(SPX) - SPX_YIELD * t - log_discount(USD_EQUITY, t)
    return lambda t: math.log(EURUSD) + log_discount(EUR_FX, t) - log_discount(USD_FX, t)


def wing(strike: float, forward: float, deviation: float, side: int) -> float:
    """Flat-volatility strip from an outer strike to zero (side -1) or to infinity (side 1).

    This is twice the mean of ``S/k - 1 - ln(S/k)`` over the prices ``S`` beyond the strike ``k``.
    """
    move = math.log(forward / strike)
    d2 = move / deviation - deviation / 2
    share = forward / strike * NORMAL.cdf(side * (d2 + deviation))
    probability = NORMAL.cdf(side * d2)
    return 2 * (share - probability * (1 + move - deviation**2 / 2) - side * deviation * NORMAL.pdf(d2))


def strip_variance(quoted: list[float], forward: float, deviation: float) -> float:
    """Total variance to one expiry."""
    low, high = quoted[0], quoted[-1]
    center = [
        forward * math.exp(j * deviation / NODES_PER_DEVIATION) for j in range(-CENTER_NODES, CENTER_NODES + 1) if j
    ]
    strikes = sorted({*quoted, forward, *(k for k in center if low < k < high)})

    def integrand(strike: float) -> float:
        side = ql.Option.Call if strike > forward else ql.Option.Put
        return float(ql.blackFormula(side, strike, forward, deviation)) / strike**2

    values = [integrand(strike) for strike in strikes]
    panels = (
        (right - left) * (at_left + at_right)
        for (left, right), (at_left, at_right) in zip(pairwise(strikes), pairwise(values), strict=True)
    )
    return math.fsum([*panels, wing(low, forward, deviation, -1), wing(high, forward, deviation, 1)])


def present_value(swap: Swap) -> float:
    """Expected variance less the strike, paid at maturity. The equity swap pays variance."""
    equity = swap.kind == "variance_swap"
    volatility = SPX_VOLATILITY if equity else EURUSD_VOLATILITY
    quoted, forward = quoted_strikes(swap.strikes), log_forward(swap.kind)
    times = [(day - swap.as_of).days / 365 for day in observation_dates(swap)]
    total = [strip_variance(quoted, math.exp(forward(t)), volatility * math.sqrt(t)) if t else 0.0 for t in times]
    moves = [0.0] * (len(times) - 1)
    if swap.opening_close is not None:
        moves[0] = forward(0.0) - math.log(swap.opening_close)
    squares = []
    for i, move in enumerate(moves):
        variation = total[i + 1] - total[i]
        mean = move + forward(times[i + 1]) - forward(times[i]) - variation / 2
        squares.append(variation + mean**2)
    variance = ANNUAL * math.fsum(squares) / len(squares)
    discount = math.exp(log_discount(USD_EQUITY if equity else USD_FX, times[-1]))
    return (-1 if equity else 1) * NOTIONAL * discount * (variance - STRIKE_VARIANCE)


def instrument(swap: Swap) -> dict[str, Any]:
    """Contract in the engine's JSON form."""
    equity = swap.kind == "variance_swap"
    spec: dict[str, Any] = {
        "id": swap.id,
        "notional": {"amount": str(int(NOTIONAL)), "currency": "USD"},
        "strike_variance": STRIKE_VARIANCE,
        "start_date": swap.start.isoformat(),
        "maturity": swap.maturity.isoformat(),
        "settlement_date": swap.maturity.isoformat(),
        "publication": {
            "as_of": swap.as_of.isoformat(),
            "phase": "released",
            "source": "official",
            "version": "final",
            "basis": "raw",
        },
        "payment": {"status": "unpaid"},
        "observation_frequency": {"count": 1, "unit": "days"},
        "observation_business_day_convention": "following",
        "observation_end_of_month": False,
        "realized_var_method": "close_to_close",
        "trading_days_per_year": float(ANNUAL),
        "side": "pay" if equity else "receive",
        "day_count": "act_365f",
        "vol_surface_id": "VOL",
        "attributes": {},
    }
    if equity:
        spec |= {
            "underlying_ticker": "SPX",
            "observation_calendar_id": "USNY",
            "spot_id": "SPX",
            "div_yield_id": "SPX-DIVYIELD",
            "discount_curve_id": "USD-OIS",
        }
    else:
        spec |= {
            "base_currency": "EUR",
            "quote_currency": "USD",
            "base_calendar_id": "TARGET2",
            "quote_calendar_id": "USNY",
            "fixing_value_lag_days": 0,
            "spot_id": "EURUSD",
            "domestic_discount_curve_id": "USD-OIS",
            "foreign_discount_curve_id": "EUR-OIS",
        }
    return {"schema": "finstack_quant.instrument/1", "instrument": {"type": swap.kind, "spec": spec}}


def market(swap: Swap) -> dict[str, Any]:
    """Market in the engine's JSON form. The tests write out the strikes and the flat quotes."""
    equity = swap.kind == "variance_swap"
    curves = {"USD-OIS": USD_EQUITY} if equity else {"USD-OIS": USD_FX, "EUR-OIS": EUR_FX}
    series = []
    if swap.opening_close is not None:
        series.append({
            "id": "EURUSD",
            "authority": {"source": "official", "version": "final", "basis": "raw"},
            "interpolation": "step",
            "extrapolation": "error",
            "observations": [(swap.as_of.isoformat(), swap.opening_close)],
        })
    return {
        "schema_version": 1,
        "curves": [
            {
                "type": "discount",
                "id": name,
                "base": swap.as_of.isoformat(),
                "day_count": "act_365f",
                "knot_points": knots,
                "interp_style": "log_linear",
                "extrapolation": "extend",
                "rate_calibration": None,
                "fx_policy": None,
            }
            for name, knots in curves.items()
        ],
        "fx": None,
        "surfaces": [
            {
                "id": "VOL",
                "expiries": [0.001, 3.0],
                "secondary_values": [],
                "secondary_axis": "strike",
                "quote_type": "black_lognormal",
                "interpolation_mode": "vol",
                "vols_row_major": [],
            }
        ],
        "prices": {
            "SPX": {"price": {"amount": str(SPX), "currency": "USD"}},
            "SPX-DIVYIELD": {"unitless": SPX_YIELD},
        }
        if equity
        else {"EURUSD": {"unitless": EURUSD}},
        "series": series,
        "inflation_indices": [],
        "dividends": [],
        "credit_indices": [],
        "fx_delta_vol_surfaces": [],
        "vol_cubes": [],
        "hierarchy": None,
    }


def case(swap: Swap) -> dict[str, Any]:
    """One suite case. Only the longest swap lists its dates."""
    return {
        "id": swap.id,
        "as_of": swap.as_of.isoformat(),
        "instrument": instrument(swap),
        "market": market(swap),
        "volatility": SPX_VOLATILITY if swap.kind == "variance_swap" else EURUSD_VOLATILITY,
        "strikes": swap.strikes,
        "observation_dates": [day.isoformat() for day in observation_dates(swap)] if swap.id == "fx_2y" else None,
        "pv": present_value(swap),
    }


def main() -> None:
    """Write the fixture."""
    suite = {
        "meta": {
            "suite_id": "variance_strips",
            "description": "Observation dates and values of daily variance swaps from option strips",
            "reference_source": {
                "name": "QuantLib calendars and Black premiums",
                "version": ql.__version__,
            },
            "generated": {
                "at": "2026-12-30",
                "by": "generate_variance_strips.py",
                "command": "uv run --no-sync python -m goldens.data.valuations.generate_variance_strips",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {"tolerance": {"pv": TOLERANCE}},
        },
        "cases": [case(swap) for swap in SWAPS],
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
