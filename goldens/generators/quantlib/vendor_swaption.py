"""Reproduce the December 16, 2026 normal swaption controls outside test execution.

Run ``uv run --no-sync python goldens/generators/quantlib/vendor_swaption.py``.
Only the 25 published deposit and swap rates come from the ticket. QuantLib
supplies the two calendars, schedule, natural spline and normal option engine.
See docs/vendor-reconciliation/swaption.md for the calibration equations.
"""

from __future__ import annotations

from itertools import pairwise
import json
from math import exp, log1p, prod
from pathlib import Path

import numpy as np
import QuantLib  # type: ignore[import-not-found]

TICKET = (
    Path(__file__).resolve().parents[3]
    / "finstack-quant/valuations/tests/golden/data/pricing/bloomberg/swaption"
    / "usd_swaption_1y_into_5y_payer_5pct_20261216.json"
)
BASE = QuantLib.Date(16, 12, 2026)
FD = QuantLib.UnitedStates(QuantLib.UnitedStates.FederalReserve)
GT = QuantLib.UnitedStates(QuantLib.UnitedStates.SOFR)
SPOT = FD.advance(BASE, 2, QuantLib.Days)
NOTIONAL = 10_000_000


def _fixings(left, right):
    """Return (block start, block end, weight) pieces compounding over one coupon.

    The coupon dates come from FD and the fixings from GT. Whole fixing blocks
    telescope. A block that a coupon date cuts keeps its rate and counts only
    its days inside the coupon.
    """
    first = GT.adjust(left, QuantLib.Following)
    last = GT.adjust(right, QuantLib.Preceding)
    pieces = [(first - BASE, last - BASE, 1.0)]
    if left < first:
        block = GT.adjust(left, QuantLib.Preceding)
        pieces.append((block - BASE, first - BASE, (first - left) / (first - block)))
    if last < right:
        block = GT.adjust(right, QuantLib.Following)
        pieces.append((last - BASE, block - BASE, (right - last) / (block - last)))
    return pieces


def _growth(d, fixings):
    return prod(1 + weight * (exp(d(end) - d(start)) - 1) for start, end, weight in fixings)


def _coupons(start, end):
    schedule = list(
        QuantLib.Schedule(
            start,
            end,
            QuantLib.Period("1Y"),
            FD,
            QuantLib.ModifiedFollowing,
            QuantLib.ModifiedFollowing,
            QuantLib.DateGeneration.Backward,
            False,
        )
    )
    return [
        (
            _fixings(left, right),
            FD.advance(right, 2, QuantLib.Days) - BASE,
            right - left,
        )
        for left, right in pairwise(schedule)
    ]


def _instruments():
    units = {"years": QuantLib.Years, "months": QuantLib.Months, "weeks": QuantLib.Weeks}
    for quote in json.loads(TICKET.read_text())["market"]["envelope"]["market_data"]:
        tenor = quote["pillar"]["tenor"]
        end = SPOT + QuantLib.Period(tenor["count"], units[tenor["unit"]])
        if quote["type"] == "deposit":
            maturity = FD.adjust(end, QuantLib.ModifiedFollowing)
            yield maturity - BASE, log1p(quote["rate"] * (maturity - SPOT) / 360), []
        elif quote["type"] == "swap":
            coupons = _coupons(SPOT, end)
            yield coupons[-1][1], quote["rate"], coupons
        else:
            raise ValueError(quote["type"])


def _curve():
    instruments = list(_instruments())
    if len(instruments) != 25:
        raise ValueError("expected the original 25 Curve 490 rates")
    days = [day for day, _, _ in instruments]

    def spline(x):
        return QuantLib.CubicNaturalSpline([0, *days], [0.0, *x])

    def residual(x):
        d = spline(x)
        return np.array([
            sum((_growth(d, fixings) - 1 - rate * accrual / 360) * exp(-d(pay)) for fixings, pay, accrual in coupons)
            if coupons
            else d(day) - d(SPOT - BASE) - rate
            for day, rate, coupons in instruments
        ])

    x = np.array([0.04 * day / 365 for day in days])
    shifts = np.eye(len(x)) * 1e-6
    for _ in range(8):
        jacobian = np.array([(residual(x + shift) - residual(x - shift)) / 2e-6 for shift in shifts])
        x -= np.linalg.solve(jacobian.T, residual(x))
    if not np.all(np.abs(residual(x)) < 1e-13):
        raise ValueError("Curve 490 residual outside the independent solver budget")
    return spline(x)


def _reference():
    if QuantLib.__version__ != "1.44.1":
        raise ValueError("controls use QuantLib 1.44.1")
    d = _curve()
    coupons = _coupons(QuantLib.Date(20, 12, 2027), QuantLib.Date(20, 12, 2032))
    annuity = sum(exp(-d(pay)) * accrual / 360 for _, pay, accrual in coupons)
    forward = sum((_growth(d, fixings) - 1) * exp(-d(pay)) for fixings, pay, _ in coupons) / annuity

    def ticket(side, strike, sigma):
        option = QuantLib.BachelierCalculator(QuantLib.PlainVanillaPayoff(side, strike), forward, sigma)
        return {
            "npv": option.value() * annuity * NOTIONAL,
            "vega": option.vega(1.0) * annuity * (NOTIONAL / 100),
            "delta": option.deltaForward() * annuity * NOTIONAL,
            "gamma": option.gammaForward() * annuity * NOTIONAL,
        }

    return {
        "source": (
            "Independent USD-SOFR bootstrap and QuantLib 1.44.1 BachelierCalculator at the three "
            "2026-12-16 printed normal quotes. USD per 0.01 normal volatility for vega, USD per unit "
            "forward and squared unit forward for delta and gamma. See docs/vendor-reconciliation/swaption.md."
        ),
        "forward": forward,
        "annuity": annuity,
        "tolerances": {"forward": 2e-12, "annuity": 2e-10, "npv": 0.0001, "vega": 0.0001, "delta": 0.01, "gamma": 1.0},
        "payer": ticket(QuantLib.Option.Call, 0.05, 0.010397),
        "atm_payer": ticket(QuantLib.Option.Call, 0.04410123, 0.010273),
        "atm_receiver": ticket(QuantLib.Option.Put, 0.04410123, 0.010273),
        "scenarios": [
            {"shift": shift, "npv": ticket(QuantLib.Option.Call, 0.05, 0.010397 + shift)["npv"]}
            for shift in (0.000010397, -0.000010397, 0.0001, -0.0001)
        ],
    }


if __name__ == "__main__":
    print(json.dumps(_reference(), indent=2, allow_nan=False))
