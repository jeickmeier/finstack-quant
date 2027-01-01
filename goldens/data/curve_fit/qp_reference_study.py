# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "scipy==1.18.1", "clarabel==0.11.1"]
# ///
"""Sensitivity study of the solver library alone, outside any regression test.

Run uv run goldens/data/curve_fit/qp_reference_study.py. This produces no
fixtures. Clarabel statuses are measurements, never independent solutions.
Two equality rows have an explicit feasible point by construction. SciPy
PAVA supplies the independent optima for the ordered programs. See the
curve-fit solver evidence for the two matrix families.
"""

from __future__ import annotations

from collections import Counter
import sys
from typing import Any

import clarabel as cb
import numpy as np
from scipy.optimize import isotonic_regression
from scipy.sparse import csc_matrix, eye


def solve(matrix: np.ndarray, bounds: np.ndarray, *, equality: bool, target: float, accept: int) -> Any:
    """Call Clarabel on a unit quadratic with the specified linear rows."""
    settings = cb.DefaultSettings()
    settings.verbose = False
    settings.tol_gap_abs = settings.tol_gap_rel = settings.tol_feas = target
    settings.reduced_tol_gap_abs = settings.reduced_tol_gap_rel = settings.reduced_tol_feas = accept * target
    cone = cb.ZeroConeT(len(bounds)) if equality else cb.NonnegativeConeT(len(bounds))
    n = matrix.shape[1]
    return cb.DefaultSolver(eye(n, format="csc"), np.zeros(n), csc_matrix(matrix), bounds, [cone], settings).solve()


def pins(step: int, floor: float, accept: int) -> None:
    """Rotations of two feasible planes d1 = 0 and d1 + delta * d2 = 1."""
    for decade in (-7, -6, -5, -4):
        counts: Counter[str] = Counter()
        for j in range(1, 31):
            sine, cosine = np.sin(j), np.cos(j)
            for delta in np.geomspace(10.0**decade, 10.0 ** (decade + 1), 10, endpoint=False):
                matrix = np.array([[cosine, sine], [cosine - delta * sine, sine + delta * cosine]])
                bounds = np.array([0.0, 1.0])
                length = 1 / (delta * step)
                result = solve(length * matrix, bounds, equality=True, target=floor, accept=accept)
                status = str(result.status)
                if (
                    status in ("Solved", "AlmostSolved")
                    and np.max(abs(matrix @ (length * np.array(result.x)) - bounds)) > 1e-9
                ):
                    status = "outside"
                counts[status] += 1
        sys.stdout.write(f"pins {step} {floor} {accept} {decade} {dict(counts)}\n")


def ordered(step: int, factor: float, floor: float, accept: int) -> None:
    """Deterministic perturbations of the SciPy monotone regression example."""
    y = np.array([1.5, 1.0, 4.0, 6.0, 5.7, 5.0, 7.8, 9.0, 7.5, 9.5, 9.0])
    matrix = -np.diff(np.eye(11), axis=0)
    counts: Counter[str] = Counter()
    worst = 0.0
    for j in range(1, 101):
        sample = y + 0.25 * np.sin(np.arange(11) * j)
        truth = isotonic_regression(sample).x
        miss = max(matrix @ sample)
        length = miss / (np.sqrt(2) * step)
        for tol in (1e-8, 1e-9, 1e-10):
            result = solve(
                matrix * length / miss,
                -matrix @ sample / miss,
                equality=False,
                target=max(factor * tol / miss, floor),
                accept=accept,
            )
            status = str(result.status)
            if status in ("Solved", "AlmostSolved"):
                actual = sample + length * np.array(result.x)
                if np.max(matrix @ actual) > tol:
                    status = "outside"
                else:
                    worst = max(worst, np.max(abs(actual - truth)))
                    if np.any((np.abs(np.diff(actual)) <= tol) != (np.diff(truth) == 0)):
                        counts["binding disagreement"] += 1
            counts[status] += 1
    sys.stdout.write(f"ordered {step} {factor} {floor} {accept} {dict(counts)} {worst}\n")


if __name__ == "__main__":
    for size in (10, 30, 100, 200, 300, 1000):
        pins(size, 1e-13, 10)
        ordered(size, 1e-4, 1e-13, 10)
    for limit in (1e-12, 1e-14):
        pins(100, limit, 10)
        ordered(100, 1e-4, limit, 10)
    for multiple in (1, 100):
        pins(100, 1e-13, multiple)
        ordered(100, 1e-4, 1e-13, multiple)
    for coefficient in (1e-3, 1e-5):
        ordered(100, coefficient, 1e-13, 10)
