"""Diagnose persistence in levels and compare performance on paired returns.

>>> from finstack_quant import econ
>>> fit = econ.mean_reversion([4, 6, 7, 7.5, 7.75])
>>> fit["half_life"] is not None
True
"""

from __future__ import annotations

from collections.abc import Callable

from finstack_quant._wire.econ import (
    AdfSpec,
    AdfTest,
    HurstFit,
    MeanReversion,
    MetricSpec,
    MetricTest,
    SharpeSpec,
    SharpeTest,
)
from finstack_quant.core.math.stats import SeriesInput

def adf(y: SeriesInput, spec: AdfSpec) -> AdfTest:
    """Test the unit-root null with a fixed-order augmented Dickey–Fuller regression.

    Parameters
    ----------
    y : SeriesInput
        Finite, equally spaced levels in chronological order with no missing periods.
        The null distribution applies to a single observed series. Residuals from
        an estimated cointegrating regression require a different test.
    spec : AdfSpec
        Set lags to the nonnegative count of lagged differences, using zero for
        the ordinary Dickey–Fuller test. Choose regression "none" for no deterministic
        terms, "constant" for an intercept or "trend" for an intercept and linear trend.
        Allow more observations after differencing and lagging than fitted coefficients.

    Returns
    -------
    AdfTest
        Effective observation count, lag order, regression, test statistic,
        asymptotic MacKinnon p-value and finite-sample 1%, 5% and 10% critical values.
        A statistic below the chosen critical value rejects a unit root. With "trend",
        the alternative allows a level that moves along a deterministic trend.
        Critical values extrapolate when fewer than 20 regression rows remain.

    Raises
    ------
    TypeError
        The levels have an incompatible type or the specification is not a dictionary.
    ValueError
        Observations are masked or nonfinite, the specification is invalid, the
        sample is too short or the regression cannot identify the statistic.
    RuntimeError
        The lagged-level regression or the MacKinnon probability calculation fails.

    Sources
    -------
    - Dickey and Fuller (1979). Distribution of the Estimators for Autoregressive Time Series
      with a Unit Root.
      https://doi.org/10.1080/01621459.1979.10482531
    - MacKinnon (1994). Approximate Asymptotic Distribution Functions for Unit-Root and
      Cointegration Tests.
      https://www.jstor.org/stable/1391481
    - MacKinnon (2010). Critical Values for Cointegration Tests.
      https://www.econ.queensu.ca/sites/econ.queensu.ca/files/wpaper/qed_wp_1227.pdf

    docs/REFERENCES.md#econ-adf

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> test = econ.adf(spread, {"lags": 1, "regression": "constant"})
    >>> # OLS t statistic for the lagged level, with an intercept and one lagged difference.
    >>> import numpy as np
    >>> np.testing.assert_allclose(test["statistic"], -1.899661375, atol=1e-8, rtol=0)
    >>> test["statistic"] < test["critical_5pct"]
    False
    """
    ...

def hurst(y: SeriesInput, max_lag: int) -> HurstFit:
    """Estimate the Hurst exponent from the dispersion of lagged level differences.

    Parameters
    ----------
    y : SeriesInput
        At least four finite, equally spaced levels in chronological order with no gaps.
    max_lag : int
        Last lag in observation periods, from two through the sample length minus two.
        All integer lags starting at one enter the fit, each using the full set
        of overlapping differences available at that lag.

    Returns
    -------
    HurstFit
        Sample size, maximum lag, population standard deviations of the overlapping
        differences in lag order and slope of log standard deviation on log lag.
        Under fractional Brownian scaling, a slope below 0.5 suggests antipersistent
        increments. The estimate can fall outside (0, 1). Use adf to test for a unit root.

    Raises
    ------
    TypeError
        The levels have an incompatible type or the lag is a Boolean or noninteger.
    ValueError
        Observations are masked or nonfinite, the lag range is invalid or differences
        at a requested lag have zero dispersion.
    OverflowError
        The lag is negative or too large for the platform's unsigned index type.
    RuntimeError
        A dispersion estimate or regression result cannot be represented.

    Sources
    -------
    - Di Sciorio, Molero González and Trinidad-Segovia (2026). Identifying market dynamics
      through the Hurst exponent.
      https://doi.org/10.3934/DSFE.2026004

    docs/REFERENCES.md#econ-hurst

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> # Least-squares slope of the four log increment deviations on log lag.
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.hurst(spread, max_lag=4)["exponent"], 0.4560231769464965, atol=1e-10, rtol=0)
    """
    ...

def mean_reversion(y: SeriesInput) -> MeanReversion:
    """Estimate the equilibrium and half-life of a first-order autoregression.

    Parameters
    ----------
    y : SeriesInput
        At least three finite, equally spaced levels in chronological order with no gaps.

    Returns
    -------
    MeanReversion
        Number of transitions, fitted intercept, lag coefficient phi, equilibrium in
        original units and half-life in observation periods, with one fewer
        transition than input levels. A negative phi alternates
        around equilibrium, so the half-life measures decay in magnitude. Zero phi
        gives zero half-life. Both equilibrium and half_life are None when abs(phi)
        is at least one. A finite estimate alone does not establish stationarity.

    Raises
    ------
    TypeError
        The level series or one of its elements has an incompatible type.
    ValueError
        Levels are masked, nonfinite or too few, or the lagged levels are constant.
    RuntimeError
        The AR fit, implied equilibrium or half-life exceeds finite numerical range.

    Sources
    -------
    - Lee, Park and Zachariadis (2023). Non-linearities in international prices.
      https://doi.org/10.1111/caje.12672

    docs/REFERENCES.md#econ-mean-reversion

    Examples
    --------
    >>> from finstack_quant import econ
    >>> fit = econ.mean_reversion([4, 6, 7, 7.5, 7.75])
    >>> import numpy as np
    >>> np.testing.assert_allclose([fit["equilibrium"], fit["half_life"]], [8.0, 1.0], atol=1e-10, rtol=0)
    """
    ...

def metric_test(
    a: SeriesInput,
    b: SeriesInput | None,
    metric: Callable[[list[float]], float],
    spec: MetricSpec,
) -> MetricTest:
    """Test a scalar metric against a target or compare it across paired series.

    Parameters
    ----------
    a : SeriesInput
        At least two finite, equally spaced observations in chronological order,
        in the units expected by the metric, such as per-period decimal returns.
    b : SeriesInput or None
        A second series aligned by position to exactly the same dates as a.
        Both series use the same circular block draws. Pass None to test a alone.
    metric : callable
        Deterministic function called separately for each series and resample.
        It receives a fresh list of floats and must synchronously return one finite
        real number. Apply any annualization or risk-free adjustment consistently.
        Exceptions propagate unchanged and stop the test at the first failure.
    spec : MetricSpec
        Supply an unsigned 32-bit seed and block_length from one through half the
        sample size, rounded down. A block length of one resamples independent
        rows. Set replications B to at least two (default 999), confidence level in (0, B/(B+1)] (default
        0.95) and null_value in metric units (default zero).

    Returns
    -------
    MetricTest
        Original metric estimates (estimate_b is None for one series), tested
        estimate (a alone or a minus b), null value, bootstrap standard error,
        symmetric confidence bounds and resampling settings. The two-sided p-value
        counts absolute bootstrap deviations from the estimate at least as large
        as its distance from the null, adding one to the count and denominator.
        Inference requires stationary, weakly dependent observations and a metric
        with a valid bootstrap distribution. Check those assumptions for path
        extrema, rare events and ratios with unstable denominators.

    Raises
    ------
    TypeError
        An input has an incompatible type, metric is not callable or its return
        is asynchronous, Boolean, a NumPy array (even zero dimensional),
        or otherwise not a real scalar.
    ValueError
        Observations are masked, nonfinite, too few or mismatched, the settings
        are invalid, a metric result is nonfinite or the bootstrap lacks variation.
    RuntimeError
        The difference, standard error or confidence bounds cannot be represented.

    Sources
    -------
    - Politis and Romano (1992). A Circular Block-Resampling Procedure for Stationary Data.
      https://statistics.stanford.edu/technical-reports/circular-block-resampling-procedure-stationary-data

    docs/REFERENCES.md#econ-metric-test

    Examples
    --------
    >>> from finstack_quant.analytics import volatility
    >>> from finstack_quant import econ
    >>> a = [0.01, -0.01, 0.03, 0.02, 0.01, 0.02]
    >>> b = [0.02, -0.02, 0.01, -0.01, 0.03, 0.00]
    >>> def annual_volatility(monthly):
    ...     return volatility(monthly, 12)
    >>> test = econ.metric_test(a, b, annual_volatility, {"seed": 42, "block_length": 2})
    >>> # Annualized sample deviations from the two monthly series.
    >>> import numpy as np
    >>> np.testing.assert_allclose(test["estimate"], -0.017478768719281678, atol=1e-10, rtol=0)
    >>> single = econ.metric_test(a, None, annual_volatility, {"seed": 42, "block_length": 2, "null_value": 0.05})
    >>> np.testing.assert_allclose(single["estimate"], 0.04732863826479693, atol=1e-10, rtol=0)
    """
    ...

def sharpe_test(a: SeriesInput, b: SeriesInput, spec: SharpeSpec) -> SharpeTest:
    """Test equality of two Sharpe ratios using paired excess returns.

    Parameters
    ----------
    a : SeriesInput
        At least three finite decimal returns above the risk-free return for each
        period. Supply consecutive, equally spaced observations in chronological order.
    b : SeriesInput
        Second series of finite decimal excess returns on the same dates, paired by
        position. Align both series and subtract the risk-free return before calling.
    spec : SharpeSpec
        Supply positive periods_per_year (one for per-period ratios), the largest
        Bartlett HAC lag bandwidth from zero through sample length minus one, and
        confidence level strictly between zero and one. Zero bandwidth allows
        contemporaneous dependence only.

    Returns
    -------
    SharpeTest
        Each mean excess return divided by its sample standard deviation and scaled
        by the square root of periods_per_year, their difference (a minus b), paired
        standard error, two-sided normal p-value and z statistic, confidence bounds,
        sample size and inference settings. Inference assumes jointly stationary,
        weakly dependent returns with finite fourth moments and can overreject in
        small samples. HAC adjusts the standard error only.

    Raises
    ------
    TypeError
        A series has an incompatible type or the specification is not a dictionary.
    ValueError
        Returns are masked, nonfinite, unequal in length or too few, an inference
        setting is invalid, a series is constant or the contrast has zero variance.
    RuntimeError
        A ratio, the HAC standard error or an interval endpoint exceeds finite range.

    Sources
    -------
    - Ledoit and Wolf (2008). Robust performance hypothesis testing with the Sharpe ratio.
      https://doi.org/10.1016/j.jempfin.2008.03.002

    docs/REFERENCES.md#econ-sharpe-test

    Examples
    --------
    >>> from finstack_quant import econ
    >>> a = [0.01, -0.01, 0.03, 0.02, 0.01, 0.02]
    >>> b = [0.02, -0.02, 0.01, -0.01, 0.03, 0.00]
    >>> test = econ.sharpe_test(a, b, {"periods_per_year": 12, "bandwidth": 1, "level": 0.95})
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     [test["difference"], test["p_value"]], [2.454796919141515, 0.0725024892], atol=1e-9, rtol=0
    ... )
    """
    ...
