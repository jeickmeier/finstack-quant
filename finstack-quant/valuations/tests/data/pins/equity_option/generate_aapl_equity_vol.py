"""Independent reference for `aapl_equity_vol_self_test.json`; imports no finstack code.

Fits the one-year SABR slice (beta 0.5) to its three quotes and prices the
at-the-money call with Black's formula. The fit minimises the vega-weighted
relative volatility errors with nu in [0.001, 2] and rho in [-0.99, 0.99]. The
quote uses the exact CEV distance and the Hagan midpoint time correction of
docs/decisions/financial/models-analytic/sabr-expansions.md.

The one-year discount factor is an input. It comes from the USD-OIS curve that
the fixture's own plan calibrates, so this checks the volatility fit and the
option formulas, not the curve.

Run from the repository root:

    uv run --no-project --with scipy --with mpmath python \
        finstack-quant/valuations/tests/data/pins/equity_option/generate_aapl_equity_vol.py
"""

import json
import sys

from mpmath import erfc, exp, log, mp, mpf, pi, sqrt
import numpy as np
from scipy.optimize import least_squares

mp.dps = 30

SPOT = mpf(175)
STRIKE = mpf(175)
DIVIDEND_YIELD = mpf("0.015")
DISCOUNT_FACTOR = mpf("0.9508100436414456")
QUANTITY = 100
BETA = mpf("0.5")
QUOTES = {155: mpf("0.26"), 175: mpf("0.23"), 195: mpf("0.2")}
STARTS = ([3, 0.4, -0.3], [3, 1, -0.7], [3, 0.1, -0.9], [3, 0.6, 0])


def pdf(x: mpf) -> mpf:
    """Return the standard normal density."""
    return exp(-x * x / 2) / sqrt(2 * pi)


def cdf(x: mpf) -> mpf:
    """Return the standard normal distribution."""
    return erfc(-x / sqrt(2)) / 2


def sabr_vol(forward: mpf, strike: mpf, alpha: mpf, nu: mpf, rho: mpf) -> mpf:
    """Return the one-year Black volatility for a strike away from the forward."""
    d = 1 - BETA
    distance = (forward**d - strike**d) / d
    z = nu * distance / alpha
    chi = log((sqrt(1 - 2 * rho * z + z * z) + z - rho) / (1 - rho))
    a = alpha / sqrt(forward * strike) ** d
    correction = (d * d * a * a + 6 * rho * BETA * a * nu + (2 - 3 * rho * rho) * nu * nu) / 24
    return alpha * log(forward / strike) / distance * z / chi * (1 + correction)


def fit(forward: mpf) -> list[mpf]:
    """Return the alpha, nu and rho with the smallest weighted squared error."""
    vegas = [pdf(log(forward / k) / v + v / 2) for k, v in QUOTES.items()]
    weights = [sqrt(vega / sum(vegas)) / v for vega, v in zip(vegas, QUOTES.values(), strict=True)]

    def residuals(point: np.ndarray) -> np.ndarray:
        parameters = [mpf(x) for x in point]
        return np.array([
            float(w * (sabr_vol(forward, mpf(k), *parameters) - v))
            for w, (k, v) in zip(weights, QUOTES.items(), strict=True)
        ])

    fits = [
        least_squares(
            residuals,
            start,
            bounds=([1e-6, 0.001, -0.99], [50, 2, 0.99]),
            x_scale=[1, 0.1, 0.1],
            xtol=1e-15,
            ftol=1e-15,
            gtol=1e-15,
        )
        for start in STARTS
    ]
    return [mpf(x) for x in min(fits, key=lambda result: result.cost).x]


def main() -> None:
    """Print the option value and Greeks for 100 shares."""
    carry = exp(-DIVIDEND_YIELD)
    forward = SPOT * carry / DISCOUNT_FACTOR
    vol = sabr_vol(forward, STRIKE, *fit(forward))
    d1 = log(forward / STRIKE) / vol + vol / 2
    d2 = d1 - vol
    rate = -log(DISCOUNT_FACTOR)
    value = DISCOUNT_FACTOR * (forward * cdf(d1) - STRIKE * cdf(d2))
    annual_theta = (
        -SPOT * carry * pdf(d1) * vol / 2
        - rate * STRIKE * DISCOUNT_FACTOR * cdf(d2)
        + DIVIDEND_YIELD * SPOT * carry * cdf(d1)
    )
    unit = {
        "npv": value,
        "delta": carry * cdf(d1),
        "gamma": carry * pdf(d1) / (SPOT * vol),
        "vega": SPOT * carry * pdf(d1) / 100,
        "theta": annual_theta / 365,
    }
    json.dump({name: float(QUANTITY * x) for name, x in unit.items()}, sys.stdout, indent=2)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
