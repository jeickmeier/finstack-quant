"""Regenerate ``tranche_risk.json`` from a NumPy one-factor Gaussian tranche model.

Run from the repository root::

    uv run --no-sync python -m goldens.data.valuations.generate_tranche_risk

The pool is 125 equal names. Given the common factor, the number of defaults is
binomial. The script imports nothing from the engine.
"""

from __future__ import annotations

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
NAMES, RECOVERY = 125, 0.40
ATTACH, DETACH, COUPON, NOTIONAL = 0.03, 0.07, 0.05, 10_000_000.0
CORRELATION, CORRELATION_MOVE = 0.25, 0.01
DISCOUNT_KNOTS = [(0.0, 1.0), (1.0, 0.95), (3.0, 0.87), (5.0, 0.78), (7.0, 0.70), (10.0, 0.60)]
# Intensity up to each time in years; the last one continues.
HAZARD_KNOTS = [(1.0, 0.010), (3.0, 0.014), (5.0, 0.020), (7.0, 0.027), (10.0, 0.032)]

NODES, WEIGHTS = np.polynomial.legendre.leggauss(400)
FACTOR = 10.0 * NODES
MASS = 10.0 * WEIGHTS * np.exp(-0.5 * FACTOR**2) / math.sqrt(2 * math.pi)
LOG_CHOOSE = np.array([
    math.lgamma(NAMES + 1) - math.lgamma(k + 1) - math.lgamma(NAMES - k + 1) for k in range(NAMES + 1)
])
LOSS = np.arange(NAMES + 1) * (1 - RECOVERY) / NAMES


def years(day: date) -> float:
    """ACT/365F time from the valuation date."""
    return (day - AS_OF).days / 365


def discount(day: date) -> float:
    """Discount factor, log-linear between the knots."""
    times, factors = zip(*DISCOUNT_KNOTS, strict=True)
    return math.exp(np.interp(years(day), times, np.log(factors)))


def cumulative_hazard(t: float) -> float:
    """Integral of the stepped default intensity."""
    total = start = 0.0
    for stop, level in [*HAZARD_KNOTS[:-1], (math.inf, HAZARD_KNOTS[-1][1])]:
        total += level * (min(t, stop) - start)
        if t <= stop:
            break
        start = stop
    return total


def survival(day: date) -> float:
    """Probability that a name survives to a date."""
    return math.exp(-cumulative_hazard(years(day)))


def mean_default_fraction(start: date, end: date) -> float:
    """Mean default time within a period, as a share of it, given default in the period.

    This follows the tranche pricer's stated convention: the period's average
    intensity applies throughout it. Integrating over an intensity step inside a
    period instead moves this trade by USD 152 on USD 10m.
    """
    hazard = cumulative_hazard(years(end)) - cumulative_hazard(years(start))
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


def periods() -> list[tuple[date, date, date]]:
    """Quarterly accruals between the twentieths, paid on the next weekday."""
    dates = [date(2024, 12, 20)]
    dates += [date(year, month, 20) for year in range(2025, 2030) for month in (3, 6, 9, 12)]
    rows = []
    for start, end in itertools.pairwise(dates):
        payment = end
        while payment.weekday() >= 5:
            payment += timedelta(days=1)
        rows.append((start, end, payment))
    return rows


def protection_seller_pv(correlation: float) -> float:
    """Running coupon less losses, for the seller of protection."""
    flows = []
    eroded = 0.0
    for start, end, payment in periods():
        probability = 1 - survival(end)
        loss = (equity_loss(DETACH, probability, correlation) - equity_loss(ATTACH, probability, correlation)) / (
            DETACH - ATTACH
        )
        begin = max(start, AS_OF)
        fraction = mean_default_fraction(begin, end)
        accrual = (end - start).days / 360 * (1 - eroded)
        unpaid = (1 - fraction) * (end - begin).days / 360 * (loss - eroded)
        paid_on = begin + timedelta(days=round(fraction * (end - begin).days))
        flows.append(COUPON * (accrual - unpaid) * discount(payment))
        flows.append(-(loss - eroded) * discount(paid_on))
        eroded = loss
    return NOTIONAL * math.fsum(flows)


def main() -> None:
    """Write the fixture."""
    up = protection_seller_pv(CORRELATION + CORRELATION_MOVE)
    down = protection_seller_pv(CORRELATION - CORRELATION_MOVE)
    case: dict[str, Any] = {
        "id": "cdx_ig_3_7",
        "as_of": AS_OF.isoformat(),
        "maturity": periods()[-1][1].isoformat(),
        "names": NAMES,
        "recovery": RECOVERY,
        "attach_pct": round(100 * ATTACH, 9),
        "detach_pct": round(100 * DETACH, 9),
        "coupon_bp": round(1e4 * COUPON, 9),
        "notional": NOTIONAL,
        "correlation": CORRELATION,
        "discount_knots": DISCOUNT_KNOTS,
        "hazard_knots": HAZARD_KNOTS,
        "pv": protection_seller_pv(CORRELATION),
        # Half the move between the two shocks, so per correlation point.
        "correlation_delta": (up - down) / 2,
    }
    suite = {
        "meta": {
            "suite_id": "tranche_risk",
            "description": "Value and correlation delta of a mezzanine index tranche",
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
            "extra": {"tolerance": {"pv": 0.01, "correlation_delta": 0.01}},
        },
        "cases": [case],
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
