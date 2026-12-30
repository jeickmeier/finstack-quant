"""Fit least squares with an external, labeled sampling covariance.

>>> from finstack_quant import econ
>>> spec = {"x": [[], []], "y": [0.0, 2.0], "names": [], "intercept": True}
>>> fit = econ.custom_covariance(spec, lambda c: {"names": c["names"], "matrix": [[0.5]]})
>>> fit["context"]["residual_df"]
1
"""

from __future__ import annotations

from collections.abc import Callable

from finstack_quant._wire.econ import (
    CovarianceInput,
    CovarianceOutput,
    CustomCovarianceFit,
    CustomCovarianceSpec,
)

def custom_covariance(
    spec: CustomCovarianceSpec,
    estimator: Callable[[CovarianceInput], CovarianceOutput],
) -> CustomCovarianceFit:
    """Estimate least squares and validate a fit-local covariance estimator.

    Parameters
    ----------
    spec : CustomCovarianceSpec
        Supply complete predictor rows x in name order, outcomes y and an intercept
        flag. Use more observations than fitted terms. Omit the constant from x and
        names. For an intercept alone, supply an empty x row per outcome. Positive inverse variance
        weights default to one. Each optional groups dimension contains one nonblank
        string identifier per row so large integer labels retain all digits.
    estimator : callable
        A synchronous function called once on a copy of the fitted context. It
        receives names, n_obs, rank, residual_df, groups, weights, and observation-by-coefficient
        scores and absolute resolution bounds in score_bounds. Influence rows already include
        weights and the inverse normal matrix. Return a dict with the same names
        in order (intercept first if fitted) and a finite symmetric positive semidefinite
        rank-by-rank matrix in product coefficient units. Callback exceptions propagate unchanged.

    Returns
    -------
    CustomCovarianceFit
        Coefficients, raw residuals, callback inputs, named covariance estimate and
        standard errors in coefficient units. No additional correction is applied.

    Raises
    ------
    TypeError
        The specification is not a dict, the estimator is noncallable or asynchronous,
        or its result is not a dict.
    ValueError
        Names, groups, weights or dimensions are invalid, the design lacks rank or
        the covariance fails label, finiteness, symmetry or definiteness checks.
    RuntimeError
        Fitted influences or matrix diagnostics exceed numerical precision.

    Sources
    -------
    - White (1980). A Heteroskedasticity-Consistent Covariance Matrix Estimator and a Direct Test
      for Heteroskedasticity.
      https://doi.org/10.2307/1912934

    docs/REFERENCES.md#econ-linear

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"x": [[], []], "y": [0.0, 2.0], "names": [], "intercept": True}
    >>> fit = econ.custom_covariance(spec, lambda c: {"names": c["names"], "matrix": [[0.5]]})
    >>> fit["estimate"]
    {'names': ['intercept'], 'matrix': [[0.5]]}
    """
    ...
