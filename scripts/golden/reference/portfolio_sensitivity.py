"""Offline reference values for the portfolio benchmark preflight checks.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.portfolio_sensitivity``.
The script reads no file, writes no file and does not import the engine,
NumPy or QuantLib; every input is a constant below. Arithmetic is IEEE double
and each value is printed with ``repr`` on its own labelled line.

Reproduces, under ``finstack-quant/portfolio/benches/``:

- ``support/trace.rs:114`` variance swap PV 312.323778081422 (tolerance 1e-6;
  the script prints 312.32377808142206).
- ``parallel_thresholds.rs:56-61`` historical VaR, expected shortfall and the
  first position's tail share for 400, 500 and 600 positions.
- ``sensitivity_simulation.rs:497-499`` parametric risk totals and first
  factor terms. The script prints 9950951737.655294 for the 1,024 position,
  24 factor total where the bench literal is 9950951737.655296 (one unit in
  the last place apart).
- ``sensitivity_simulation.rs:161,163,208,210`` P&L of USD 9,700 at one year
  for continuous rate moves of -2 bp and +2 bp (tolerance 1e-8).
- ``sensitivity_simulation.rs:259,303`` central 1 bp rate delta of USD 9,700
  at one year (tolerance 1e-8).
- ``sensitivity_simulation.rs:393,406,433`` +10 bp stress P&L: first position
  and the 256 and 1,024 position totals (tolerance 1e-7 on the totals).
- ``sensitivity_simulation.rs:452`` factor-model variance for 256 and 1,024
  positions.

Does not reproduce: the fixed values in
``finstack-quant/portfolio/tests/portfolio/repricing_engine.rs`` (lines 214,
294, 443, 447, 563, 583, 587) and ``delta_engine.rs`` (lines 42, 211). Those
tests hold USD 97,000 where this script uses USD 9,700, so each of them is
exactly ten times the corresponding number printed here (for example
9.700000016166667 against 0.9700000016166667). The script is not rescaled to
fit them.

Tool versions the numbers were produced with: Python 3.14.8 standard library
only (``math``, ``statistics.NormalDist``), macOS arm64.

Conventions and hard-coded choices, none read from an instrument:

- Variance swap: 733 days on ACT/365F, discount factor
  ``0.96 - 0.045 * (T - 1)``, spot 150, dividend yield 2% continuous, flat 25%
  Black-76 volatility, variance strike 0.0625, variance notional 100,000. The
  replication integrand is the out-of-the-money option price over strike
  squared on the 11 quoted strikes with the trapezoid rule, plus 64 trapezoids
  in each wing (one third of the lowest strike up to it, the highest strike up
  to three times it), less the usual forward correction at the highest quoted
  strike at or below the forward. The wing ranges, the 64 trapezoids and the
  half-put, half-call blend at the split strike mirror the benchmark's
  pricer; none of them is shown to be converged.
- Historical risk: 4,000 scenarios; the portfolio P&L of ``n`` positions is
  the closed-form sum of ``1000 * sin(0.013 * s - 0.007 * i)`` over positions
  ``i``. VaR is the 200th worst scenario (index 199 after an ascending sort)
  and expected shortfall the mean of the 200 worst. The 5% tail count of 200
  is a constant here.
- Parametric risk: factor variance 0.04, exposure of factor ``f`` equal to
  ``n * (100 + (n - 1) * 0.005 - 0.5 * f)``.
- Rate moves: continuous compounding, one-year cash of USD 9,700; the stress
  portfolio repeats (discount factor, years) pairs (0.97, 1), (0.8, 5),
  (0.6, 10) on USD 10,000 each.

One quantity of the worksheet is not carried over: it printed
``222610776.7484875 + 2 * PV`` beside the variance swap values, and the
literal in that expression has no stated source.
"""

from collections.abc import Callable
from itertools import pairwise
from math import exp, expm1, fsum, log, sin, sinh, sqrt
from statistics import NormalDist

YEARS = 733 / 365
DISCOUNT_FACTOR = 0.96 - 0.045 * (YEARS - 1)
FORWARD = 150 * exp(-0.02 * YEARS) / DISCOUNT_FACTOR
QUOTED_STRIKES = [50, 75, 100, 120, 140, 160, 180, 200, 240, 300, 400]
TOTAL_DEVIATION = 0.25 * sqrt(YEARS)
WING_TRAPEZOIDS = 64
VARIANCE_STRIKE = 0.0625
VARIANCE_NOTIONAL = 1e5
SCENARIOS = 4000
TAIL_SCENARIOS = 200
SPLIT_STRIKE = max(strike for strike in QUOTED_STRIKES if strike <= FORWARD)


def strip_value(strike: float, put_weight: float) -> float:
    """Undiscounted option value over strike squared; ``put_weight`` 1 is a put, 0 a call."""
    moneyness = log(FORWARD / strike) / TOTAL_DEVIATION + TOTAL_DEVIATION / 2
    cdf = NormalDist().cdf
    call = FORWARD * cdf(moneyness) - strike * cdf(moneyness - TOTAL_DEVIATION)
    return (call + put_weight * (strike - FORWARD)) / strike**2


def put_wing_weight(_strike: float) -> float:
    """Put weight for the low-strike wing: all put."""
    return 1


def call_wing_weight(_strike: float) -> float:
    """Put weight for the high-strike wing: all call."""
    return 0


def quoted_weight(strike: float) -> float:
    """Put weight on the quoted strikes: put below the split strike, half at it, call above."""
    if strike < SPLIT_STRIKE:
        return 1
    if strike == SPLIT_STRIKE:
        return 0.5
    return 0


def wing_grid(low: float, high: float) -> list[float]:
    """The 65 equally spaced strikes from ``low`` to ``high``."""
    return [low + step * (high - low) / WING_TRAPEZOIDS for step in range(WING_TRAPEZOIDS + 1)]


def trapezoid(strikes: list[float], weight: Callable[[float], float]) -> float:
    """Trapezoid-rule integral of ``strip_value`` over ``strikes``."""
    return sum(
        (strip_value(low, weight(low)) + strip_value(high, weight(high))) * (high - low) / 2
        for low, high in pairwise(strikes)
    )


def print_variance_swap() -> None:
    """Print the variance swap inputs, fair variance and PV."""
    fair_variance = (
        2
        / YEARS
        * (
            trapezoid(wing_grid(QUOTED_STRIKES[0] / 3, QUOTED_STRIKES[0]), put_wing_weight)
            + trapezoid(wing_grid(QUOTED_STRIKES[-1], QUOTED_STRIKES[-1] * 3), call_wing_weight)
            + trapezoid(QUOTED_STRIKES, quoted_weight)
            - (FORWARD / SPLIT_STRIKE - 1 - log(FORWARD / SPLIT_STRIKE))
        )
    )
    present_value = (fair_variance - VARIANCE_STRIKE) * VARIANCE_NOTIONAL * DISCOUNT_FACTOR
    print(f"variance swap discount factor at 733 days: {DISCOUNT_FACTOR!r}")
    print(f"variance swap forward price: {FORWARD!r}")
    print(f"variance swap split strike: {SPLIT_STRIKE!r}")
    print(f"variance swap fair variance (annualised, decimal): {fair_variance!r}")
    print(f"variance swap PV (USD): {present_value!r}")


def print_historical_risk() -> None:
    """Print historical VaR, expected shortfall and the first position's tail share."""
    for positions in [400, 500, 600]:
        ranked = sorted(
            (1000 * sin(0.013 * scenario - 0.0035 * (positions - 1)) * sin(positions * 0.0035) / sin(0.0035), scenario)
            for scenario in range(SCENARIOS)
        )
        tail = ranked[:TAIL_SCENARIOS]
        print(f"historical risk, {positions} positions, 200th worst P&L (VaR, USD): {ranked[199][0]!r}")
        print(f"historical risk, {positions} positions, 200th worst scenario index: {ranked[199][1]!r}")
        print(f"historical risk, {positions} positions, 201st worst P&L (USD): {ranked[200][0]!r}")
        print(f"historical risk, {positions} positions, 201st worst scenario index: {ranked[200][1]!r}")
        shortfall = fsum(pnl for pnl, _ in tail) / 200
        first_position = fsum(1000 * sin(0.013 * scenario) for _, scenario in tail) / 200
        print(f"historical risk, {positions} positions, expected shortfall (USD): {shortfall!r}")
        print(f"historical risk, {positions} positions, first position tail mean (USD): {first_position!r}")


def print_parametric_risk() -> None:
    """Print the parametric factor risk totals and first factor terms."""
    for positions, factors in [(256, 24), (1024, 24), (1024, 64)]:
        risks = [0.04 * (positions * (100 + (positions - 1) * 0.005 - factor * 0.5)) ** 2 for factor in range(factors)]
        print(f"parametric risk, {positions} positions, {factors} factors, total (USD squared): {fsum(risks)!r}")
        print(f"parametric risk, {positions} positions, {factors} factors, first factor (USD squared): {risks[0]!r}")


def print_rate_moves() -> None:
    """Print the USD 9,700 one-year rate controls and the stress portfolio totals."""
    print(f"USD 9,700 one-year central delta per 1 bp (USD): {-9700 * sinh(0.0001)!r}")
    for basis_points in [-2, 2, 10]:
        print(f"USD 9,700 one-year P&L for {basis_points:+d} bp (USD): {9700 * expm1(-basis_points * 0.0001)!r}")
    for positions in [256, 1024]:
        cash = [(0.97, 1), (0.8, 5), (0.6, 10)] * (positions // 3 + 1)
        stress = fsum(10000 * discount * expm1(-0.001 * years) for discount, years in cash[:positions])
        variance = 0.04 * fsum(-10000 * discount * sinh(years * 0.0001) for discount, years in cash[:positions]) ** 2
        print(f"stress portfolio, {positions} positions, +10 bp P&L (USD): {stress!r}")
        print(f"stress portfolio, {positions} positions, factor variance (USD squared): {variance!r}")


def main() -> None:
    """Print every reference value, one labelled line each."""
    print_variance_swap()
    print_historical_risk()
    print_parametric_risk()
    print_rate_moves()


if __name__ == "__main__":
    main()
