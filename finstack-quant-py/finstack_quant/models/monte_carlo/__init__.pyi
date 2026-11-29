"""
Monte Carlo convenience bindings (``finstack-quant-models``).

Exposes path simulation for the built-in processes, Markov and
path-dependent (:func:`simulate_paths`), GBM and Heston pricers, and finite-difference Greek
estimators. Processes and discretization schemes are selected by the plain-data
spec passed to :func:`simulate_paths`; the Rust process, discretization, RNG
and payoff types are not surfaced as standalone Python types, and the pricers
take their parameters directly as numeric arguments.

Examples
--------
>>> from finstack_quant.models import HestonParams
>>> HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7).satisfies_feller()
True
"""

from __future__ import annotations
from finstack_quant.models.monte_carlo._results import (
    Estimate as Estimate,
    ExerciseBoundaryPoint as ExerciseBoundaryPoint,
    LsmcResult as LsmcResult,
    LrmGreeks as LrmGreeks,
    MoneyEstimate as MoneyEstimate,
    PathSummary as PathSummary,
)
from finstack_quant.models.monte_carlo._engine import (
    price_heston as price_heston,
    simulate_paths as simulate_paths,
)
from finstack_quant.models.monte_carlo._pricers import (
    EuropeanPricer as EuropeanPricer,
    LsmcPricer as LsmcPricer,
    PathDependentPricer as PathDependentPricer,
)
from finstack_quant.models.monte_carlo._greeks import (
    finite_diff_delta as finite_diff_delta,
    finite_diff_gamma as finite_diff_gamma,
)

__all__ = [
    "Estimate",
    "EuropeanPricer",
    "ExerciseBoundaryPoint",
    "LrmGreeks",
    "LsmcPricer",
    "LsmcResult",
    "MoneyEstimate",
    "PathDependentPricer",
    "PathSummary",
    "finite_diff_delta",
    "finite_diff_gamma",
    "price_heston",
    "simulate_paths",
]
