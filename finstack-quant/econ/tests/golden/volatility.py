# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "scipy==1.18.1", "arch==9.0.0"]
# ///
"""Compare fitted conditional variances against arch recursions with matched backcasts."""

import hashlib
import json
from pathlib import Path

import arch
from arch.univariate import EGARCH, GARCH, Normal, StudentsT
import numpy as np
import scipy
from scipy.optimize import minimize
from scipy.special import gammaln


def _observations() -> np.ndarray:
    rng = np.random.default_rng(107)
    h = 1.0
    values = []
    for z in rng.standard_t(6, 400) * np.sqrt(4 / 6):
        r = z * np.sqrt(h)
        values.append(float(0.13 + r))
        h = 0.08 + (0.14 + 0.10 * (r < 0)) * r**2 + 0.7 * h
    return np.array(values)


def _gjr_boundary() -> None:
    """Independent constrained fit in sign-specific slopes with a fixed mean-square backcast."""
    y = np.array([3, -2, 9, 9, -8, -2, 2, 0, 5, 9, -7, 0, -7, -5, -7, 1, 7, 8, -8, -3, -3, 8, -5, 7]) * 0.001
    initial = np.mean(y**2)

    def evaluate(p: np.ndarray) -> tuple[float, float]:
        omega, beta, positive, negative = p
        h = initial
        loss = 0.0
        for e in y:
            loss += 0.5 * (np.log(2 * np.pi * h) + e**2 / h)
            h = omega * initial + beta * h + (positive if e >= 0 else negative) * e**2
        return loss, h

    fit = minimize(
        lambda p: evaluate(p)[0],
        [0.7, 0.25, 0.1, 0.02],
        method="SLSQP",
        bounds=[(1e-9, None), (0.0, 1.0), (0.0, 2.0), (0.0, 2.0)],
        constraints=[{"type": "ineq", "fun": lambda p: 1.0 - 1e-10 - p[1] - (p[2] + p[3]) / 2}],
        tol=1e-12,
    )
    if not fit.success:
        raise ValueError(fit.message)
    loss, h = evaluate(fit.x)
    old = np.array([2.7327450155572833e-5 / initial, 0.2648881724874611, 0.0, 0.0])
    step = np.array([0.0, 0.0, 1e-6, 0.0])
    if evaluate(old + step)[0] >= evaluate(old)[0] or evaluate(fit.x + step)[0] < loss - 1e-11:
        raise ValueError("GJR positive shock slope check failed")
    np.testing.assert_allclose(-loss, 89.5011802648649, rtol=0, atol=1e-9)
    np.testing.assert_allclose(h, 5.069066681934672e-5, rtol=0, atol=1e-10)


def _fit(y: np.ndarray, exponential: bool, student: bool) -> dict[str, object]:
    model = EGARCH(p=1, o=1, q=1) if exponential else GARCH()
    distribution = StudentsT() if student else Normal()
    bounds = np.tile([1e-50, 1e50], (len(y), 1))

    def evaluate(p: np.ndarray) -> tuple[float, np.ndarray]:
        omega, alpha, beta, gamma, mean, nu = p
        errors = y - mean
        variance = np.empty_like(y)
        # Set h[0] to the unconditional sample variance for every trial.
        if exponential:
            normal_abs = np.sqrt(2 / np.pi)
            if student:
                log_ratio = gammaln((nu + 1) / 2) - gammaln(nu / 2)
                abs_mean = 2 * np.sqrt((nu - 2) / np.pi) * np.exp(log_ratio) / (nu - 1)
                omega += alpha * (normal_abs - abs_mean)
            backcast = (np.log(y.var()) - omega) / beta
            coefficients = [omega, alpha, gamma, beta]
        else:
            backcast = (y.var() - omega) / (alpha + beta)
            coefficients = [omega, alpha, beta]
        model.compute_variance(np.array(coefficients), errors, variance, backcast, bounds)
        loss = -distribution.loglikelihood([nu] if student else [], errors, variance)
        return loss, variance

    result = minimize(
        lambda p: evaluate(p)[0],
        [0.1, 0.2, 0.7, -0.1 if exponential else 0.0, 0.0, 6.0],
        method="SLSQP",
        bounds=[
            (-10, 10) if exponential else (1e-6, 10),
            (-5, 5) if exponential else (1e-6, 1.0),
            (1e-6, 0.999999),
            (-5, 5) if exponential else (0.0, 0.0),
            (-3, 3),
            (2.001, 500) if student else (6.0, 6.0),
        ],
        constraints=[] if exponential else [{"type": "ineq", "fun": lambda p: 1.0 - p[1] - p[2]}],
        tol=1e-11,
    )
    if not result.success:
        raise ValueError(result.message)
    loss, variance = evaluate(result.x)
    return {
        "spec": {
            "model": "egarch" if exponential else "garch",
            "distribution": "student_t" if student else "normal",
            "mean": "constant",
        },
        "coefficients": result.x.tolist(),
        "log_likelihood": -loss,
        "variance": variance[[0, 1, 2, -1]].tolist(),
    }


if __name__ == "__main__":
    _gjr_boundary()
    path = Path(__file__)
    data = _observations()
    cases = [{"y": data.tolist(), "fits": [_fit(data, e, t) for e in [False, True] for t in [False, True]]}]
    meta = {
        "suite_id": "econ_volatility",
        "description": "Conditional GARCH and EGARCH with estimated mean on fixed synthetic returns",
        "reference_source": {"name": "arch", "version": arch.__version__},
        "generated": {
            "at": "2026-12-14",
            "by": path.name,
            "command": "uv run --no-project --script finstack-quant/econ/tests/golden/volatility.py",
        },
        "status": "provisional",
        "schema_version": 1,
        "extra": {
            "source": "https://arch.readthedocs.io/en/stable/univariate/univariate_volatility_modeling.html",
            "numpy": np.__version__,
            "scipy": scipy.__version__,
            "generator_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "sorted_cases_sha256": hashlib.sha256(json.dumps(cases, sort_keys=True).encode()).hexdigest(),
            "tolerance": "1e-6 absolute likelihood, 1e-4 relative plus absolute for coefficients and variance",
        },
    }
    path.with_suffix(".json").write_text(json.dumps({"meta": meta, "cases": cases}, indent=2, allow_nan=False) + "\n")
