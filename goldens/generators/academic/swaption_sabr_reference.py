"""Independent reference for the 1Y into 5Y USD normal swaption regression pin.

Run with ``uv run --no-sync python -m goldens.generators.academic.swaption_sabr_reference``.
This offline calculation reads no engine prices, market snapshots or test outputs.
It uses the pin's original instrument and rate and normal volatility quotes.
MODELS-ANALYTIC-14 sections 14 and 25 require a free fit here because the
observed strikes do not include the calibrated forward.
"""

from __future__ import annotations

from collections.abc import Callable
from itertools import pairwise
import json
from math import erfc, exp, expm1, log1p, pi, sqrt

import numpy as np
import QuantLib

from goldens.generators.academic.sabr_smile_reference import sabr_float

BASE = QuantLib.Date(8, 5, 2026)
SPOT = QuantLib.Date(12, 5, 2026)
EXERCISE = QuantLib.Date(5, 5, 2027)
QUOTE_START = QuantLib.Date(11, 5, 2027)
CALENDAR = QuantLib.UnitedStates(QuantLib.UnitedStates.Settlement)
STRIKE = 0.03766225
NOTIONAL = 10_000_000
SQRT_TIME = sqrt((EXERCISE - BASE) / 365)
Discount = Callable[[QuantLib.Date], float]


def periods(start: QuantLib.Date, years: int) -> list[tuple[QuantLib.Date, QuantLib.Date, QuantLib.Date]]:
    """Modified Following annual ACT/360 periods with payment two business days later."""
    dates = [
        CALENDAR.adjust(start + QuantLib.Period(i, QuantLib.Years), QuantLib.ModifiedFollowing)
        for i in range(years + 1)
    ]
    return [(x, y, CALENDAR.advance(y, 2, QuantLib.Days)) for x, y in pairwise(dates)]


def discount_curve(bump: float) -> Discount:
    """Bootstrap linear discount factors from two deposits and four par OIS quotes."""
    days = [0]
    discounts = [1.0]

    def discount(date: QuantLib.Date) -> float:
        return float(np.interp(date - BASE, days, discounts))

    def bootstrap(date: QuantLib.Date, residual: Callable[[], float]) -> None:
        days.append(date - BASE)
        discounts.append(1.0)

        def equation(value: float) -> float:
            discounts[-1] = value
            return residual()

        discounts[-1] = QuantLib.Brent().solve(equation, 1e-14, 0.8, 0.5, 1.01)

    for months, quote in [(1, 0.0525), (3, 0.052)]:
        end = SPOT + QuantLib.Period(months, QuantLib.Months)
        payoff = 1 + (quote + bump) * (end - SPOT) / 360
        bootstrap(end, lambda end=end, payoff=payoff: discount(SPOT) - payoff * discount(end))
    for years, quote in [(1, 0.051), (2, 0.049), (5, 0.045), (10, 0.041)]:
        coupons = periods(SPOT, years)
        rate = quote + bump
        bootstrap(
            coupons[-1][2],
            lambda coupons=coupons, rate=rate: sum(
                discount(t) * (discount(x) / discount(y) - 1 - rate * (y - x) / 360) for x, y, t in coupons
            ),
        )
    return discount


def underlying(start: QuantLib.Date, bump: float, *, cutoff: bool) -> tuple[float, float]:
    """Forward and discounted annuity for the quoted or traded swap."""
    discount = discount_curve(bump)
    # The log-linear projection curve extends its last slope. Earlier FRA
    # levels cancel from every coupon ratio because accrual starts in May 2027.
    boundary = QuantLib.Date(12, 5, 2027)
    before = log1p((0.0515 + bump) * 89 / 360) / 89
    after = log1p((0.052 + bump) * 92 / 360) / 92

    def accrual(x: QuantLib.Date, y: QuantLib.Date) -> float:
        return expm1((min(y, boundary) - min(x, boundary)) * before + (max(y, boundary) - max(x, boundary)) * after)

    def coupon(x: QuantLib.Date, y: QuantLib.Date) -> float:
        if not cutoff:
            return accrual(x, y)
        last = CALENDAR.advance(y, -1, QuantLib.Days)
        previous = CALENDAR.advance(y, -2, QuantLib.Days)
        frozen = accrual(previous, last) * (y - last) / (last - previous)
        return (1 + accrual(x, last)) * (1 + frozen) - 1

    schedule = periods(start, 5)
    annuity = sum(discount(t) * (y - x) / 360 for x, y, t in schedule)
    return sum(discount(t) * coupon(x, y) for x, y, t in schedule) / annuity, annuity


def normal_wing() -> float:
    """Fit three free parameters using the independent Decimal beta-zero expansion."""
    forward, _ = underlying(QUOTE_START, 0.0, cutoff=False)
    strikes = [0.045, 0.05, 0.055]
    market = np.array([0.0067, 0.0060, 0.0067])

    # An exact three-equation root minimizes every positive weighted norm.
    def residual(point: np.ndarray) -> np.ndarray:
        a, n, r = point
        return np.array([sabr_float((a, 0.0, n, r), forward, k, 1.0, normal=True) for k in strikes]) - market

    point = np.array([0.006, 0.7, 0.15])
    for _ in range(20):
        if max(abs(residual(point))) < 1e-16:
            break
        jacobian = np.array([(residual(point + h) - residual(point - h)) / 2e-7 for h in np.eye(3) * 1e-7]).T
        point -= np.linalg.solve(jacobian, residual(point))
    a, n, r = point
    if not (a > 0 and 0.001 < n < 2 and abs(r) < 0.99 and max(abs(residual(point))) < 1e-16):
        raise ArithmeticError("No verified interior root for the 1Y into 5Y normal smile")
    # Exercise precedes the first cube expiry by three days. The contract
    # requests flat boundary volatility and uses the actual exercise time.
    return sabr_float((a, 0.0, n, r), forward, STRIKE, 1.0, normal=True)


def receiver(vol: float, bump: float) -> tuple[float, float]:
    """Bachelier receiver value and analytic vega per 0.01 absolute normal volatility."""
    forward, annuity = underlying(EXERCISE, bump, cutoff=True)
    std_dev = vol * SQRT_TIME
    z = (STRIKE - forward) / std_dev
    density = exp(-0.5 * z * z) / sqrt(2 * pi)
    value = NOTIONAL * annuity * ((STRIKE - forward) * erfc(-z / sqrt(2)) / 2 + std_dev * density)
    check = QuantLib.bachelierBlackFormula(QuantLib.Option.Put, STRIKE, forward, std_dev, annuity * NOTIONAL)
    if abs(value - check) > 1e-8:
        raise ArithmeticError("QuantLib and erfc Bachelier prices disagree")
    return value, NOTIONAL * annuity * SQRT_TIME * density * 0.01


if __name__ == "__main__":
    sigma = normal_wing()
    npv, vega = receiver(sigma, 0.0)
    # Central parallel ±1 bp rate-quote risk per basis point with the cube held fixed.
    dv01 = (receiver(sigma, 0.0001)[0] - receiver(sigma, -0.0001)[0]) / 2
    print(json.dumps({"normal_vol": sigma, "npv": npv, "vega": vega, "dv01": dv01}, indent=2))
