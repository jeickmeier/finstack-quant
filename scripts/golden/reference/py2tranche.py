"""Equity-tranche worksheet for the portfolio correlation test and the benchmark trace.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.py2tranche``.
The script reads no file, imports nothing from the engine and writes nothing. Every
block is printed for 192, 256 and 384 quadrature nodes.

Reproduces, at the stated node count:

- finstack-quant/portfolio/src/factor_model/model/tests.rs:1669  ``R494 correlation_delta``
  with 256 nodes. The test adds 831.639827428386 to the delta and expects zero; the
  script prints -831.6398274283856. The 192- and 384-node values differ from it by
  about 4e-9 and 2e-9 against a 1e-4 tolerance.
- finstack-quant/portfolio/src/factor_model/model/tests.rs:1680 and :1684
  ``R494 correlation_stress`` with 256 nodes. The test adds 831.591265952215 to the
  P&L and expects zero; the script prints -831.5912659522146.
- finstack-quant/portfolio/benches/support/trace.rs:69  ``R473 correlation=0.4 pv_usd``
  with 256 nodes, to the pin's 15 significant digits and not bit-equal (pin
  4_041_230.202_321_41; the script prints 4041230.2023214092; the 192- and 384-node
  values end in ...1454 and ...1297).
- finstack-quant/portfolio/benches/support/trace.rs:173  ``R473 correlation=0.4 parallel_dv01``
  to the pin's nine decimals, at all three node counts.
- finstack-quant/portfolio/benches/support/trace.rs:176 to :183  ``R473 correlation=0.4
  bucketed_dv01`` on the 3m to 10y grid, to the pin's nine decimals, at all three node counts.
- finstack-quant/portfolio/benches/support/trace.rs:190 to :196  the same on the 3m to 30y grid.

No pin was found in the portfolio tests or benches for the ``R494`` present values or
for any ``R473 correlation=0.2`` row. ``R494`` and ``R473`` are the worksheet's own case
labels.

Conventions, all written into this file rather than read from the instruments:

- Tranche: USD 10,000,000, 125 names, loss counted for zero to six defaults with each
  default removing 16% of the tranche (``1 - 0.16 * i``). The 125 and the 0.16 are
  hard-coded and were not traced to the instruments. A 0% to 3% tranche with 40%
  recovery would give 0.16; that reading is an inference, not something checked.
- Defaults follow a one-factor Gaussian copula. The factor integral is Gauss-Legendre
  on [-10, 10] against the normal density, with ``statistics.NormalDist`` for the
  normal functions and exact binomial weights.
- Quarterly dates on the 20th of March, June, September and December 2025 to 2029,
  valuation 2025-01-01, first accrual from 2024-12-20. Premium is ACT/360 on the
  period's opening balance less the expected reduction after default, paid on the
  date rolled forward over weekends only. The loss in a period is delivered at the
  expected default time, a series in the period's hazard increment
  (``0.5 - v/12 + v**3/720 - v**5/30240``) rounded to whole days.
- ``R494``: 1% coupon, cumulative hazard linear through (0, 0), (1, 0.01), (3, 0.04),
  (5, 0.08) on ACT/365F years, discount factors 0.95, 0.80 and 0.60 at 1, 5 and 10
  years joined by a hand-coded Hagan-West monotone-convex forward (only the first
  two intervals are coded). The delta is the central difference for correlation
  0.2499 and 0.2501, halved; the stress is the 0.2501 value less the 0.25 value.
- ``R473``: 5% coupon, an extra period to 2030-01-01, cumulative hazard linear through
  (0, 0), (1, 0.01), (5, 0.09), (10, 0.215), discount factors linear through 1, 0.96,
  0.78, 0.60, 0.22 at 0, 1, 5, 10, 30 years. DV01 is ``-sum(pv * sinh(t * weight / 10000))``:
  the central difference of a 1 bp continuously compounded zero shift, with weight 1
  (parallel) or a triangular ``numpy.interp`` weight at each grid tenor.

Produced with Python 3.14.8 and NumPy 2.5.1.
"""

from datetime import date, timedelta
from math import comb, exp, fsum, log, sinh, sqrt
from statistics import NormalDist

import numpy as np

AS_OF = date(2025, 1, 1)
FIRST_ACCRUAL = date(2024, 12, 20)
QUARTER_ENDS = [date(year, month, 20) for year in range(2025, 2030) for month in (3, 6, 9, 12)]
NORMAL = NormalDist()
SHORT_GRID = [0.25, 0.5, 1, 2, 3, 4, 5, 6, 7, 8, 10]
LONG_GRID = [0.25, 0.5, 1, 2, 3, 5, 7, 10, 15, 20, 30]
NODE_COUNTS = (192, 256, 384)
Rows = list[tuple[float, float]]


def hagan_discount(years: float) -> float:
    """Discount factor through 0.95 at 1y and 0.80 at 5y on a Hagan-West monotone-convex forward."""
    forward1, forward2, forward3 = -log(0.95), -log(0.8 / 0.95) / 4, -log(0.60 / 0.80) / 5
    node1, node5 = (4 * forward1 + forward2) / 5, (5 * forward2 + 4 * forward3) / 9
    if years <= 1:
        return exp(-(forward1 * years + (node1 - forward1) * (years**3 - years) / 2))
    # Second interval: two parabolas sharing a vertex.
    left, right = node1 - forward2, node5 - forward2
    vertex = right / (left + right)
    minimum = forward2 - left * right / (left + right)
    position = (years - 1) / 4
    if position < vertex:
        area = minimum * position + (node1 - minimum) * vertex / 3 * (1 - (1 - position / vertex) ** 3)
        return 0.95 * exp(-4 * area)
    area = minimum * (1 - position) + (node5 - minimum) * (1 - vertex) / 3 * (
        1 - ((position - vertex) / (1 - vertex)) ** 3
    )
    return 0.8 * exp(4 * area)


def unimpaired(probability: float, correlation: float, nodes: np.ndarray, weights: np.ndarray) -> float:
    """Expected surviving fraction of the tranche for a default ``probability`` per name."""
    threshold = NORMAL.inv_cdf(probability)
    conditional = np.array([
        NORMAL.cdf((threshold - sqrt(correlation) * factor) / sqrt(1 - correlation)) for factor in nodes
    ])
    return sum(
        (1 - 0.16 * defaults)
        * comb(125, defaults)
        * (weights @ (conditional**defaults * (1 - conditional) ** (125 - defaults)))
        for defaults in range(7)
    )


def cashflows(bench: bool, correlation: float, nodes: np.ndarray, weights: np.ndarray) -> Rows:
    """Rows of (ACT/365F time, discounted USD amount) for every premium and loss payment."""
    coupon = 0.05 if bench else 0.01
    start = FIRST_ACCRUAL
    hazard_prior = 0
    balance_prior = 1
    rows = []
    for end in QUARTER_ENDS + ([date(2030, 1, 1)] if bench else []):
        years = (end - AS_OF).days / 365
        hazard = (
            np.interp(years, [0, 1, 5, 10], [0, 0.01, 0.09, 0.215])
            if bench
            else np.interp(years, [0, 1, 3, 5], [0, 0.01, 0.04, 0.08])
        )
        balance = unimpaired(1 - exp(-hazard), correlation, nodes, weights)
        increment = hazard - hazard_prior
        expected_default = 0.5 - increment / 12 + increment**3 / 720 - increment**5 / 30240
        period = (end - start).days
        future = (end - max(start, AS_OF)).days
        # Coupon on the expected period balance; protection on the reduction.
        premium = -(period * balance_prior - future * (balance_prior - balance) * (1 - expected_default)) / 360 * coupon
        pay = end + timedelta(days=max(0, 7 - end.weekday()) if end.weekday() > 4 else 0)
        delivery = max(start, AS_OF) + timedelta(days=round(expected_default * future))
        for day, cash in [(pay, premium), (delivery, balance_prior - balance)]:
            time = (day - AS_OF).days / 365
            discount = (
                np.interp(time, [0, 1, 5, 10, 30], [1, 0.96, 0.78, 0.60, 0.22]) if bench else hagan_discount(time)
            )
            rows.append((time, float(1e7 * discount * cash)))
        start = end
        hazard_prior = hazard
        balance_prior = balance
    return rows


def rate_dv01(rows: Rows, grid: list[float] | None = None, index: int | None = None) -> float:
    """USD central difference (up less down, halved) of a 1 bp zero shift: parallel, or at one ``grid`` tenor."""
    return -fsum(
        pv * sinh(time * (np.interp(time, grid, np.identity(len(grid))[index]) if grid else 1) / 10000)
        for time, pv in rows
    )


def print_node_count(count: int) -> None:
    """Print the correlation block and both benchmark blocks for one quadrature order."""
    nodes, weights = np.polynomial.legendre.leggauss(count)
    nodes = nodes * 10
    weights = weights * 10 * np.array([NORMAL.pdf(factor) for factor in nodes])
    down, base, up = [
        fsum(pv for _, pv in cashflows(False, correlation, nodes, weights)) for correlation in [0.2499, 0.2500, 0.2501]
    ]
    prefix = f"nodes={count} R494"
    print(f"{prefix} pv_usd (correlation 0.2499, 0.25, 0.2501) = {[down, base, up]!r}")
    print(f"{prefix} correlation_delta (USD per 0.0001 of correlation, central) = {(up - down) / 2!r}")
    print(f"{prefix} correlation_stress (USD for +0.0001 of correlation) = {up - base!r}")
    for correlation in (0.40, 0.20):
        rows = cashflows(True, correlation, nodes, weights)
        prefix = f"nodes={count} R473 correlation={correlation}"
        print(f"{prefix} pv_usd = {fsum(pv for _, pv in rows)!r}")
        print(f"{prefix} parallel_dv01 (USD per bp) = {rate_dv01(rows)!r}")
        for name, grid in [("3m to 10y", SHORT_GRID), ("3m to 30y", LONG_GRID)]:
            buckets = [rate_dv01(rows, grid, index) for index in range(len(grid))]
            print(f"{prefix} bucketed_dv01 (USD per bp; grid {name}) = {buckets!r}")


def main() -> None:
    """Print every block at 192, 256 and 384 quadrature nodes."""
    for count in NODE_COUNTS:
        print_node_count(count)


if __name__ == "__main__":
    main()
