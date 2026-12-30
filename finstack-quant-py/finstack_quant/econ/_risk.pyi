"""Estimate conditional volatility and evaluate signed lower-tail forecasts.

>>> from finstack_quant import econ
>>> actual = [-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06]
>>> econ.risk_backtest(actual, [-0.03] * 8, None, {"confidence": 0.95})["breaches"]
3
"""

from __future__ import annotations

from finstack_quant.econ._results import GarchFit, RiskReplay
from finstack_quant._wire.econ import (
    ArchLmSpec,
    ArchLmTest,
    DistributionFit,
    DistributionSpec,
    GarchSpec,
    RiskBacktest,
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
        The row count after lagging must exceed both lags + 1 and fit_df.

    Returns
    -------
    ArchLmTest
        Effective count after lagging, auxiliary R-squared, LM statistic (effective count less
        fit_df, multiplied by R-squared) and upper-tail chi-squared probability with lags
        degrees of freedom under no ARCH effects.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a serializable dictionary.
    ValueError
        Residuals are masked, nonfinite or insufficient, squared residuals lack variation or the
        regression loses rank.
    RuntimeError
        The squared residual regression fails numerically.

    Sources
    -------
    - Engle (1982). Autoregressive Conditional Heteroscedasticity with Estimates of the Variance
      of United Kingdom Inflation.
      https://doi.org/10.2307/1912773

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
        replications, default 999. Every simulated sample is refitted. Sample size times replications
        may not exceed 100 million for normal or 5 million for Student-t.

    Returns
    -------
    DistributionFit
        Location, scale, likelihood, AIC, BIC, Kolmogorov–Smirnov and Anderson–Darling statistics
        and bootstrap probabilities. Student-t scale differs from standard deviation. Its fitted
        degrees of freedom lie in [2.01, 200].

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a serializable dictionary.
    ValueError
        Data are masked, nonfinite, constant or too short, or the family or draw settings are
        invalid.
    RuntimeError
        Estimation fails on an original or resampled series or a tail cannot be represented.

    Sources
    -------
    - Anderson and Darling (1952). Asymptotic Theory of Certain “Goodness of Fit” Criteria Based
      on Stochastic Processes.
      https://doi.org/10.1214/aoms/1177729437

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [-1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9]
    >>> fit = econ.distribution_fit(y, {"family": "normal", "seed": 42, "replications": 19})
    >>> fit["n_obs"], fit["scale"] > 0
    (24, True)
    """
    ...

def garch(y: SeriesInput, spec: GarchSpec) -> GarchFit:
    """Estimate conditional return volatility by constrained maximum likelihood.

    Parameters
    ----------
    y : SeriesInput
        From twelve to one million finite nonconstant returns or innovations at consecutive
        periods, oldest first. Use consistent units, such as daily decimal returns. With zero
        mean, GARCH and GJR-GARCH require varying absolute shock sizes. GJR-GARCH also
        requires both signs before the final observation for a zero mean.
    spec : GarchSpec
        Set model to 'garch' for GARCH(1,1), 'gjr_garch' for leverage effects or 'egarch'
        for asymmetric EGARCH(1,1,1). Set distribution to 'normal' or standardized 'student_t'
        with fitted degrees of freedom in (2, 500], and mean to 'zero' or 'constant'. Defaults are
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
        The input data have an incompatible type or the specification is not a serializable dictionary.
    ValueError
        Data are masked, nonfinite, constant or outside the sample size limits, the model settings
        are invalid, or shock sizes or signs cannot identify the requested dynamics.
    RuntimeError
        The optimizer cannot certify a feasible optimum or the fitted moments exceed finite range.

    Sources
    -------
    - Bollerslev (1986). Generalized autoregressive conditional heteroskedasticity.
      https://doi.org/10.1016/0304-4076(86)90063-1
    - Glosten, Jagannathan and Runkle (1993). On the Relation between the Expected Value and the
      Volatility of the Nominal Excess Return on Stocks.
      https://doi.org/10.1111/j.1540-6261.1993.tb05128.x
    - Nelson (1991). Conditional Heteroskedasticity in Asset Returns: A New Approach.
      https://doi.org/10.2307/2938260

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0]
    >>> y += [0.4, -0.3, 0.3, -0.2, 0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0]
    >>> y += [0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3]
    >>> fit = econ.garch(y, {})
    >>> len(fit.variance), fit.next_variance > 0
    (32, True)
    """
    ...

def volatility_forecast(fit: GarchFit, spec: VolatilitySpec) -> VolatilityForecast:
    """Forecast conditional variance and volatility for successive future periods.

    Parameters
    ----------
    fit : GarchFit
        Complete result from garch through the forecast origin, including coefficients,
        standardized residuals and terminal variance in squared return units.
    spec : VolatilitySpec
        Set a positive horizon in periods, an unsigned 32-bit seed (zero is valid) and at least two
        simulations, default 999. The minimum applies even when the forecast is analytic. GARCH and
        GJR-GARCH use analytic recursion. EGARCH simulates beyond the first period when the required
        moments exist. For Student-t EGARCH, multi-step forecasts require alpha + abs(gamma)
        at most zero. Horizon times simulated paths may not exceed 100 million.

    Returns
    -------
    VolatilityForecast
        Expected variance per future period and its square root in unannualized return units, with
        the number of simulation paths. Analytic forecasts report zero paths.

    Raises
    ------
    TypeError
        Expected a GarchFit and a forecast specification dictionary.
    ValueError
        The supplied fit is inconsistent, the horizon or simulation count is invalid or a requested
        variance moment is undefined.
    RuntimeError
        A simulated or analytic variance cannot be represented.

    Sources
    -------
    - Bollerslev (1986). Generalized autoregressive conditional heteroskedasticity.
      https://doi.org/10.1016/0304-4076(86)90063-1
    - Nelson (1991). Conditional Heteroskedasticity in Asset Returns: A New Approach.
      https://doi.org/10.2307/2938260

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> import json
    >>> record = json.loads(econ.schema.get("garch_fit.schema.json"))["examples"][0]
    >>> fit = econ.GarchFit.from_json(json.dumps(record))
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
        The input data have an incompatible type or the specification is not a serializable dictionary.
    ValueError
        Inputs are masked, nonfinite or misaligned, expected shortfall exceeds VaR or confidence or
        lag settings are invalid.
    RuntimeError
        Likelihood ratios, tail moments or calibration inference fail numerically.

    Sources
    -------
    - Kupiec (1995). Techniques for Verifying the Accuracy of Risk Measurement Models.
      https://doi.org/10.3905/jod.1995.407942
    - Christoffersen (1998). Evaluating Interval Forecasts.
      https://doi.org/10.2307/2527341
    - Nolde and Ziegel (2017). Elicitability and backtesting: Perspectives for banking
      regulation.
      https://doi.org/10.1214/17-AOAS1041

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
        Supply aligned integer periods and confidence in (0.5, 1). The first target is
        periods[window]. Choose 'historical' with at least one training row, {'garch': GarchSpec}
        with at least twelve or {'external': forecasts} with zero or more warm-up rows. Leave
        at least one target. Set expanding to grow the window (default False, required False for
        external forecasts). External targets must be unique with issued before period, signed var
        and es at or below var for all forecasts or none. Missing targets count as failures.
        Bartlett bandwidth defaults to zero and must be below the scheduled target count.

    Returns
    -------
    RiskReplay
        Chronological forecasts, issue periods, outcomes, training boundaries, failures and a
        risk_backtest result on matched dates. A forecast's breached flag is true for a
        realization strictly below VaR, false for ties or higher outcomes and None for
        failed forecasts. Transitions never bridge failed dates. With no successful forecasts
        the backtest is None.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a serializable dictionary.
    ValueError
        Data are masked or nonfinite, period codes are not consecutive, a forecast uses future
        information or the model or window is invalid.
    RuntimeError
        A risk score or aggregate calculation exceeds finite precision.

    Sources
    -------
    - Christoffersen (1998). Evaluating Interval Forecasts.
      https://doi.org/10.2307/2527341
    - Bollerslev (1986). Generalized autoregressive conditional heteroskedasticity.
      https://doi.org/10.1016/0304-4076(86)90063-1

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> actual = [-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06]
    >>> settings = {"periods": list(range(1, 9)), "confidence": 0.95, "window": 4, "model": "historical"}
    >>> replay = econ.risk_replay(actual, settings)
    >>> len(replay.forecasts), replay.failed
    (4, 0)
    """
    ...
