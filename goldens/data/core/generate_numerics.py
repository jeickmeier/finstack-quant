"""Regenerate the core numerics fixtures with Python ``decimal`` and NumPy.

Run from the repository root::

    uv run --no-sync python goldens/data/core/generate_numerics.py

It writes four suites beside this script:

- ``binomial_pmf.json``: every cell of five binomial distributions, from
  ``math.comb`` and 100-digit ``Decimal`` powers of the binary64 probability.
- ``gauss_legendre_grid.json``: composite Gauss-Legendre points and weights on
  [0, 4], from ``numpy.polynomial.legendre.leggauss`` mapped to equal panels.
- ``correlation_factor.json``: the pivoted Cholesky factor of a 32 by 32
  correlation matrix of rank 16. The pivot at each step is the variable with the
  largest conditional variance given those already chosen, from
  ``numpy.linalg.solve``, and the lowest index wins a tie. LAPACK then factors
  the chosen block, and the remaining rows solve against it. Rows and columns are
  in input order: the column of each pivot keeps that variable's index.
- ``interpolation.json``: a log-linear CPI curve between its knots and a linear
  curve extended to the left of its first knot. Both have a closed form,
  evaluated in 50-digit ``Decimal``.
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, getcontext
import json
from math import comb
from pathlib import Path
import platform
from typing import Any

import numpy as np

HERE = Path(__file__).resolve().parent
COMMAND = "uv run --no-sync python goldens/data/core/generate_numerics.py"
BINOMIAL = [(25, 0.01), (125, 0.2), (1000, 0.5), (125, 1e-8), (125, 0.99999999)]
GRIDS = [(8, 1), (8, 8), (16, 1), (16, 8)]
DIMENSION, RANK, SEED = 32, 16, 20261230


def binomial_case(trials: int, probability: float) -> dict[str, Any]:
    """Every probability of ``Binomial(trials, probability)``."""
    getcontext().prec = 100
    p = Decimal(probability)
    q = 1 - p
    mass = [float(comb(trials, k) * p**k * q ** (trials - k)) for k in range(trials + 1)]
    return {"id": f"n{trials}_p{probability}", "trials": trials, "probability": probability, "mass": mass}


def legendre_case(order: int, panels: int) -> dict[str, Any]:
    """Composite rule of ``order`` nodes on each of ``panels`` panels of [0, 4]."""
    low, high = 0.0, 4.0
    nodes, weights = np.polynomial.legendre.leggauss(order)
    width = (high - low) / panels
    grid = [
        [float(low + width * (panel + (1 + node) / 2)), float(weight * width / 2)]
        for panel in range(panels)
        for node, weight in zip(nodes, weights, strict=True)
    ]
    return {"id": f"order_{order}_panels_{panels}", "a": low, "b": high, "order": order, "panels": panels, "grid": grid}


def correlation_case() -> dict[str, Any]:
    """Pivoted factor of a rank-deficient correlation matrix, rows and columns in input order."""
    loadings = np.random.default_rng(SEED).standard_normal((DIMENSION, RANK))
    loadings /= np.linalg.norm(loadings, axis=1, keepdims=True)
    matrix = loadings @ loadings.T
    matrix = (matrix + matrix.T) / 2
    np.fill_diagonal(matrix, 1.0)

    chosen: list[int] = []
    for _ in range(RANK):
        block = matrix[np.ix_(chosen, chosen)]
        variances = {}
        for i in range(DIMENSION):
            if i not in chosen:
                cross = matrix[i, chosen]
                variances[i] = 1.0 - (cross @ np.linalg.solve(block, cross) if chosen else 0.0)
        chosen.append(max(variances, key=lambda i: (variances[i], -i)))
    lower = np.linalg.cholesky(matrix[np.ix_(chosen, chosen)])
    factor = np.zeros((DIMENSION, DIMENSION))
    factor[:, chosen] = np.linalg.solve(lower, matrix[chosen, :]).T
    for position, variable in enumerate(chosen):
        factor[variable, chosen[position + 1 :]] = 0.0
    return {
        "id": f"rank_{RANK}_of_{DIMENSION}",
        "n": DIMENSION,
        "rank": RANK,
        "pivot_tolerance": 1e-10,
        "matrix": matrix.ravel().tolist(),
        "factor": factor.ravel().tolist(),
    }


def interpolation_cases() -> list[dict[str, Any]]:
    """A log-linear CPI curve inside its grid and a linear curve before it."""
    getcontext().prec = 50
    growth = Decimal("1.025")
    knots = [[k / 2, float(300 * growth ** (Decimal(k) / 2))] for k in range(11)]
    times = [0.05, 0.25, 0.7, 1.35, 2.75, 3.25, 4.9]
    cpi = {
        "id": "cpi_log_linear_between_knots",
        "curve": "cpi",
        "knots": knots,
        "queries": [[t, float(300 * growth ** Decimal(t))] for t in times],
    }
    factors = [[k / 2, float((Decimal("-0.04") * Decimal(k) / 2).exp())] for k in range(10)]
    (t0, y0), (t1, y1) = ((Decimal(t), Decimal(y)) for t, y in factors[:2])
    slope = (y1 - y0) / (t1 - t0)
    left = {
        "id": "linear_extended_left",
        "curve": "linear",
        "knots": factors,
        "queries": [[t, float(y0 + slope * (Decimal(t) - t0))] for t in (-0.25, -1.0, -3.0)],
    }
    return [cpi, left]


def write(name: str, description: str, method: str, tolerance: dict[str, float], cases: list[dict[str, Any]]) -> None:
    """Write one suite beside this script."""
    suite = {
        "meta": {
            "suite_id": name,
            "description": description,
            "reference_source": {
                "name": method,
                "version": f"Python {platform.python_version()}, NumPy {np.__version__}",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "goldens/data/core/generate_numerics.py",
                "command": COMMAND,
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {"tolerance": tolerance},
        },
        "cases": cases,
    }
    (HERE / f"{name}.json").write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


def main() -> None:
    """Write the four fixtures."""
    write(
        "binomial_pmf",
        "Every cell of five binomial distributions, including cells near the smallest double",
        "Python math.comb and decimal at 100 digits",
        {"relative": 1e-12, "relative_floor": 1e-300},
        [binomial_case(*case) for case in BINOMIAL],
    )
    write(
        "gauss_legendre_grid",
        "Composite Gauss-Legendre points and weights on [0, 4]",
        "NumPy leggauss",
        {"point": 1e-14, "weight": 1e-15},
        [legendre_case(*case) for case in GRIDS],
    )
    write(
        "correlation_factor",
        "Pivoted Cholesky factor of a rank-deficient correlation matrix, rows and columns in input order",
        "NumPy LAPACK Cholesky and solve",
        {"absolute": 1e-12},
        [correlation_case()],
    )
    write(
        "interpolation",
        "CPI between knots growing at 2.5% a year, and a 4% discount grid extended left on its first secant",
        "Python decimal at 50 digits",
        {"relative": 2e-13},
        interpolation_cases(),
    )


if __name__ == "__main__":
    main()
