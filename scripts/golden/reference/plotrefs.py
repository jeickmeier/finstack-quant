"""Mixed worksheet for the plot tests: SABR smiles, an equity ladder, PCA, a tree and discount factors.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.plotrefs``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces (paths under finstack-quant-py/tests/):

- test_plots_rates.py:163 to :165  ``sabr normal`` volatilities in bp, one row per forward
- test_plots_rates.py:172 to :174  ``sabr lognormal`` volatilities (decimal), one row per forward
- test_plots_ladders.py:55 to :60  ``equity_ladder pv`` in USD at the six spot shocks
- test_plots_ladders.py:67         ``equity_ladder pnl`` in USD
- test_plots_ladders.py:74 to :79  ``equity_ladder delta``
- test_plots_ladders.py:87 to :92  ``equity_ladder gamma``
- test_plots_models.py:28          first two entries of ``pca explained_variance_share``
- test_plots_option_diagnostics.py:67  ``tree root_value`` and ``tree premium`` for 3 and 15 steps
- test_plots_markets.py:58         ``discount_factors`` (the pin's leading 1.0 is not printed)

No pin was found in the plot tests for ``equity_ladder year_fraction``, the third
explained-variance share, the eigenvector matrix or the histogram edges (the
histogram's sample is the ``Fund`` return series of ``test_plots_portfolio.py``; its
counts and edges were not matched to any literal).

Conventions, all written into this file:

- SABR: Hagan's lognormal expansion with alpha 0.03, beta 0.5, nu 0.4, rho -0.2, one
  year to expiry, forwards 2.0%, 2.3%, 2.5% and strikes 2%, 3%, 4%, evaluated in
  ``decimal`` at 65 significant digits and rounded to binary64 at the end. The
  ``normal`` rows differ from the lognormal ones in three coded steps: the prefactor is
  multiplied by ``scale(log(F/K)) * sqrt(F * K)``, the first term of the time
  correction uses ``(1 - beta)**2 - 1`` in place of ``(1 - beta)**2``, and the result
  is multiplied by 10,000. Only the beta 0.5 branch runs; the beta 0 normal branch and the
  non-positive-rate return are kept from the worksheet and are never reached.
- Equity ladder: Black-Scholes call, spot and strike 4,500, rate 4%, dividend yield
  1.5%, volatility 20%, all continuous, 100 options, expiry 2024-06-21 from
  2024-02-01 on ACT/365F. Delta is the central difference of PV over shocks of plus and
  minus 0.1 percentage points, divided by 9 (twice USD 4.50); gamma is the second
  difference divided by ``4.5**2``. The bump size is hard-coded.
- PCA: NumPy ``eigvalsh`` and ``eigh`` of the sample correlation matrix of five
  observations of three series, eigenvalues in descending order divided by the trace
  of three. Eigenvector signs are whatever LAPACK returns.
- Tree: Leisen-Reimer American put, spot and strike 100, rate 5%, one year, with the
  Peizer-Pratt inversion applied to the hard-coded 0.15 and 0.35. Those are d2 and d1
  for 20% volatility; the volatility itself appears nowhere in the code. The premium is the root value times 25 contracts.
- Discount factors: ``exp(-x)`` for the rate-time products -0.0025, 0.01 and 0.2.

Produced with Python 3.14.8 and NumPy 2.5.1.
"""

from datetime import date
from decimal import Decimal, getcontext
import math
from statistics import NormalDist

import numpy as np

getcontext().prec = 65

SABR_FORWARDS = [0.02, 0.023, 0.025]
SABR_STRIKES = [0.02, 0.03, 0.04]
LADDER_AS_OF = date(2024, 2, 1)
LADDER_EXPIRY = date(2024, 6, 21)
LADDER_SHOCKS = [-25, -5, 0, 5, 10, 25]
PCA_OBSERVATIONS = [[-2, -1, 0], [-1, 3, 2], [0, 0, -1], [1, 1, 2], [3, 0, -4]]
HISTOGRAM_SAMPLE = [0.1, -0.04, -0.08, 0.03, -0.02, 0.05]
TREE_STEPS = [3, 15]
RATE_TIME_PRODUCTS = [-0.0025, 0.01, 0.2]


def to_decimal(value: float | Decimal) -> Decimal:
    """Decimal of the shortest decimal string of ``value``."""
    return Decimal(str(value))


def chi(z: Decimal, rho: Decimal) -> Decimal:
    """Hagan's ``x(z)`` for correlation ``rho``, with the closed forms at rho = 1 and rho = -1."""
    z, rho = map(to_decimal, [z, rho])
    if rho == 1:
        return -(1 - z).ln()
    if rho == -1:
        return (1 + z).ln()
    return (((1 - 2 * rho * z + z * z).sqrt() + z - rho) / (1 - rho)).ln()


def expansion_scale(log_moneyness: Decimal) -> Decimal:
    """Series ``1 + x^2/24 + x^4/1920`` of Hagan's expansion."""
    return 1 + log_moneyness * log_moneyness / 24 + log_moneyness**4 / 1920


def sabr_volatility(
    alpha: float,
    beta: float,
    nu: float,
    rho: float,
    forward: float,
    strike: float,
    expiry: float,
    normal: bool | None = None,
) -> Decimal | None:
    """Hagan implied volatility (decimal): lognormal, or normal when ``normal`` is true."""
    alpha, beta, nu, rho, forward, strike, expiry = map(to_decimal, [alpha, beta, nu, rho, forward, strike, expiry])
    if normal is None:
        normal = beta == 0
    if normal and beta == 0:
        z = (forward - strike) * nu / alpha
        return alpha * (z / chi(z, rho) if z else 1) * (1 + (2 - 3 * rho * rho) * nu * nu * expiry / 24)
    if forward <= 0 or strike <= 0:
        return None
    complement = 1 - beta
    log_moneyness = (forward / strike).ln()
    mid = (forward * strike) ** (complement / 2)
    z = nu * mid * log_moneyness / alpha
    prefactor = alpha / mid / expansion_scale(complement * log_moneyness)
    if normal:
        prefactor *= expansion_scale(log_moneyness) * (forward * strike).sqrt()
    return (
        prefactor
        * (z / chi(z, rho) if z else 1)
        * (
            1
            + expiry
            * (
                (complement * complement - int(normal)) * alpha * alpha / mid**2
                + 6 * rho * beta * nu * alpha / mid
                + (2 - 3 * rho * rho) * nu * nu
            )
            / 24
        )
    )


def ladder_pv(shock: float, year_fraction: float) -> float:
    """PV in USD of 100 calls struck at 4,500 with spot shocked by ``shock`` percent."""
    spot = 4500 * (1 + shock / 100)
    strike = 4500
    cdf = NormalDist().cdf
    d1 = (math.log(spot / strike) + (0.04 - 0.015 + 0.2 * 0.2 / 2) * year_fraction) / (0.2 * math.sqrt(year_fraction))
    return 100 * (
        spot * math.exp(-0.015 * year_fraction) * cdf(d1)
        - strike * math.exp(-0.04 * year_fraction) * cdf(d1 - 0.2 * math.sqrt(year_fraction))
    )


def peizer_pratt(z: float, steps: int) -> float:
    """Peizer-Pratt inversion of the normal quantile ``z`` on a tree of ``steps`` steps."""
    return 0.5 + 0.5 * math.copysign(
        math.sqrt(1 - math.exp(-((z / (steps + 1 / 3 + 0.1 / (steps + 1))) ** 2) * (steps + 1 / 6))), z
    )


def put_payoff(level: int, ups: int, up: float, down: float) -> float:
    """Exercise value of the 100 put after ``ups`` up-moves out of ``level`` steps from spot 100."""
    return max(100 - 100 * up**ups * down ** (level - ups), 0)


def tree_root(steps: int) -> float:
    """Root value of the Leisen-Reimer American put on a tree of ``steps`` steps."""
    probability = peizer_pratt(0.15, steps)
    up = math.exp(0.05 / steps) * peizer_pratt(0.35, steps) / probability
    down = math.exp(0.05 / steps) * (1 - peizer_pratt(0.35, steps)) / (1 - probability)
    nodes = [put_payoff(steps, ups, up, down) for ups in range(steps + 1)]
    for level in range(steps - 1, -1, -1):
        nodes = [
            max(
                put_payoff(level, ups, up, down),
                math.exp(-0.05 / steps) * (probability * nodes[ups + 1] + (1 - probability) * nodes[ups]),
            )
            for ups in range(level + 1)
        ]
    return nodes[0]


def print_sabr() -> None:
    """Print the normal (bp) and lognormal (decimal) smiles, one row per forward."""
    for normal in (True, False):
        rows = [
            [
                float(sabr_volatility(0.03, 0.5, 0.4, -0.2, forward, strike, 1, normal)) * (10000 if normal else 1)
                for strike in SABR_STRIKES
            ]
            for forward in SABR_FORWARDS
        ]
        label = "sabr normal volatility (bp" if normal else "sabr lognormal volatility (decimal"
        print(f"{label}; rows forwards 2.0%, 2.3%, 2.5%; columns strikes 2%, 3%, 4%) = {rows!r}")


def print_ladder() -> None:
    """Print PV, P&L, delta and gamma of the equity call at the six spot shocks."""
    year_fraction = (LADDER_EXPIRY - LADDER_AS_OF).days / 365
    print(f"equity_ladder year_fraction (ACT/365F) = {year_fraction!r}")
    pv = [ladder_pv(shock, year_fraction) for shock in LADDER_SHOCKS]
    pnl = [ladder_pv(shock, year_fraction) - ladder_pv(0, year_fraction) for shock in LADDER_SHOCKS]
    delta = [
        (ladder_pv(shock + 0.1, year_fraction) - ladder_pv(shock - 0.1, year_fraction)) / 9 for shock in LADDER_SHOCKS
    ]
    gamma = [
        (
            ladder_pv(shock + 0.1, year_fraction)
            + ladder_pv(shock - 0.1, year_fraction)
            - 2 * ladder_pv(shock, year_fraction)
        )
        / 4.5**2
        for shock in LADDER_SHOCKS
    ]
    shocks = "spot shocks -25%, -5%, 0%, 5%, 10%, 25%"
    print(f"equity_ladder pv (USD; {shocks}) = {pv!r}")
    print(f"equity_ladder pnl (USD against the unshocked PV; {shocks}) = {pnl!r}")
    print(f"equity_ladder delta (USD per USD of spot, 100 options; {shocks}) = {delta!r}")
    print(f"equity_ladder gamma (USD per USD of spot squared, 100 options; {shocks}) = {gamma!r}")


def print_pca_and_histogram() -> None:
    """Print the explained-variance shares, the eigenvectors and the six-bin histogram."""
    correlation = np.corrcoef(PCA_OBSERVATIONS, rowvar=False)
    shares = (np.linalg.eigvalsh(correlation)[::-1] / 3).tolist()
    vectors = np.linalg.eigh(correlation)[1][:, ::-1].tolist()
    print(f"pca explained_variance_share (descending, fraction of trace) = {shares!r}")
    print(f"pca eigenvectors (rows series, columns components in descending order) = {vectors!r}")
    counts, edges = np.histogram(HISTOGRAM_SAMPLE, 6)
    print(f"histogram counts (six equal-width bins) = {counts.tolist()!r}")
    print(f"histogram edges (decimal returns) = {edges.tolist()!r}")


def main() -> None:
    """Print every block in the order of the original worksheet."""
    print_sabr()
    print_ladder()
    print_pca_and_histogram()
    for steps in TREE_STEPS:
        root = tree_root(steps)
        print(f"tree steps={steps} root_value (USD per option) = {root!r}")
        print(f"tree steps={steps} premium (USD, 25 contracts) = {root * 25!r}")
    factors = [math.exp(-product) for product in RATE_TIME_PRODUCTS]
    print(f"discount_factors (rate-time products -0.0025, 0.01, 0.2) = {factors!r}")


if __name__ == "__main__":
    main()
