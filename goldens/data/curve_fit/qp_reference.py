# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "scipy==1.18.1", "osqp==1.1.3"]
# ///
"""Reproduce the curve-fit quadratic programs with SciPy PAVA and OSQP.

Run from the repository root with uv run goldens/data/curve_fit/qp_reference.py.
These synthetic regressions are undated. Responses, fitted values and row slacks
are in bp. The raw weights and x are dimensionless. With zero curvature penalty
the design at the knots is the identity. Off the knots we use SciPy CubicSpline.
OSQP receives the objective on the original knot ordinates, without whitening,
equality reduction or an initial regression. See solver-evidence.md for details.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np
import osqp
from scipy import sparse
from scipy.interpolate import CubicSpline
from scipy.linalg.lapack import dpstrf
from scipy.optimize import isotonic_regression

ROW = {"kind": "row", "cohort": "ALL", "effects": []}
KNOTS = [0, 1, 2]
SOURCE = "https://docs.scipy.org/doc/scipy-1.18.0/reference/generated/scipy.optimize.isotonic_regression.html"


def comparison(name: str, points: list[float], target: float | None, relation: str) -> dict[str, Any]:
    """Specify a comparison with a constant, or between adjacent points."""
    return {
        "kind": "compare",
        "name": name,
        "high": ROW,
        "low": ROW if target is None else {"kind": "constant", "value": target},
        "relation": relation,
        "gap": 0,
        "grid": {
            "column": "x",
            "points": {"kind": "fixed", "values": points},
            "pairing": "consecutive" if target is None else "same",
        },
    }


def inputs(knots: list[int], x: list[float], y: list[float], w: list[float], *rows: dict[str, Any]) -> dict[str, Any]:
    """Explicit production inputs shared across hosts."""
    return {
        "x": x,
        "y": y,
        "w": w,
        "probe": knots,
        "spec": {
            "schema": "finstack_quant.curve_fit_spec/1",
            "cohort": {"mode": "pooled", "label": "ALL"},
            "response": {"column": "y", "transform": "identity", "unit": "bp"},
            "weights": {"kind": "raw", "column": "w"},
            "terms": [
                {
                    "kind": "spline",
                    "name": "base",
                    "x": "x",
                    "basis": "natural_cubic",
                    "knots": {"kind": "fixed", "values": knots},
                    "scope": "per_cohort",
                    "penalties": [],
                }
            ],
            "loss": {"kind": "squared"},
            "search": {"kind": "fixed", "values": {}},
            "control": {
                "tolerance": 1e-10,
                "max_iterations": 200,
                "min_pivot": 1e-10,
                "feasibility_tolerance": 1e-9,
            },
            "constraints": rows,
        },
    }


def reference(case: dict[str, Any], points: list[float], lower: list[float], upper: list[float]) -> Any:
    """Ask OSQP for the unscaled, full-grid quadratic program."""
    basis = CubicSpline(KNOTS, np.eye(3), bc_type="natural")
    design = basis(case["x"])
    weighted = design.T @ np.diag(case["w"])
    solver = osqp.OSQP()
    solver.setup(
        P=sparse.csc_matrix(weighted @ design),
        q=-weighted @ case["y"],
        A=sparse.csc_matrix(basis(points)),
        l=np.array(lower),
        u=np.array(upper),
        eps_abs=1e-12,
        eps_rel=1e-12,
        eps_prim_inf=1e-10,
        polishing=True,
        verbose=False,
    )
    return solver.solve(raise_error=False)


def cases() -> list[dict[str, Any]]:
    """Published isotonic example and three independent three-knot problems."""
    grid = list(range(11))
    y = [1.5, 1.0, 4.0, 6.0, 5.7, 5.0, 7.8, 9.0, 7.5, 9.5, 9.0]
    order = inputs(grid, grid, y, [1] * 11, comparison("order", grid, None, "ge"))
    isotonic = isotonic_regression(y)
    pin = inputs(KNOTS, [0, 1.5, 2], [2, 7, 10], [1, 1, 4e-11], comparison("pin", [2], 8, "eq"))
    near = reference(pin, [2], [8], [8])
    basis = CubicSpline(KNOTS, np.eye(3), bc_type="natural")(pin["x"])
    gram = basis.T @ np.diag(pin["w"]) @ basis
    scales = np.sqrt(np.diag(gram))
    chol, _, rank, info = dpstrf(gram / np.outer(scales, scales))
    if rank != 3 or info != 0:
        raise RuntimeError((rank, info))
    points = np.linspace(0, 2, 17).tolist()
    dense = inputs(KNOTS, KNOTS, [1, 3, 8], [1, 1, 1], comparison("dense", points, 5, "eq"))
    constant = reference(dense, points, [5] * 17, [5] * 17)
    conflict = inputs(
        KNOTS,
        KNOTS,
        [1, 3, 8],
        [1, 1, 1],
        comparison("pins", [0, 1, 1.25], 5, "eq"),
        comparison("floor", [2], 6, "ge"),
    )
    refused = reference(conflict, [0, 1, 1.25, 2], [5, 5, 5, 6], [5, 5, 5, np.inf])
    reverse = inputs(
        KNOTS,
        KNOTS,
        [1, 3, 8],
        [1, 1, 1],
        comparison("pins", [0.75, 1, 2], 5, "eq"),
        comparison("floor", [0], 6, "ge"),
    )
    reverse_refused = reference(reverse, [0.75, 1, 2, 0], [5, 5, 5, 6], [5, 5, 5, np.inf])
    if reverse_refused.info.status != "primal infeasible":
        raise RuntimeError(reverse_refused.info.status)
    if near.info.status != "solved" or constant.info.status != "solved" or refused.info.status != "primal infeasible":
        raise RuntimeError((near.info.status, constant.info.status, refused.info.status))
    return [
        {
            "id": "published_pava",
            "inputs": order,
            "expected": {
                "values": isotonic.x.tolist(),
                "binding": [True, False, False, True, True, False, False, True, False, True],
                "tolerance": {"type": "abs", "value": 1e-8},
            },
        },
        {
            "id": "near_pivot",
            "inputs": pin,
            "expected": {
                "values": near.x.tolist(),
                "min_pivot": float(chol[2, 2] ** 2),
                "binding": [True],
                "tolerance": {"type": "abs", "value": 1e-8},
            },
        },
        {
            "id": "dense_grid",
            "inputs": dense,
            "expected": {
                "values": constant.x.tolist(),
                "binding": [True] * 17,
                "tolerance": {"type": "abs", "value": 1e-9},
            },
        },
        {
            "id": "infeasible_floor",
            "inputs": conflict,
            "expected": {"status": refused.info.status, "constraint": "pins", "point": "at x 1.25 is where"},
        },
        {
            "id": "infeasible_reverse",
            "inputs": reverse,
            "expected": {"status": reverse_refused.info.status, "constraint": "pins", "point": "at x 1 is where"},
        },
    ]


if __name__ == "__main__":
    suite = {
        "meta": {
            "suite_id": "curve_fit_qp",
            "description": "Unpenalized natural splines under linear rows. No valuation date. Responses and values in bp.",
            "reference_source": {
                "name": "SciPy PAVA and CubicSpline, OSQP",
                "version": "1.18.1 / 1.1.3",
                "url": SOURCE,
            },
            "generated": {
                "at": "2027-01-01",
                "by": "qp_reference.py",
                "command": "uv run goldens/data/curve_fit/qp_reference.py",
            },
            "status": "provisional",
            "schema_version": 1,
            "extra": {
                "tolerance": "Dense pins must meet the declared 1e-9 bp feasibility tolerance. Elsewhere allow ten such units for propagation through the solve. The endpoint pin removes the near-null direction.",
                "attribution": "OSQP certifies infeasibility. CURVE-FIT-008 item 6 names the last selected qualifying equality at 1.25 or, in the reverse case, 1.",
            },
        },
        "cases": cases(),
    }
    Path(__file__).with_suffix(".json").write_text(
        json.dumps(suite, indent=2, allow_nan=False) + "\n", encoding="utf-8"
    )
