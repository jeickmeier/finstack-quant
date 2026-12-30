"""Recompute the expected values of ``quote_replay.json`` from its inputs.

Run from the repository root::

    uv run --no-sync python goldens/data/calibration/generate_quote_replay.py

``discount_quote_replay.dv01`` solves the discount curve from its two quotes with
QuantLib dates and bisection, shifts both quotes by one basis point each way, and
prices the CDS on each curve. ``student_t.running_pv_usd`` discounts the quoted
cash upfront from its settlement date. The script imports nothing from the engine.
"""

from __future__ import annotations

from collections.abc import Callable
from itertools import pairwise
import json
import math
from pathlib import Path
from typing import Any

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

OUT = Path(__file__).resolve().parent / "quote_replay.json"
BP = 1e-4
MESH_PER_YEAR = 25
POINTS, WEIGHTS = np.polynomial.legendre.leggauss(4)


def iso(text: str) -> ql.Date:
    """Parse an ISO date."""
    return ql.DateParser.parseISO(text)


def bisect(function: Callable[[float], float], low: float, high: float) -> float:
    """Root of ``function`` between two points of opposite sign."""
    positive = function(low) > 0
    for _ in range(200):
        middle = (low + high) / 2
        if (function(middle) > 0) == positive:
            low = middle
        else:
            high = middle
    return (low + high) / 2


class QuotedCurve:
    """Log-linear factors solved from a three-month deposit and a two-year SOFR swap.

    Both start two business days after the base date. The swap pays annually, two
    business days after each period ends, on both legs. The nodes are the deposit
    end and the last swap payment.
    """

    def __init__(self, base: ql.Date, deposit: float, swap: float) -> None:
        """Solve both nodes for the quoted rates."""
        calendar = ql.UnitedStates(ql.UnitedStates.SOFR)
        self.base = base
        start = calendar.advance(base, 2, ql.Days)
        repaid = calendar.advance(start, 3, ql.Months, ql.ModifiedFollowing)
        ends = [calendar.adjust(start + ql.Period(n, ql.Years), ql.ModifiedFollowing) for n in (1, 2)]
        payments = [calendar.advance(end, 2, ql.Days) for end in ends]
        self.nodes = [(repaid - base) / 365, (payments[-1] - base) / 365]

        def deposit_gap(level: float) -> float:
            self.logs = [level, level]
            return self.factor(start) - self.factor(repaid) * (1 + deposit * (repaid - start) / 360)

        def swap_gap(level: float) -> float:
            self.logs = [first, level]
            gap = 0.0
            for (begin, end), paid in zip(pairwise([start, *ends]), payments, strict=True):
                floating = self.factor(begin) / self.factor(end) - 1
                gap += (floating - swap * (end - begin) / 360) * self.factor(paid)
            return gap

        first = bisect(deposit_gap, -1.0, 0.5)
        self.logs = [first, bisect(swap_gap, -1.0, 0.5)]

    def factor(self, date: ql.Date) -> float:
        """Discount factor from the base date, with a flat forward past the last node."""
        time = (date - self.base) / 365
        if time <= self.nodes[0]:
            return math.exp(self.logs[0] * time / self.nodes[0])
        slope = (self.logs[1] - self.logs[0]) / (self.nodes[1] - self.nodes[0])
        return math.exp(self.logs[0] + slope * (time - self.nodes[0]))


def cds_value(curve: QuotedCurve, inputs: dict[str, Any]) -> float:
    """Dirty buyer value under QuantLib's ISDA accrual rules.

    Every ACT/360 period includes its last day, and premium accrued at default
    carries the inclusive day and the half-day bias. Defaults are integrated on a
    mesh of 25 steps a year; each mesh point is discounted from its nearest date.
    """
    spec = inputs["instrument"]["instrument"]["spec"]
    premium, protection = spec["premium_leg"], spec["protection_leg"]
    [[_, hazard]] = inputs["hazard_curve"]["knot_points"]
    base = curve.base
    schedule = ql.Schedule(
        iso(premium["start"]),
        iso(premium["end"]),
        ql.Period(3, ql.Months),
        ql.WeekendsOnly(),
        ql.Following,
        ql.Unadjusted,
        ql.DateGeneration.CDS,
        False,
    )

    def integral(begin: float, end: float, amount: Callable[[float], float]) -> float:
        steps = [begin + step / MESH_PER_YEAR for step in range(1, math.ceil((end - begin) * MESH_PER_YEAR))]
        mesh = sorted({begin, end, *steps, *(node for node in curve.nodes if begin < node < end)})
        logs = [math.log(curve.factor(base + math.floor(time * 365 + 0.5))) for time in mesh]
        total = 0.0
        for (low, high), (log_low, log_high) in zip(pairwise(mesh), pairwise(logs), strict=True):
            half = (high - low) / 2
            for point, weight in zip(POINTS, WEIGHTS, strict=True):
                time = low + half * (1 + point)
                discount = log_low + (log_high - log_low) * (time - low) / (high - low)
                total += weight * half * hazard * math.exp(discount - hazard * time) * amount(time)
        return total

    dates = list(schedule)
    maturity = (dates[-1] - base) / 365
    value = (1 - protection["recovery_rate"]) * integral(0.0, maturity, lambda _: 1.0)
    coupon = float(premium["coupon_bp"]) * BP
    for begin, end in pairwise(dates):
        paid = ql.WeekendsOnly().adjust(end)
        if paid <= base:
            continue
        accrual = (end - begin + 1) / 360
        opened, closed = (begin - base) / 365, (end - base) / 365

        def accrued(time: float, accrual: float = accrual, opened: float = opened, closed: float = closed) -> float:
            return accrual * (time - opened) / (closed - opened) + 1 / 360

        value -= coupon * accrual * curve.factor(paid) * math.exp(-hazard * closed)
        value -= coupon * integral(max(opened, 0.0), closed, accrued)
    return float(spec["notional"]["amount"]) * value


def quote_dv01(inputs: dict[str, Any]) -> float:
    """Half the change in value between both quotes one basis point up and down."""
    rates = {quote["type"]: quote["rate"] for quote in inputs["envelope"]["market_data"]}
    base = iso(inputs["as_of"])
    up, down = (
        cds_value(QuotedCurve(base, rates["deposit"] + shift, rates["swap"] + shift), inputs) for shift in (BP, -BP)
    )
    return (up - down) / 2


def running_value(inputs: dict[str, Any]) -> float:
    """Present value of the quoted cash upfront, which offsets the running-only mark."""
    settled, cash = inputs["instrument"]["instrument"]["spec"]["upfront"]
    [curve] = [row for row in inputs["envelope"]["prior_market"] if row["kind"] == "discount_curve"]
    _, (time, factor) = curve["knot_points"]
    flat = ql.FlatForward(iso(curve["base"]), -math.log(factor) / time, ql.Actual365Fixed(), ql.Continuous)
    return float(cash["amount"]) * flat.discount(iso(settled))


def main() -> None:
    """Recompute the expected values and keep the inputs."""
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    inputs = fixture["inputs"]
    fixture["expected"] = {
        "discount_quote_replay": {"dv01": quote_dv01(inputs["discount_quote_replay"])},
        "student_t": {"running_pv_usd": running_value(inputs["student_t"])},
    }
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
