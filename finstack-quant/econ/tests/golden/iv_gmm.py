# /// script
# requires-python = "==3.14.8"
# dependencies = [
#   "linearmodels==7.0", "numpy==2.5.5", "pandas==3.1.2", "scipy==1.18.1",
#   "statsmodels==0.15.0", "pyhdfe==0.2.1", "formulaic==1.2.2",
# ]
# ///
"""Reproduce both suites from the workspace root with the command in their metadata."""

import hashlib
import json
from pathlib import Path
import platform

import linearmodels
from linearmodels.iv import IV2SLS, IVGMM
import numpy as np
import pandas as pd
import scipy
from scipy.stats import chi2, f

# Original input in unit-major order, with two excluded instruments and one
# exogenous control. Dummies provide an independent check on within estimation.
unit = np.repeat(np.arange(4), 4)
date = np.tile(np.arange(4), 4)
x = np.array([1, 4, 2, 3, 6, 0, 2, 2, 1, 1, 3, 5, 0, 2, 6, 4])
d = np.array([2, 3, 5, 7, -2, 1, 4, 3, -1, 1, 4, 5, 6, 2, 7, -1])
y = np.array([5, 9, 17, 19, -6, 6, 11, 7, -4, 4, 15, 13, 18, 6, 23, -4])
z = np.column_stack((
    [1, 1, 3, 5, -3, 0, 4, 2, -3, 4, 1, 4, 4, 1, 6, -3],
    [4, 0, -2, 3, 2, 1, 3, 2, 1, 4, -2, 3, 1, 3, 1, 4],
))
n = len(y)
controls = np.column_stack((np.ones(n), x))
effects = np.column_stack((np.eye(4)[unit], np.eye(4)[date, 1:], x))
null = 1.5


def _write(method: str, cases: list[dict[str, object]]) -> None:
    """Write one suite with hashes of the generator and its numerical cases."""
    path = Path(__file__)
    data = json.dumps(cases, sort_keys=True, allow_nan=False)
    meta = {
        "suite_id": "econ_" + method,
        "description": "Independent linear instrument and moment references",
        "reference_source": {"name": "linearmodels", "version": linearmodels.__version__},
        "generated": {
            "at": "2026-12-13",
            "by": path.name,
            "command": "uv run --no-project --script finstack-quant/econ/tests/golden/iv_gmm.py",
        },
        "status": "provisional",
        "schema_version": 1,
        "extra": {
            "source": "https://bashtage.github.io/linearmodels/iv/mathematical-formula.html",
            "python": platform.python_version(),
            "numpy": np.__version__,
            "pandas": pd.__version__,
            "scipy": scipy.__version__,
            "generator_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "sorted_cases_sha256": hashlib.sha256(data.encode()).hexdigest(),
            "abs_tolerance": 1e-10,
            "rel_tolerance": 1e-10,
        },
    }
    output = json.dumps({"meta": meta, "cases": cases}, indent=2, allow_nan=False)
    path.with_name(method + ".json").write_text(output + "\n", encoding="utf-8")


def _iv_case(method: str) -> dict[str, object]:
    """Fit 2SLS and test the excluded instruments under one covariance convention."""
    panel = method.startswith("cr")
    included = effects if panel else controls
    k = 2 if panel else 3
    cov = {"classical": "unadjusted", "hc1": "robust"}.get(method, "clustered")
    options = {"cov_type": cov, "debiased": method != "cr0"}
    if panel:
        options["clusters"] = unit
    fit = IV2SLS(y, included, d, z).fit(**options)
    full = np.column_stack((included, z))
    q = z.shape[1]

    def test(response: np.ndarray) -> list[float]:
        # Regress directly on both included and excluded instruments. The
        # classical F uses the reduced-form residual degrees of freedom.
        auxiliary = IV2SLS(response, full, None, None).fit(**options)
        wald = auxiliary.wald_test(np.eye(full.shape[1])[-q:]).stat
        if method == "classical":
            return [wald / q, f.sf(wald / q, q, n - full.shape[1])]
        return [wald, chi2.sf(wald, q)]

    index = None
    if panel:
        index = {"entities": unit.tolist(), "periods": date.tolist(), "time_effects": True}
    return {
        "spec": {
            "controls": ["x"],
            "instruments": ["z", "w"],
            "treatment": "d",
            "intercept": not panel,
            "covariance": method,
            "panel": index,
            "level": 0.95,
        },
        "controls": x.tolist(),
        "instruments": z.ravel().tolist(),
        "treatment": d.tolist(),
        "y": y.tolist(),
        "null": null,
        "beta": fit.params.to_numpy()[-k:].tolist(),
        "covariance": fit.cov.to_numpy()[-k:, -k:].tolist(),
        "residuals": fit.resids.tolist(),
        "partial": fit.first_stage.diagnostics["partial.rsquared"].iloc[0],
        "first": test(d),
        "ar": test(y - null * d),
    }


def _gmm_case(method: str) -> dict[str, object]:
    """Fit linear GMM with the requested moment weight and HC0 uncertainty."""
    # Start at 2SLS except in the identity case. Use uncentered moment
    # products with divisor N for both weighting and final HC0 inference.
    model = IVGMM(y, controls, d, z, weight_type="robust", center=False, debiased=False)
    fit = model.fit(
        iter_limit=2 if method == "two_step" else 1,
        initial_weight=np.eye(4) if method == "identity" else None,
        cov_type="robust",
        debiased=False,
    )
    return {
        "spec": {"names": ["x", "d"], "instruments": ["x", "z", "w"], "intercept": True, "weighting": method},
        "x": np.column_stack((x, d)).ravel().tolist(),
        "y": y.tolist(),
        "instruments": np.column_stack((x, z)).ravel().tolist(),
        "beta": fit.params.tolist(),
        "residuals": fit.resids.tolist(),
        "covariance": fit.cov.to_numpy().tolist(),
        "objective": fit.j_stat.stat / n,
        "hansen": [fit.j_stat.stat, fit.j_stat.pval] if method == "two_step" else None,
    }


if __name__ == "__main__":
    _write("iv", [_iv_case(m) for m in ("classical", "hc1", "cr0", "cr1")])
    _write("gmm", [_gmm_case(m) for m in ("identity", "two_stage", "two_step")])
