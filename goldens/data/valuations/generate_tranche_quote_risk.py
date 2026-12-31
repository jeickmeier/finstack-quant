"""Regenerate ``tranche_quote_risk.json``: tranche risk on a hazard curve fitted to CDS quotes.

Run from the repository root::

    uv run --no-sync python -m goldens.data.valuations.generate_tranche_quote_risk

``tranche_quote_risk.md`` beside this script gives the equations and an earlier,
separate calculation of the same results. QuantLib supplies the Federal Reserve
calendar. The script imports nothing from the engine.
"""

from __future__ import annotations

from dataclasses import replace
from datetime import date, timedelta
import json
from pathlib import Path
from typing import Any

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

from goldens.data.valuations.generate_tranche_risk import (
    AS_OF,
    CDX_KNOTS,
    CORRELATION_MOVE,
    COUPON,
    NAMES,
    NOTIONAL,
    RECOVERY,
    Tranche,
    cashflows,
    discount,
    legs,
    value,
)

OUT = Path(__file__).resolve().parent / "tranche_quote_risk.json"
# Calendar days to maturity and par spread in basis points.
QUOTES = [(365, 60.0), (1095, 75.0), (1825, 90.0), (2555, 110.0), (3650, 130.0)]
FEDERAL_RESERVE = ql.UnitedStates(ql.UnitedStates.FederalReserve)
# Accrued days that the protection buyer gets back on the cash settlement date.
REBATE_DAYS, CASH_SETTLEMENT = 13, date(2025, 1, 6)

NODES, WEIGHTS = np.polynomial.legendre.leggauss(12)
# Time within one day and its weights.
U, DU = (NODES + 1) / 2, WEIGHTS / 2

TRANCHE = Tranche(
    id="cdx_ig_3_7_from_quotes",
    maturity=AS_OF + timedelta(days=1825),
    attach=0.03,
    detach=0.07,
    seller=True,
    correlation=0.25,
    log_linear=True,
    discount_knots=CDX_KNOTS,
    hazard_knots=[],
)


def business_day(day: date) -> date:
    """The day itself, or the next Federal Reserve business day."""
    adjusted = FEDERAL_RESERVE.adjust(ql.Date(day.day, day.month, day.year), ql.Following)
    return date(adjusted.year(), adjusted.month(), adjusted.dayOfMonth())


def discount_at(day: date) -> float:
    """Discount factor; the last log slope continues after the last knot."""
    (t0, d0), (t1, d1) = CDX_KNOTS[-2:]
    t = (day - AS_OF).days / 365
    return d1 * (d1 / d0) ** ((t - t1) / (t1 - t0)) if t > t1 else discount(TRANCHE, day)


DAILY_DISCOUNT = np.array([discount_at(AS_OF + timedelta(days=d)) for d in range(QUOTES[-1][0] + 1)])


def par_error(daily: np.ndarray, maturity: date, spread: float) -> float:
    """Protection less premium of a CDS, for the default intensity of each day."""
    rolls = [date(year, month, 20) for year in range(2024, maturity.year + 1) for month in (3, 6, 9, 12)]
    starts = [business_day(day) for day in rolls if date(2024, 12, 20) <= day < maturity]
    survival = np.exp(-np.concatenate([[0.0], np.cumsum(daily)]))
    discounts = DAILY_DISCOUNT[: len(daily) + 1]
    slope = np.log(discounts[1:] / discounts[:-1]) - daily
    # Discounted default density at each time within each day.
    density = (discounts[:-1] * survival[:-1] * daily)[:, None] * np.exp(np.outer(slope, U))
    premium = 0.0
    day_starts = np.empty(len(daily))
    ends = [*starts[1:], maturity + timedelta(days=1)]
    for start, end in zip(starts, ends, strict=True):
        payment = business_day(maturity) if end > maturity else end
        last = (end - AS_OF).days - 1
        premium += discount_at(payment) * survival[last] * (end - start).days / 360
        first = max((start - AS_OF).days, 1)
        day_starts[first - 1 : last] = [d - (start - AS_OF).days for d in range(first, last + 1)]
    accrued = float(np.sum(density * (day_starts[:, None] + 0.5 + U) / 360 @ DU))
    rebate = discount_at(CASH_SETTLEMENT) * REBATE_DAYS / 360
    return (1 - RECOVERY) * float(np.sum(density @ DU)) - spread * (premium + accrued - rebate)


def next_intensity(known: np.ndarray, maturity: date, spread: float) -> float:
    """Annual ACT/360 intensity after the known days that reprices one quote."""
    length = (maturity - AS_OF).days - len(known)
    solver = ql.Brent()
    solver.setMaxEvaluations(200)

    def error(level: float) -> float:
        return par_error(np.concatenate([known, np.full(length, level / 360)]), maturity, spread)

    return float(solver.solve(error, 1e-15, 0.02, 0.0, 0.70))


def intensities(move_bp: float) -> list[float]:
    """Annual ACT/360 intensity up to each maturity, fitted in maturity order."""
    levels: list[float] = []
    daily = np.empty(0)
    for days, spread_bp in QUOTES:
        level = next_intensity(daily, AS_OF + timedelta(days=days), (spread_bp + move_bp) / 1e4)
        daily = np.append(daily, np.full(days - len(daily), level / 360))
        levels.append(level)
    return levels


def fitted(move_bp: float = 0.0) -> Tranche:
    """The tranche on the intensities fitted to the moved quotes."""
    # The shared model measures time in ACT/365F years.
    knots = [(days / 365, level * 365 / 360) for (days, _), level in zip(QUOTES, intensities(move_bp), strict=True)]
    return replace(TRANCHE, hazard_knots=knots)


def expected() -> dict[str, float]:
    """Value and risk of the protection seller."""
    base = fitted()

    def pv(tranche: Tranche, correlation: float = TRANCHE.correlation, names: int = NAMES) -> float:
        return value(tranche, cashflows(tranche, correlation, names))

    up, down = pv(fitted(1.0)), pv(fitted(-1.0))
    steeper, flatter = (pv(base, TRANCHE.correlation + move) for move in (CORRELATION_MOVE, -CORRELATION_MOVE))
    protection, premium = legs(base, TRANCHE.correlation)
    return {
        "pv": pv(base),
        # Per basis point on every quote.
        "cs01": (up - down) / 2,
        # Per correlation point.
        "correlation_delta": (steeper - flatter) / 2,
        # The loss of one name stays below the attachment point, so nothing is paid out.
        "jump_to_default": pv(base, names=NAMES - 1) - pv(base),
        "par_spread": 1e4 * value(base, protection) / value(base, premium),
    }


def main() -> None:
    """Write the fixture."""
    case: dict[str, Any] = {
        "id": TRANCHE.id,
        "as_of": AS_OF.isoformat(),
        "maturity": TRANCHE.maturity.isoformat(),
        "names": NAMES,
        "recovery": RECOVERY,
        "attach_pct": round(100 * TRANCHE.attach, 9),
        "detach_pct": round(100 * TRANCHE.detach, 9),
        "coupon_bp": round(1e4 * COUPON, 9),
        "notional": NOTIONAL,
        "correlation": TRANCHE.correlation,
        "discount_knots": CDX_KNOTS,
        "quotes": [{"days": days, "spread_bp": spread} for days, spread in QUOTES],
        "expected": expected(),
    }
    suite = {
        "meta": {
            "suite_id": "tranche_quote_risk",
            "description": "Value and risk of an index tranche on a hazard curve fitted to CDS quotes",
            "reference_source": {
                "name": "Daily CDS bootstrap and conditional binomial pool",
                "version": f"NumPy {np.__version__}, QuantLib {ql.__version__}",
            },
            "generated": {
                "at": "2026-12-31",
                "by": "generate_tranche_quote_risk.py",
                "command": "uv run --no-sync python -m goldens.data.valuations.generate_tranche_quote_risk",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {
                "tolerance": {
                    "pv": 1.0,
                    "cs01": 0.25,
                    "correlation_delta": 0.25,
                    "jump_to_default": 0.25,
                    "par_spread": 0.001,
                }
            },
        },
        "cases": [case],
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
