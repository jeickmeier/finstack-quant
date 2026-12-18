"""Python declarations for the risk.rs risk and volatility estimators."""

from __future__ import annotations

from finstack_quant._wire.econ import (
    ArchLmSpec,
    ArchLmTest,
    DistributionFit,
    DistributionSpec,
    GarchFit,
    GarchSpec,
    MarkovFit,
    RiskBacktest,
    RiskReplay,
    RiskReplaySpec,
    RiskSpec,
    VolatilityForecast,
    VolatilitySpec,
)
from finstack_quant.core.math.stats import SeriesInput

def arch_lm(residuals: SeriesInput, spec: ArchLmSpec) -> ArchLmTest:
    """Test for conditional variance dependence using Engle's ARCH Lagrange multiplier test.

    Parameters
    ----------
    residuals : SeriesInput
        Finite chronological residuals from the mean model, consecutive and equally spaced in
        common units.
    spec : ArchLmSpec
        Set lags to the positive number of previous squared residuals in the auxiliary regression
        and fit_df to the nonnegative count of estimated mean-model parameters, default zero.

    Returns
    -------
    ArchLmTest
        Effective count after lagging, auxiliary R-squared, LM statistic and chi-squared tail
        probability under no ARCH effects.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Residuals are masked, nonfinite or insufficient, squared residuals lack variation or the
        regression loses rank.
    RuntimeError
        The squared residual regression fails numerically.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [-1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9]
    >>> econ.arch_lm(y, {"lags": 2})["n_obs"]
    22
    """
    ...

def distribution_fit(y: SeriesInput, spec: DistributionSpec) -> DistributionFit:
    """Fit a return distribution by likelihood and test its fit with a parametric bootstrap.

    Parameters
    ----------
    y : SeriesInput
        At least four finite nonconstant, independent observations in common units, such as
        standardized innovations.
    spec : DistributionSpec
        Set family to 'normal' or 'student_t'. Supply an unsigned 32-bit seed and at least two
        replications, default 999. Every simulated sample is refitted.

    Returns
    -------
    DistributionFit
        Location, scale, likelihood, AIC, BIC, Kolmogorov–Smirnov and Anderson–Darling statistics
        and bootstrap probabilities. Student-t scale differs from standard deviation. Its fitted
        degrees of freedom lie in [2.01, 200].

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Data are masked, nonfinite, constant or too short, or the family or draw settings are
        invalid.
    RuntimeError
        Estimation fails on an original or resampled series or a tail cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [-1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9]
    >>> fit = econ.distribution_fit(y, {"family": "normal", "seed": 42, "replications": 19})
    >>> fit["n_obs"]
    24
    >>> # Population standard deviation of the 24 observations.
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["scale"], 6.589132466923599, atol=1e-10, rtol=0)
    """
    ...

def markov_switching(y: SeriesInput) -> MarkovFit:
    """Fit two Gaussian regimes with switching means and variances.

    Parameters
    ----------
    y : SeriesInput
        At least eight finite, nonconstant observations at consecutive periods, oldest first.
        Fit each historical window separately and use the last filtered probability at each
        decision. Earlier filtered rows still depend on full-window parameter estimates.

    Returns
    -------
    MarkovFit
        Regime means and variances ordered by increasing variance, transition probabilities,
        durations in observation periods, log likelihood and filtered and smoothed probabilities.
        Smoothed probabilities use future observations.

    Raises
    ------
    TypeError
        The observation series or an element has an incompatible type.
    ValueError
        The sample is masked, nonfinite, constant or too short to identify two regimes.
    RuntimeError
        Optimization fails to identify distinct regimes or the likelihood cannot be evaluated.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [-1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9]
    >>> fit = econ.markov_switching(y)
    >>> len(fit["filtered"])
    24
    >>> # Independent R nlminb fit. Compare variance scales at relative BFGS precision.
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["variances"], [0.6572853757508179, 81.72875058161345], atol=0, rtol=1e-5)
    >>> np.testing.assert_allclose(fit["log_likelihood"], -67.3758373814237, atol=1e-9, rtol=0)
    """
    ...

def garch(y: SeriesInput, spec: GarchSpec) -> GarchFit:
    """Estimate conditional return volatility by constrained maximum likelihood.

    Parameters
    ----------
    y : SeriesInput
        From twelve to one million finite nonconstant returns or innovations at consecutive
        periods, oldest first. Use consistent units, such as daily decimal returns. Zero-mean
        GARCH requires variation in the absolute sizes of the shocks.
    spec : GarchSpec
        Set model to 'garch' for GARCH(1,1), 'gjr_garch' for leverage effects or 'egarch'
        for asymmetric EGARCH(1,1,1), distribution
        to 'normal' or standardized 'student_t', and mean to 'zero' or 'constant'. Defaults are
        'garch', 'normal' and 'zero'.

    Returns
    -------
    GarchFit
        Conditional parameters, persistence, standardized residuals, variances in squared input
        units, next variance, likelihood and iteration count. Standard errors are None when
        curvature is insufficient or a fitted constraint is active.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Data are masked, nonfinite, constant or outside the sample size limits, the model settings
        are invalid, or every shock has the same absolute size under zero-mean GARCH.
    RuntimeError
        The optimizer cannot certify a feasible optimum or the fitted moments exceed finite range.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0]
    >>> y += [0.4, -0.3, 0.3, -0.2, 0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0]
    >>> y += [0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3]
    >>> fit = econ.garch(y, {})
    >>> len(fit["variance"])
    32
    >>> # Boundary likelihood optimum at beta zero, allowing for iterative optimization.
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["next_variance"], 0.439415032889543, atol=1e-6, rtol=0)
    """
    ...

def volatility_forecast(fit: GarchFit, spec: VolatilitySpec) -> VolatilityForecast:
    """Forecast conditional variance and volatility for successive future periods.

    Parameters
    ----------
    fit : GarchFit
        Complete result from garch with model coefficients, residual history and terminal variance
        in the original return units.
    spec : VolatilitySpec
        Set a positive horizon in periods, an unsigned 32-bit seed and at least two simulations,
        default 999. GARCH and GJR-GARCH use analytic recursion. EGARCH simulates beyond the first period when
        the required moments exist.

    Returns
    -------
    VolatilityForecast
        Expected variance per future period and its square root in unannualized return units, with
        the number of simulation paths. Analytic forecasts report zero paths.

    Raises
    ------
    TypeError
        The saved fit or forecast specification is not a dictionary.
    ValueError
        The supplied fit is inconsistent, the horizon or simulation count is invalid or a requested
        variance moment is undefined.
    RuntimeError
        A simulated or analytic variance cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> import json
    >>> fit = json.loads(econ.schema.get("garch_fit.schema.json"))["examples"][0]
    >>> forecast = econ.volatility_forecast(fit, {"horizon": 2, "seed": 42})
    >>> len(forecast["volatility"]), forecast["paths"]
    (2, 0)
    """
    ...

def risk_backtest(actual: SeriesInput, var: SeriesInput, es: SeriesInput | None, spec: RiskSpec) -> RiskBacktest:
    """Backtest aligned lower-tail value at risk and expected shortfall forecasts.

    Parameters
    ----------
    actual : SeriesInput
        Finite decimal returns or signed P&L in one currency for consecutive, nonoverlapping
        periods, oldest first.
    var : SeriesInput
        One signed lower quantile per realization, frozen before the corresponding period. Losses
        have negative signs. A breach requires actual strictly below var.
    es : SeriesInput or None
        Aligned signed lower-tail means at or below each quantile in the same units. Pass None for
        a VaR-only analysis.
    spec : RiskSpec
        Set confidence in (0.5, 1), for example 0.99 for a 1% tail. Bartlett bandwidth for joint
        calibration must be nonnegative and below the sample size, default zero.

    Returns
    -------
    RiskBacktest
        Observed and expected breaches, ties, transition counts, exceedance severity, Kupiec and
        Christoffersen tests and joint tail calibration. Unavailable tests have absent statistics
        with an explanation.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Inputs are masked, nonfinite or misaligned, expected shortfall exceeds VaR or confidence or
        lag settings are invalid.
    RuntimeError
        Likelihood ratios, tail moments or calibration inference fail numerically.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> actual = [-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06]
    >>> result = econ.risk_backtest(actual, [-0.03] * 8, [-0.05] * 8, {"confidence": 0.95})
    >>> result["breaches"]
    3
    """
    ...

def risk_replay(actual: SeriesInput, spec: RiskReplaySpec) -> RiskReplay:
    """Replay one-period tail forecasts over dated training windows or archived forecasts.

    Parameters
    ----------
    actual : SeriesInput
        Signed decimal returns or P&L in one currency at consecutive periods, oldest first,
        including training observations.
    spec : RiskReplaySpec
        Supply aligned integer periods, confidence in (0.5, 1), window size and model. Choose
        'historical', {'garch': GarchSpec} or {'external': forecasts}. External forecasts require
        issued before period and signed var with optional es consistently supplied. Set expanding
        to grow training windows (default False, fixed for external forecasts). Bartlett bandwidth
        defaults to zero.

    Returns
    -------
    RiskReplay
        Chronological forecasts, issue periods, outcomes, training boundaries, failures and a
        risk_backtest result on matched dates. A forecast's breached flag is true for a
        realization strictly below VaR, false for ties or higher outcomes and None for
        failed forecasts. With no successful forecasts the backtest is None.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Data are masked or nonfinite, period codes are not consecutive, a forecast uses future
        information or the model or window is invalid.
    RuntimeError
        A risk score or aggregate calculation exceeds finite precision.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> actual = [-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06]
    >>> settings = {"periods": list(range(1, 9)), "confidence": 0.95, "window": 4, "model": "historical"}
    >>> replay = econ.risk_replay(actual, settings)
    >>> len(replay["forecasts"]), replay["failed"]
    (4, 0)
    """
    ...
