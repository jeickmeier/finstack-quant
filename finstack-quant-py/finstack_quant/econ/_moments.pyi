"""Estimate a smooth moment model with a deterministic batch callback.

>>> from finstack_quant import econ
>>> rows = [[1.0], [2.0], [6.0]]
>>> spec = {"observed": rows, "parameters": ["mu"], "moments": ["mean"], "initial": [2.0], "weighting": "identity"}
>>> econ.nonlinear_gmm(spec, lambda p: [p, p, p])["nobs"]
3
"""

from __future__ import annotations

from collections.abc import Callable

from finstack_quant._wire.econ import MomentFit, MomentSpec, SmmSpec
from finstack_quant.core.math.stats import MatrixInput

def nonlinear_gmm(spec: MomentSpec, model: Callable[[list[float]], MatrixInput]) -> MomentFit:
    """Fit smooth generalized moments by minimizing the weighted squared mean discrepancy.

    Parameters
    ----------
    spec : MomentSpec
        Supply finite observed rows in chronological order, unique moment and parameter names,
        and initial coefficients strictly inside any supplied bounds in parameter order. Choose
        weighting 'identity', 'supplied', 'optimal' with a consistent initial pilot, 'two_step',
        'iterated' or 'cue'. Only 'supplied' takes a weight matrix, which must be symmetric
        positive definite and square in moment order. By default scores are uncentered and Bartlett
        bandwidth is zero. For n observations, p parameters and q moments require 1 <= p <= 32, p <=
        q <= 128, n > p and nonnegative Bartlett bandwidth below n.
    model : callable
        Synchronous deterministic function of a fresh list of structural coefficients. Return one
        finite implied row per observation, in observed column order and units, up to one million cells. Rust
        subtracts implied from observed. To supply contributions directly, set observed to an n by q
        matrix of zeros and return the negated contributions. Callback exceptions propagate
        unchanged.

    Returns
    -------
    MomentFit
        Structural coefficients, derivatives, sandwich covariance, criterion, weight
        diagnostics and, for efficient overidentified fits, Hansen J and Andrews–Lu criteria.

    Raises
    ------
    TypeError
        The specification has the wrong type or the callback is asynchronous, noncallable
        or returns nonnumeric rows.
    ValueError
        Labels, bounds, dimensions, weights or data are invalid or the derivative is singular.
    RuntimeError
        Optimization fails to converge or the numerical result exceeds finite precision.

    Sources
    -------
    - Hansen (1982). Large Sample Properties of Generalized Method of Moments Estimators.
      https://larspeterhansen.org/wp-content/uploads/2016/11/Hansen-econometrica-GMM.pdf
    - Hansen, Heaton and Yaron (1996). Finite-Sample Properties of Some Alternative GMM
      Estimators.
      https://doi.org/10.1080/07350015.1996.10524656

    docs/REFERENCES.md#econ-gmm

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "parameters": ["mu"],
    ...     "moments": ["mean"],
    ...     "initial": [2.0],
    ...     "observed": [[1.0], [2.0], [6.0]],
    ...     "weighting": "identity",
    ... }
    >>> fit = econ.nonlinear_gmm(spec, lambda p: [p, p, p])
    >>> abs(fit["coefficients"][0] - 3.0) < 1e-7
    True
    """
    ...

def smm(spec: SmmSpec, simulator: Callable[[list[float], list[float]], MatrixInput]) -> MomentFit:
    """Fit simulated moments with the same innovation path at every parameter evaluation.

    Parameters
    ----------
    spec : SmmSpec
        Nested model as in nonlinear_gmm with 'identity' or 'two_step' weighting. Supply
        positive simulation_length after burn_in, a nonnegative count of discarded leading
        periods. Provide either an unsigned 32-bit seed for standard normal draws or a
        finite innovations vector of exactly burn_in + simulation_length entries. Omit the
        unused source. SMM centers scores regardless of the nested center setting.
    simulator : callable
        Synchronous deterministic function receiving fresh lists of structural parameters
        and innovations as two positional arguments. Return one finite simulated row per
        innovation including burn-in, in moment order, up to one million cells. Callback
        exceptions propagate unchanged.

    Returns
    -------
    MomentFit
        Coefficients, mean discrepancies, weight diagnostics, retained length ratio and
        centered sandwich inflated by 1 + n / simulation_length. This adjustment assumes
        independent observed and simulated paths from the same stationary process.

    Raises
    ------
    TypeError
        The specification has the wrong type or the callback is asynchronous, noncallable
        or returns nonnumeric rows.
    ValueError
        Data, path length, weighting, callback shape or parameter identification is invalid.
    RuntimeError
        Optimization fails to converge or a numerical result exceeds finite precision.

    Sources
    -------
    - Duffie and Singleton (1993). Simulated Moments Estimation of Markov Models of Asset Prices.
      https://doi.org/10.2307/2951768

    docs/REFERENCES.md#econ-gmm

    Examples
    --------
    >>> from finstack_quant import econ
    >>> model = {
    ...     "parameters": ["mu"],
    ...     "moments": ["mean"],
    ...     "initial": [2.0],
    ...     "observed": [[1.0], [2.0], [6.0]],
    ...     "weighting": "identity",
    ... }
    >>> spec = {"model": model, "simulation_length": 3, "burn_in": 0, "innovations": [0.0, 0.0, 0.0]}
    >>> fit = econ.smm(spec, lambda p, innovations: [p for _ in innovations])
    >>> fit["simulation_multiplier"]
    2.0
    """
    ...
