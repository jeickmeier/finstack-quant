"""Two-period Gordon-growth DCF worksheet for the scenario plot tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.dcfplots``.
The script reads no file, imports nothing from the engine and writes nothing. It
imports ``levels`` from ``scripts.golden.reference.stmt_independent``.

What this script mirrors rather than checks. The cash flows come from
``stmt_independent.levels``, which re-implements the documented forecast-stream seed
protocol (SHA-256 of the ``finstack-canon/c1`` key, PCG-XSL-RR 128/64, Box-Muller).
A match shows the engine follows that protocol; it cannot catch an error in the
protocol itself.

Reproduces (all in finstack-quant-py/tests/test_plots_scenarios.py):

- :62   ``enterprise_value``, ``illiquidity_discount`` and ``equity_value`` (the 25 and
  -25 bridge steps of that pin are not computed here)
- :65   ``cash_flows`` for 2025 and 2026
- :67   ``discounted_cash_flows`` for 2025 and 2026
- :86   ``enterprise_value`` again (the grid's 10% and 2% cell)
- :87 and :88  ``sensitivity value`` at (rate 10%, growth 9.5%) and at (9%, 2%)
- :109  ``sensitivity change`` for growth 1.5%, growth 2.5% and WACC 11%
- :129  the 50% row of ``cash_flow_quantiles``
- :132  the 10% and 90% rows of ``cash_flow_quantiles``
- :136  ``equity_histogram_counts``
- :138  ``equity_quantiles``

No pin was found in that file for the other printed values: the sensitivity changes
at (10%, 9.5%) and (9%, 2%), and the sensitivity values at (11%, 2%), (10%, 1.5%) and
(10%, 2.5%).

Conventions, all written into this file:

- Cash flows are the first two levels of the ``ufcf`` stream: base 100, drift 4,
  volatility 8, seed 42. The Monte Carlo block uses run seed 7 and paths 0 to 59.
- Discounting is annual compounding at 10% with exponents ``365 / 365.25`` and
  ``730 / 365.25`` (year-end flows on ACT/365.25). The terminal value grows the second
  flow at 2% and capitalizes it at ``0.08``, the 10% less 2% spread written out by
  hand. Equity is 90% of enterprise value (a 10% illiquidity discount); the debt, cash
  and minority items of the test's bridge net to zero and are not modelled.
- The sensitivity rows use the same formula with the rate and growth as arguments.
- Quantiles are NumPy's default linear interpolation at 10%, 50% and 90%; the
  histogram has ten equal-width NumPy bins.

Produced with Python 3.14.8 and NumPy 2.5.1.
"""

import numpy as np

from scripts.golden.reference.stmt_independent import levels

PATHS = 60
QUANTILES = [0.1, 0.5, 0.9]
SENSITIVITY_CASES = [(0.1, 0.095), (0.09, 0.02), (0.11, 0.02), (0.1, 0.015), (0.1, 0.025)]


def enterprise_value(first: float | np.ndarray, second: float | np.ndarray) -> float | np.ndarray:
    """Enterprise value at 10% with 2% terminal growth from the two year-end cash flows."""
    return first / 1.1 ** (365 / 365.25) + (second + second * 1.02 / 0.08) / 1.1 ** (730 / 365.25)


def sensitivity_value(first: float, second: float, rate: float, growth: float) -> float:
    """Enterprise value at discount ``rate`` and terminal ``growth`` (both decimal)."""
    return first / (1 + rate) ** (365 / 365.25) + second * (1 + (1 + growth) / (rate - growth)) / (1 + rate) ** (
        730 / 365.25
    )


def main() -> None:
    """Print the single-run DCF, the Monte Carlo quantiles and the sensitivity rows."""
    flows = np.array([levels(100, 4, 8, "ufcf", 42, 7, path)[:2] for path in range(PATHS)])
    first, second = levels(100, 4, 8, "ufcf", 42)[:2]
    print(f"cash_flows (USD; 2025, 2026) = {[first, second]!r}")
    discounted = [first / 1.1 ** (365 / 365.25), second / 1.1 ** (730 / 365.25)]
    print(f"discounted_cash_flows (USD; 2025, 2026) = {discounted!r}")
    print(f"enterprise_value (USD) = {enterprise_value(first, second)!r}")
    print(f"illiquidity_discount (USD) = {-enterprise_value(first, second) * 0.1!r}")
    print(f"equity_value (USD) = {enterprise_value(first, second) * 0.9!r}")
    equity = 0.9 * enterprise_value(*flows.T)
    cash_flow_quantiles = np.quantile(flows, QUANTILES, axis=0).tolist()
    print(f"cash_flow_quantiles (USD; rows 10%, 50%, 90%; columns 2025, 2026) = {cash_flow_quantiles!r}")
    print(f"equity_quantiles (USD; 10%, 50%, 90% of 60 paths) = {np.quantile(equity, QUANTILES).tolist()!r}")
    print(f"equity_histogram_counts (ten equal-width bins) = {np.histogram(equity, 10)[0].tolist()!r}")
    base = sensitivity_value(first, second, 0.1, 0.02)
    for rate, growth in SENSITIVITY_CASES:
        value = sensitivity_value(first, second, rate, growth)
        print(f"sensitivity value rate={rate} growth={growth} (USD) = {value!r}")
        print(f"sensitivity change rate={rate} growth={growth} (USD against 10% and 2%) = {value - base!r}")


if __name__ == "__main__":
    main()
