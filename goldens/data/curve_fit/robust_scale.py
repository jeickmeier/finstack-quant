"""Independent Kish smoothing and Huber fits, regenerated offline with R 4.6.1.

uv run --no-project --with scipy==1.18.1 --with statsmodels==0.15.0 --with numpy==2.5.5 python goldens/data/curve_fit/robust_scale.py
"""

from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
from typing import Any

import numpy as np
from scipy.interpolate import CubicSpline, make_smoothing_spline
from scipy.stats import gaussian_kde
from statsmodels.robust.norms import HuberT
from statsmodels.robust.robust_linear_model import RLM

X = np.arange(1.0, 13.0)
Y = np.array([47, 51, 49, 54, 56, 57, 60, 178, 66, 70, 72, 71], dtype=float)
W = np.array([1, 2, 3, 1, 4, 1, 5, 1, 2, 1, 3, 2])
MULTIPLE = 1.345
FLOOR = 0.01
COMMAND = (
    "uv run --no-project --with scipy==1.18.1 --with statsmodels==0.15.0 "
    "--with numpy==2.5.5 python goldens/data/curve_fit/robust_scale.py"
)


def lower_mad(_model: RLM, residuals: np.ndarray) -> float:
    """Use the two-argument RLM scale interface, with no degrees-of-freedom correction."""
    rscript = shutil.which("Rscript")
    if rscript is None:
        raise RuntimeError("Rscript 4.6.1 is required")
    result = subprocess.check_output(  # noqa: S603 - resolved executable, fixed arguments, numeric stdin only.
        [
            rscript,
            "--vanilla",
            "-e",
            "stopifnot(getRversion() == '4.6.1'); r <- scan('stdin',quiet=TRUE); "
            "cat(sprintf('%.17g',mad(r, center=quantile(r,0.5,type=1),low=TRUE)))",
        ],
        input=" ".join(map(str, residuals)),
        text=True,
    )
    return float(result)


def inputs(knots: list[float], scheme: str, penalty: float, loss: dict[str, Any]) -> dict[str, Any]:
    """Public fit inputs, shared across all three hosts."""
    return {
        "spec": {
            "schema": "finstack_quant.curve_fit_spec/1",
            "cohort": {"mode": "pooled", "label": "ALL"},
            "response": {"column": "y", "transform": "identity", "unit": "bp"},
            "weights": {"kind": scheme, "column": "w"},
            "terms": [
                {
                    "kind": "spline",
                    "name": "base",
                    "x": "x",
                    "basis": "natural_cubic",
                    "knots": {"kind": "fixed", "values": knots},
                    "scope": "per_cohort",
                    "penalties": [{"kind": "curvature", "weight": "lambda"}],
                }
            ],
            "loss": loss,
            "search": {"kind": "fixed", "values": {"lambda": {"scalar": penalty}}},
            "control": {"tolerance": 1e-12, "max_iterations": 500, "min_pivot": 1e-10, "feasibility_tolerance": 1e-9},
            "constraints": [],
        },
        "data": {
            "row_count": len(X),
            "columns": [
                {"name": name, "data": {"type": "float64", "values": column.tolist()}}
                for name, column in (("x", X), ("y", Y), ("w", W.astype(float)))
            ],
        },
    }


def target(value: float, tolerance: float) -> dict[str, Any]:
    """An absolute tolerance in the output unit."""
    return {"value": float(value), "tolerance": {"type": "abs", "value": tolerance}}


def cases() -> list[dict[str, Any]]:
    """Use a smoothing spline and RLM with frequency replication as separate controls."""
    sample = gaussian_kde(X, weights=W)
    summary = {"weight_sum": int(W.sum()), "effective_sample_size": target(sample.neff, 1e-12)}
    smooth = make_smoothing_spline(X, Y, w=sample.weights * sample.neff, lam=1.5)
    results = [
        {
            "id": "kish_smoothing",
            "inputs": inputs(X.tolist(), "effective_sample_size", 1.5, {"kind": "squared"}),
            "expected": {
                **summary,
                "scale": None,
                "threshold": None,
                "predictions": [target(v, 1e-10) for v in smooth(X)],
            },
        }
    ]

    knots = [1.0, 4.0, 8.0, 12.0]
    design = CubicSpline(knots, np.eye(4), bc_type="natural")(X)
    responses = np.repeat(Y, W)
    rows = np.repeat(design, W, axis=0)
    huber = HuberT(t=MULTIPLE)
    adaptive = RLM(responses, rows, M=huber).fit(scale_est=lower_mad, maxiter=6, conv="coefs", tol=1e-14)
    # statsmodels records the initial least-squares scale at index zero.
    for count in (0, 1, 5):
        scale = adaptive.fit_history["scale"][count]
        if scale * MULTIPLE <= FLOOR:
            raise ValueError("The RLM reference needs an inactive threshold floor")
        frozen = RLM(responses, rows, M=huber).fit(
            start_scale=scale, update_scale=False, maxiter=500, conv="coefs", tol=1e-12
        )
        if frozen.fit_history["iteration"] >= 500:
            raise ValueError("RLM exhausted its coefficient convergence budget")
        loss = {"kind": "huber", "multiple": MULTIPLE, "floor": FLOOR, "burn_in": count}
        results.append({
            "id": f"lower_mad_{count}",
            "inputs": inputs(knots, "raw", 0.0, loss),
            "expected": {
                **summary,
                "scale": target(frozen.scale, 1e-10),
                "threshold": target(huber.t * frozen.scale, 1e-10),
                "predictions": [target(v, 1e-9) for v in frozen.predict(design)],
            },
        })
    return results


if __name__ == "__main__":
    fixture = {
        "meta": {
            "suite_id": "curve_fit_robust_scale",
            "schema_version": 1,
            "status": "provisional",
            "description": "Synthetic spreads in bp at twelve tenors. No valuation date or market calibration.",
            "reference_source": {
                "name": "SciPy gaussian_kde and make_smoothing_spline, statsmodels RLM, R stats::mad",
                "version": "SciPy 1.18.1, NumPy 2.5.5, statsmodels 0.15.0, R 4.6.1",
            },
            "generated": {"at": "2027-01-01", "by": "goldens/data/curve_fit/robust_scale.py", "command": COMMAND},
        },
        "cases": cases(),
    }
    Path(__file__).with_suffix(".json").write_text(
        json.dumps(fixture, indent=2, allow_nan=False) + "\n", encoding="utf-8"
    )
