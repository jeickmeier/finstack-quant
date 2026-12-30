"""Check Quant's matched Stage 10.7 prior against the R targets in latent_extended.md."""

from __future__ import annotations

from math import isclose
from typing import TYPE_CHECKING

from finstack_quant import econ

if TYPE_CHECKING:
    from finstack_quant._wire.econ import BayesianVarSampler, BayesianVarSpec


def _check(actual: list[float], expected: list[float], tolerance: float) -> None:
    for index, (value, reference) in enumerate(zip(actual, expected, strict=True)):
        if not isclose(value, reference, abs_tol=tolerance, rel_tol=0):
            raise AssertionError(f"entry {index} expected {reference} ± {tolerance}, got {value}")


def _check_sampler(sampler: BayesianVarSampler, burn_in: int, thin: int) -> None:
    spec: BayesianVarSpec = {
        "model": {"names": ["a", "b"], "lags": 1, "intercept": True, "horizon": 2},
        "x": [2, 1, 1, 3, 3, 4, -1, 1, 1, -2, -1, 0, 2, -1, 0, 3, 2, 1, -1, 2, -2, 1, 2, 2],
        "prior": {
            "normal_inverse_wishart": {
                "mean": [0, 0, 0, 0, 0, 0],
                "term_covariance": [100, 0, 0, 0, 100, 0, 0, 0, 100],
                "scale": [2.3510204081632655, 0, 0, 3.0864942528735626],
                "df": 4,
            }
        },
        "sampler": sampler,
        "seed": 314,
        "draws": 32768,
        "burn_in": burn_in,
        "thin": thin,
    }
    unrestricted = econ.bayesian_var({**spec, "stable_only": False})
    # Analytic, unrestricted posterior in equation-major order.
    posterior = unrestricted["posterior"]
    if posterior is None:
        raise AssertionError("Expected unrestricted conjugate posterior moments")
    coefficients = [
        0.5218537599663895,
        -0.36727499562317545,
        0.18908000588531568,
        0.8197786821516309,
        0.48258230302325567,
        0.15990329933623149,
    ]
    covariance = [2.062273983666841, 0.6714985110995814, 0.6714985110995814, 2.3164657045440875]
    _check(posterior["coefficients"], coefficients, 2e-12)
    _check(posterior["covariance"], covariance, 2e-12)
    _check(unrestricted["coefficients"]["mean"], coefficients, 0.025)
    _check(unrestricted["covariance"]["mean"], covariance, 0.075)
    # Predictive summaries use stable draws in horizon-major order.
    stable = econ.bayesian_var({**spec, "stable_only": True})
    predictive = stable["predictive"]
    _check(predictive["mean"], [0.17782474308786167, 2.094462868287454, 0.93868505308324945, 1.312230016361794], 0.08)
    _check(
        predictive["p10"], [-1.7471854624759615, 0.04421434680563722, -1.1087721894253226, -1.0867178469119125], 0.14
    )
    _check(predictive["p90"], [2.110830189862458, 4.145341483655137, 3.007058200253075, 3.728445912258332], 0.14)


if __name__ == "__main__":
    _check_sampler("direct", 0, 1)
    _check_sampler("gibbs", 200, 3)
