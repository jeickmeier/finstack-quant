"""Regenerate ``tranche_risk.json`` from a NumPy one-factor Gaussian tranche model.

Run from the repository root::

    uv run --no-sync python -m goldens.data.valuations.generate_tranche_risk

The pool is 125 equal names. Given the common factor, the number of defaults is
binomial. The script imports nothing from the engine.
"""

from __future__ import annotations

from dataclasses import dataclass
from datetime import date, timedelta
import itertools
import json
import math
from pathlib import Path
from statistics import NormalDist
from typing import Any

import numpy as np

OUT = Path(__file__).resolve().parent / "tranche_risk.json"
NORMAL = NormalDist()

AS_OF = date(2025, 1, 1)
NAMES, RECOVERY, COUPON, NOTIONAL = 125, 0.40, 0.05, 10_000_000.0
CORRELATION_MOVE, RATE_MOVE = 0.01, 1e-4
KEY_TENORS = {
    "3m": 0.25,
    "6m": 0.5,
    "1y": 1.0,
    "2y": 2.0,
    "3y": 3.0,
    "5y": 5.0,
    "7y": 7.0,
    "10y": 10.0,
    "15y": 15.0,
    "20y": 20.0,
    "30y": 30.0,
}

NODES, WEIGHTS = np.polynomial.legendre.leggauss(400)
FACTOR = 10.0 * NODES
MASS = 10.0 * WEIGHTS * np.exp(-0.5 * FACTOR**2) / math.sqrt(2 * math.pi)
LOG_CHOOSE = np.array([
    math.lgamma(NAMES + 1) - math.lgamma(k + 1) - math.lgamma(NAMES - k + 1) for k in range(NAMES + 1)
])
LOSS = np.arange(NAMES + 1) * (1 - RECOVERY) / NAMES


@dataclass(frozen=True)
class Tranche:
    """One contract and its market."""

    id: str
    maturity: date
    attach: float
    detach: float
    # The protection seller receives the coupon.
    seller: bool
    correlation: float
    log_linear: bool
    discount_knots: list[tuple[float, float]]
    # Intensity up to each time in years; the last one continues.
    hazard_knots: list[tuple[float, float]]


CDX_KNOTS = [(0.0, 1.0), (1.0, 0.95), (3.0, 0.87), (5.0, 0.78), (7.0, 0.70), (10.0, 0.60)]
TRANCHES = [
    Tranche(
        id="cdx_ig_3_7",
        maturity=date(2029, 12, 20),
        attach=0.03,
        detach=0.07,
        seller=True,
        correlation=0.25,
        log_linear=True,
        discount_knots=CDX_KNOTS,
        hazard_knots=[(1.0, 0.010), (3.0, 0.014), (5.0, 0.020), (7.0, 0.027), (10.0, 0.032)],
    ),
    # Matures after the last roll date, so it ends with a short period.
    Tranche(
        id="cdx_ig_0_3",
        maturity=date(2029, 12, 31),
        attach=0.0,
        detach=0.03,
        seller=True,
        correlation=0.25,
        log_linear=True,
        discount_knots=CDX_KNOTS,
        hazard_knots=[(1.0, 0.01), (3.0, 0.0125), (5.0, 0.015), (7.0, 0.055 / 3), (10.0, 0.065 / 3)],
    ),
    # Bought protection on linear discount factors.
    Tranche(
        id="cdx_ig_0_3_bought",
        maturity=date(2030, 1, 1),
        attach=0.0,
        detach=0.03,
        seller=False,
        correlation=0.40,
        log_linear=False,
        discount_knots=[(0.0, 1.0), (1.0, 0.96), (5.0, 0.78), (10.0, 0.60), (30.0, 0.22)],
        hazard_knots=[(1.0, 0.01), (5.0, 0.02), (10.0, 0.025)],
    ),
]


def years(day: date) -> float:
    """ACT/365F time from the valuation date."""
    return (day - AS_OF).days / 365


def discount(tranche: Tranche, day: date) -> float:
    """Discount factor between the knots."""
    times, factors = zip(*tranche.discount_knots, strict=True)
    if tranche.log_linear:
        return math.exp(np.interp(years(day), times, np.log(factors)))
    return float(np.interp(years(day), times, factors))


def cumulative_hazard(knots: list[tuple[float, float]], t: float) -> float:
    """Integral of the stepped default intensity."""
    total = start = 0.0
    for stop, level in [*knots[:-1], (math.inf, knots[-1][1])]:
        total += level * (min(t, stop) - start)
        if t <= stop:
            break
        start = stop
    return total


def mean_default_fraction(hazard: float) -> float:
    """Mean default time within a period, as a share of it, given default in the period.

    This follows the tranche pricer's stated convention: the period's average
    intensity applies throughout it. Integrating over an intensity step inside a
    period instead moves the 3-7% tranche by USD 152 on USD 10m.
    """
    return 1 / hazard - 1 / math.expm1(hazard)


def equity_loss(detachment: float, default_probability: float, correlation: float) -> float:
    """Expected pool loss below a detachment point."""
    threshold = NORMAL.inv_cdf(default_probability)
    conditional = np.array([
        0.5 * math.erfc(-(threshold - math.sqrt(correlation) * z) / math.sqrt(2 * (1 - correlation))) for z in FACTOR
    ])
    conditional = np.clip(conditional, 1e-300, 1 - 1e-16)
    counts = np.arange(NAMES + 1)
    log_mass = LOG_CHOOSE + np.outer(np.log(conditional), counts) + np.outer(np.log1p(-conditional), NAMES - counts)
    return float(MASS @ (np.exp(log_mass) @ np.minimum(LOSS, detachment)))


def periods(maturity: date) -> list[tuple[date, date, date]]:
    """Quarterly accruals from roll date to roll date, paid on the next weekday."""
    rolls = [date(2024, 12, 20)]
    rolls += [date(year, month, 20) for year in range(2025, maturity.year + 1) for month in (3, 6, 9, 12)]
    dates = [day for day in rolls if day < maturity] + [maturity]
    rows = []
    for start, end in itertools.pairwise(dates):
        payment = end
        while payment.weekday() >= 5:
            payment += timedelta(days=1)
        rows.append((start, end, payment))
    return rows


def cashflows(tranche: Tranche, correlation: float) -> list[tuple[date, float]]:
    """Expected dated flows per unit of notional: running coupon and losses."""
    sign = 1.0 if tranche.seller else -1.0
    flows = []
    eroded = 0.0
    for start, end, payment in periods(tranche.maturity):
        begin = max(start, AS_OF)
        hazard = cumulative_hazard(tranche.hazard_knots, years(end))
        probability = 1 - math.exp(-hazard)
        above = equity_loss(tranche.detach, probability, correlation)
        below = equity_loss(tranche.attach, probability, correlation) if tranche.attach else 0.0
        loss = (above - below) / (tranche.detach - tranche.attach)
        fraction = mean_default_fraction(hazard - cumulative_hazard(tranche.hazard_knots, years(begin)))
        accrual = (end - start).days / 360 * (1 - eroded)
        unpaid = (1 - fraction) * (end - begin).days / 360 * (loss - eroded)
        paid_on = begin + timedelta(days=round(fraction * (end - begin).days))
        flows.append((payment, sign * COUPON * (accrual - unpaid)))
        flows.append((paid_on, -sign * (loss - eroded)))
        eroded = loss
    return flows


def triangle(t: float, tenor: str | None) -> float:
    """Share of a zero-rate move at time t: all of it, or a triangle around one key tenor."""
    if tenor is None:
        return 1.0
    grid = list(KEY_TENORS.values())
    return float(np.interp(t, grid, [float(node == KEY_TENORS[tenor]) for node in grid]))


def value(tranche: Tranche, flows: list[tuple[date, float]], move: float = 0.0, tenor: str | None = None) -> float:
    """Present value after a move of the continuous zero rate."""
    return NOTIONAL * math.fsum(
        amount * discount(tranche, day) * math.exp(-move * years(day) * triangle(years(day), tenor))
        for day, amount in flows
    )


def rate_risk(tranche: Tranche, flows: list[tuple[date, float]], tenor: str | None = None) -> float:
    """Half the difference between the values after a move up and down."""
    return (value(tranche, flows, RATE_MOVE, tenor) - value(tranche, flows, -RATE_MOVE, tenor)) / 2


def case(tranche: Tranche) -> dict[str, Any]:
    """One contract with its inputs and expected results."""
    flows = cashflows(tranche, tranche.correlation)
    up, down = (
        value(tranche, cashflows(tranche, tranche.correlation + move)) for move in (CORRELATION_MOVE, -CORRELATION_MOVE)
    )
    return {
        "id": tranche.id,
        "as_of": AS_OF.isoformat(),
        "maturity": tranche.maturity.isoformat(),
        "names": NAMES,
        "recovery": RECOVERY,
        "attach_pct": round(100 * tranche.attach, 9),
        "detach_pct": round(100 * tranche.detach, 9),
        "coupon_bp": round(1e4 * COUPON, 9),
        "notional": NOTIONAL,
        "side": "receive" if tranche.seller else "pay",
        "correlation": tranche.correlation,
        "discount_interpolation": "log_linear" if tranche.log_linear else "linear",
        "discount_knots": tranche.discount_knots,
        "hazard_knots": tranche.hazard_knots,
        "pv": value(tranche, flows),
        # Per correlation point.
        "correlation_delta": (up - down) / 2,
        # Per basis point.
        "dv01": rate_risk(tranche, flows),
        "key_rate_dv01": {tenor: rate_risk(tranche, flows, tenor) for tenor in KEY_TENORS},
    }


def main() -> None:
    """Write the fixture."""
    suite = {
        "meta": {
            "suite_id": "tranche_risk",
            "description": "Value, correlation delta and rate risk of index tranches",
            "reference_source": {
                "name": "Conditional binomial pool over a Gaussian factor",
                "version": f"NumPy {np.__version__}",
            },
            "generated": {
                "at": "2026-12-30",
                "by": "generate_tranche_risk.py",
                "command": "uv run --no-sync python -m goldens.data.valuations.generate_tranche_risk",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {"tolerance": {"pv": 0.01, "correlation_delta": 0.01, "dv01": 5e-6}},
        },
        "cases": [case(tranche) for tranche in TRANCHES],
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
