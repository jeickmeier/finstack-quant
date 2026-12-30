"""Regenerate ``risk_budget.json`` from the normal distribution.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/risk_budget_reference.py

The normal quantile comes from bisection on the integrated Gaussian series, in 60
digits. Value at risk and expected shortfall are the signed lower-tail quantile and
mean of a zero-mean portfolio. Euler shares are each position's part of the variance.

Reference: Litterman, R. (1996), "Hot Spots and Hedges", *Journal of Portfolio Management*,
for the split of portfolio risk into position contributions.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
import json
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "data/models/risk_budget.json"

getcontext().prec = 60
D = Decimal
TAIL = D("0.05")
WEIGHTS = {"A": D("0.6"), "B": D("0.4")}
VARIANCES = {"A": D("0.04"), "B": D("0.01")}
SHARE_OF_VAR = D("0.5")
THRESHOLD = D("1.1")
PI = D("3.14159265358979323846264338327950288419716939937510582097494459")


def upper_mass(x: Decimal) -> Decimal:
    """Normal probability between 0 and ``x``."""
    term, total, n = x, x, 0
    while abs(term) > D(10) ** -58:
        n += 1
        term *= -x * x / (2 * n)
        total += term / (2 * n + 1)
    return total / (2 * PI).sqrt()


def main() -> None:
    """Write the fixture."""
    low, high = D(1), D(2)
    for _ in range(190):
        middle = (low + high) / 2
        if upper_mass(middle) < D("0.5") - TAIL:
            low = middle
        else:
            high = middle
    quantile = (low + high) / 2
    contributions = {name: WEIGHTS[name] ** 2 * VARIANCES[name] for name in WEIGHTS}
    variance = sum(contributions.values())
    deviation = variance.sqrt()
    var = -deviation * quantile
    shortfall = -deviation * (-quantile * quantile / 2).exp() / (2 * PI).sqrt() / TAIL
    positions, over = [], D(0)
    for name, part in contributions.items():
        actual, target = var * part / variance, SHARE_OF_VAR * abs(var)
        excess = abs(actual) - target
        over += max(excess, D(0))
        positions.append({
            "position_id": name,
            "actual_component_var": float(actual),
            "target_component_var": float(target),
            "utilization": float(abs(actual) / target),
            "excess": float(excess),
            "breach": abs(actual) / target > THRESHOLD,
        })
    fixture = {
        "source": "Normal lower-tail calculation using 60-digit decimal arithmetic and bisection of the integrated Gaussian series, from goldens/generators/academic/risk_budget_reference.py.",
        "assumptions": "Zero mean, diagonal covariance (0.04, 0.01), weights (0.6, 0.4), variance 0.016, signed 5% tail. VaR is -sqrt(0.016) times 1.644853626951472715. ES uses the negative Gaussian density at that quantile times sqrt(0.016) divided by 0.05. Euler variance shares are 90% and 10%. Each target is 50% of absolute VaR. Only A exceeds either 1.1 or 1.2 times its target.",
        "units": "Returns in decimal units. Utilization is a ratio. The absolute comparison allowance covers binary64 quantile, density and allocation rounding at unit scale.",
        "absolute_tolerance": 2e-15,
        "portfolio_var": float(var),
        "portfolio_es": float(shortfall),
        "positions": positions,
        "total_overbudget": float(over),
        "has_breach": any(row["breach"] for row in positions),
    }
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
