"""Regenerate ``tranche_risk.json`` from a NumPy one-factor Gaussian tranche model.

Run from the repository root::

    uv run --no-sync python -m goldens.data.valuations.generate_tranche_risk

The pool is 125 equal names. Given the common factor, the number of defaults is
binomial. Losses settle at each daily close. Premium for a day accrues on the balance
left by the close before it, as CREDIT-18 in ``docs/decisions/financial`` sets out. The
script imports nothing from the engine.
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
# Pool loss after each number of defaults.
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


def capped_loss(cap: float, default_probability: np.ndarray, correlation: float, names: int) -> np.ndarray:
    """Expected loss of the live names below a cap, for each default probability.

    The loss falls short of the cap only for the few default counts below it, so the sum
    runs over those counts.
    """
    if cap == 0:
        return np.zeros_like(default_probability)
    threshold = np.array([NORMAL.inv_cdf(p) for p in default_probability])
    argument = (threshold[:, None] - math.sqrt(correlation) * FACTOR) / math.sqrt(2 * (1 - correlation))
    conditional = 0.5 * np.vectorize(math.erfc)(-argument)
    log_default = np.log(np.clip(conditional, 1e-300, None))
    log_survival = np.log1p(-np.clip(conditional, None, 1 - 1e-16))
    expected = np.full_like(threshold, cap)
    for count in np.flatnonzero(cap > LOSS):
        log_choose = math.lgamma(names + 1) - math.lgamma(count + 1) - math.lgamma(names - count + 1)
        probability = np.exp(log_choose + count * log_default + (names - count) * log_survival)
        expected -= (cap - LOSS[count]) * (probability @ MASS)
    return expected


def periods(maturity: date) -> list[tuple[date, date, date]]:
    """First accrual day, day after the last one, and payment day of each quarterly coupon.

    Periods roll on the 20th or the next weekday. The last one includes the maturity.
    """
    rolls = [date(2024, 12, 20)]
    rolls += [date(year, month, 20) for year in range(2025, maturity.year + 1) for month in (3, 6, 9, 12)]
    dates = [weekday(day) for day in rolls if day < maturity]
    rows = [(start, end, end) for start, end in itertools.pairwise(dates)]
    return [*rows, (dates[-1], maturity + timedelta(days=1), weekday(maturity))]


def weekday(day: date) -> date:
    """The day itself, or the Monday after a weekend."""
    return day + timedelta(days=7 - day.weekday() if day.weekday() >= 5 else 0)


Flows = list[tuple[date, float]]


def legs(tranche: Tranche, correlation: float, names: int = NAMES) -> tuple[Flows, Flows]:
    """Expected losses and running premium per unit of notional and of coupon, by date.

    With fewer names than the pool had, the others defaulted at the valuation date for a
    loss below the attachment point.
    """
    closes = [AS_OF + timedelta(days=d) for d in range(1, (tranche.maturity - AS_OF).days + 1)]
    probability = np.array([-math.expm1(-cumulative_hazard(tranche.hazard_knots, years(day))) for day in closes])
    settled = LOSS[NAMES - names]
    above = capped_loss(tranche.detach - settled, probability, correlation, names)
    below = capped_loss(max(tranche.attach - settled, 0.0), probability, correlation, names)
    # Share of the tranche lost by each close. Nothing is lost through the valuation date.
    losses = [0.0, *((above - below) / (tranche.detach - tranche.attach))]
    protection = [(day, losses[i + 1] - losses[i]) for i, day in enumerate(closes)]
    premium = []
    for start, end, payment in periods(tranche.maturity):
        opening = ((start + timedelta(days=d) - AS_OF).days - 1 for d in range((end - start).days))
        balance = math.fsum(1 - losses[max(i, 0)] for i in opening)
        premium.append((payment, balance / 360))
    return protection, premium


def cashflows(tranche: Tranche, correlation: float, names: int = NAMES) -> Flows:
    """Expected dated flows per unit of notional: running coupon and losses."""
    sign = 1.0 if tranche.seller else -1.0
    protection, premium = legs(tranche, correlation, names)
    return [(day, -sign * loss) for day, loss in protection] + [(day, sign * COUPON * part) for day, part in premium]


def triangle(t: float, tenor: str | None) -> float:
    """Share of a zero-rate move at time t: all of it, or a triangle around one key tenor."""
    if tenor is None:
        return 1.0
    grid = list(KEY_TENORS.values())
    return float(np.interp(t, grid, [float(node == KEY_TENORS[tenor]) for node in grid]))


def value(tranche: Tranche, flows: Flows, move: float = 0.0, tenor: str | None = None) -> float:
    """Present value after a move of the continuous zero rate."""
    return NOTIONAL * math.fsum(
        amount * discount(tranche, day) * math.exp(-move * years(day) * triangle(years(day), tenor))
        for day, amount in flows
    )


def rate_risk(tranche: Tranche, flows: Flows, tenor: str | None = None) -> float:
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
                "at": "2026-12-31",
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
