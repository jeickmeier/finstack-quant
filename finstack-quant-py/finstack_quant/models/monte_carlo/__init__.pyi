"""
Monte Carlo convenience bindings (``finstack-quant-models``).

Use :func:`simulate_paths` to capture paths for a built-in process and
discretization scheme. European GBM and Heston pricers require a simulation
grid ending at market expiry. Asian prices and likelihood-ratio Greeks use
the same grid, fixing rows, averaging convention and observed history.
The finite-difference functions estimate European spot sensitivities.

Examples
--------
>>> from finstack_quant.models.monte_carlo import EuropeanPricer
>>> market = dict(
...     spot=100,
...     strike=100,
...     rate=0.05,
...     dividend_yield=0.0,
...     volatility=0.2,
...     time_to_expiry=1.0,
...     option_type="call",
... )
>>> grid = {"type": "times", "times": [0.0, 1.0]}
>>> EuropeanPricer(1000, 42).price_gbm(market, grid).estimate.num_paths
1000
"""

from __future__ import annotations
from finstack_quant.models.monte_carlo._results import (
    Estimate as Estimate,
    ExerciseBoundaryPoint as ExerciseBoundaryPoint,
    LsmcResult as LsmcResult,
    LrmGreeks as LrmGreeks,
    MoneyEstimate as MoneyEstimate,
    MonteCarloResult as MonteCarloResult,
    PathSummary as PathSummary,
)
from finstack_quant.models.monte_carlo._engine import (
    estimate_panel as estimate_panel,
    price_heston as price_heston,
    simulate_paths as simulate_paths,
    strong_error_table as strong_error_table,
)
from finstack_quant.models.monte_carlo._pricers import (
    EuropeanPricer as EuropeanPricer,
    LsmcPricer as LsmcPricer,
    PathDependentPricer as PathDependentPricer,
)
from finstack_quant.models.monte_carlo._greeks import (
    FiniteDiffEstimate as FiniteDiffEstimate,
    finite_diff_delta as finite_diff_delta,
    finite_diff_gamma as finite_diff_gamma,
)

__all__ = [
    "Estimate",
    "EuropeanPricer",
    "ExerciseBoundaryPoint",
    "FiniteDiffEstimate",
    "LrmGreeks",
    "LsmcPricer",
    "LsmcResult",
    "MoneyEstimate",
    "MonteCarloResult",
    "PathDependentPricer",
    "PathSummary",
    "estimate_panel",
    "finite_diff_delta",
    "finite_diff_gamma",
    "price_heston",
    "simulate_paths",
    "strong_error_table",
]
