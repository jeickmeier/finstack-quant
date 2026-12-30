"""Compare trading strategies, test regression stability and study dated signals.

Use one common loss scale across candidates. A positive benchmark-minus-candidate
difference favours the candidate. Include all strategies in the search.

>>> from finstack_quant import econ
>>> losses = [[-0.02], [0.01], [-0.04], [0.03], [-0.05], [-0.01]]
>>> spec = {"names": ["fund"], "seed": 42, "block_length": 2}
>>> econ.reality_check([0.0] * 6, losses, spec)["n_obs"]
6
"""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from collections.abc import Callable
from typing import Literal

from finstack_quant.econ._results import LinearFit, RollingFit, SignalStudy
from finstack_quant._wire.econ import (
    ChowTest,
    CusumTest,
    DeflatedSharpe,
    DeflatedSharpeSpec,
    FamaMacBethFit,
    FamaMacBethSpec,
    ForwardReturns,
    ForwardSpec,
    JointMetricSpec,
    JointMetricTest,
    LinearSpec,
    RollingSpec,
    SelectionSpec,
    SelectionTest,
    SignalSpec,
    WaldSpec,
    WaldTest,
)
from finstack_quant.core.math.stats import MatrixInput, SeriesInput

def joint_metric_test(
    data: MatrixInput, metric: Callable[[list[list[float]]], float | dict[str, float]], spec: JointMetricSpec
) -> JointMetricTest:
    """Test custom statistics of aligned series with a shared circular block bootstrap.

    Parameters
    ----------
    data : MatrixInput
        Finite rows on consecutive dates, oldest first. Columns can include returns, a benchmark
        and factors. Align them by position before calling.
    metric : callable
        Deterministic synchronous function receiving a fresh list of rows for the original
        sample and each draw. Return one finite real scalar or a nonempty dictionary
        of finite scalars with fixed nonblank string keys. Use consistent units on every
        draw. Callback exceptions propagate unchanged.
    spec : JointMetricSpec
        Supply unique column names in order, an unsigned 32-bit seed and block_length from one
        through half the row count. Defaults are 999 replications (minimum two), level 0.95,
        alternative 'two_sided' and adjustment 'romano_wolf'. Alternatives also include 'less' and 'greater'.
        Other corrections follow adjust_p_values. Omit null_values for zero targets or specify each
        output by name, using 'value' for a scalar. For B draws the level must lie in (0, B/(B+1)].

    Returns
    -------
    JointMetricTest
        Estimates, nulls, standard errors, raw and adjusted p-values, pointwise and simultaneous
        bounds, and covariance in alphabetical order of output labels. Open endpoints are None.
        Simultaneous intervals use the maximum standardized error for every adjustment. Choose
        blocks to represent serial dependence and check bootstrap validity for the chosen statistic.

    Raises
    ------
    TypeError
        The matrix or specification has the wrong type, metric is not callable or it returns a
        deferred object, non-string label or nonnumeric value.
    ValueError
        The sample is masked, nonfinite or misaligned, labels are blank or change across
        draws, a statistic is nonfinite or lacks resolvable bootstrap variation, or
        targets or resampling settings are invalid.
    RuntimeError
        The bootstrap covariance or interval calculation exceeds finite precision.

    Sources
    -------
    - Politis and Romano (1992). A Circular Block-Resampling Procedure for Stationary Data.
      https://statistics.stanford.edu/technical-reports/circular-block-resampling-procedure-stationary-data
    - Romano and Wolf (2005). Stepwise Multiple Testing as Formalized Data Snooping.
      https://doi.org/10.1111/j.1468-0262.2005.00615.x

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> data = [[0.01, 0.02], [0.03, 0.01], [-0.01, 0.00], [0.02, 0.01]]
    >>> from statistics import fmean
    >>> def metrics(rows):
    ...     fund, index = zip(*rows)
    ...     return {"fund": fmean(fund), "index": fmean(index)}
    >>> test = econ.joint_metric_test(data, metrics, {"names": ["fund", "index"], "seed": 42, "block_length": 1})
    >>> len(test["metrics"]), len(test["covariance"])
    (2, 2)
    """
    ...

def adjust_p_values(
    p_values: SeriesInput, adjustment: Literal["holm", "bonferroni", "benjamini_hochberg", "benjamini_yekutieli"]
) -> list[float]:
    """Adjust a prespecified family of test probabilities for multiple comparisons.

    Parameters
    ----------
    p_values : SeriesInput
        Nonempty unadjusted p-values in [0, 1], including every tested hypothesis in this family.
    adjustment : str
        Use 'holm' or 'bonferroni' to control family-wise error, 'benjamini_hochberg' for false
        discoveries under independence or positive dependence, or 'benjamini_yekutieli' for
        arbitrary dependence. Joint resampling is available through joint_metric_test.

    Returns
    -------
    list[float]
        Adjusted probabilities in the original input order, capped at one.

    Raises
    ------
    TypeError
        Probabilities have an incompatible type or the adjustment is not a string.
    ValueError
        The method is unsupported or probabilities are masked, missing or outside [0, 1].

    Sources
    -------
    - Holm (1979). A Simple Sequentially Rejective Multiple Test Procedure.
      https://www.jstor.org/stable/4615733
    - Benjamini and Hochberg (1995). Controlling the False Discovery Rate.
      https://doi.org/10.1111/j.2517-6161.1995.tb02031.x
    - Benjamini and Yekutieli (2001). The Control of the False Discovery Rate in Multiple Testing
      under Dependency.
      https://doi.org/10.1214/aos/1013699998

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.adjust_p_values([0.03, 0.01, 0.5], "holm")
    [0.06, 0.03, 0.5]
    """
    ...

def deflated_sharpe(returns: SeriesInput, spec: DeflatedSharpeSpec) -> DeflatedSharpe:
    """Measure the probability that a selected strategy beats its trial-adjusted Sharpe hurdle.

    Parameters
    ----------
    returns : SeriesInput
        At least four consecutive finite, nonconstant decimal returns in chronological
        order. Subtract cash returns period by period at the trial frequency.
    spec : DeflatedSharpeSpec
        Set effective_trials to a positive integer count of independent trials.
        A single trial sets the hurdle to zero. Supply trial_std_dev as the nonnegative
        dispersion of per-period Sharpe ratios across all trials, including
        unsuccessful strategies. Estimate dispersion with :func:`trial_std_dev`.
        The Sharpe uncertainty calculation assumes independent observations with
        finite fourth moments.

    Returns
    -------
    DeflatedSharpe
        Selected and threshold Sharpe ratios on the per-period scale, a normal-CDF
        probability and its upper-tail p-value. Uncertainty accounts for skewness
        and non-excess kurtosis (Gaussian reference three).

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        The sample is short, masked, constant or nonfinite, the trial settings are
        invalid or the sampling variance cannot be resolved.
    RuntimeError
        The Sharpe hurdle or moment calculation cannot be represented.

    Sources
    -------
    - Bailey and López de Prado (2014). The Deflated Sharpe Ratio: Correcting for Selection Bias,
      Backtest Overfitting and Non-Normality.
      https://doi.org/10.3905/jpm.2014.40.5.094

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> excess = [0.02, -0.01, 0.04, -0.03, 0.05, 0.01]
    >>> score = econ.deflated_sharpe(excess, {"effective_trials": 10, "trial_std_dev": 0.1})
    >>> # Bailey and López de Prado deflated Sharpe probability.
    >>> import numpy as np
    >>> np.testing.assert_allclose(score["probability"], 0.7258569294798429, atol=1e-10, rtol=0)
    """
    ...

def reality_check(benchmark: SeriesInput, losses: MatrixInput, spec: SelectionSpec) -> SelectionTest:
    """Apply White's Reality Check to the best strategy in a loss panel.

    Parameters
    ----------
    benchmark : SeriesInput
        At least three finite benchmark losses at consecutive periods. Use negative decimal returns
        to reward higher returns.
    losses : MatrixInput
        One finite loss per strategy and date, in the same units and row order as benchmark. Lower
        losses mean better performance.
    spec : SelectionSpec
        Set unique strategy names in column order, an unsigned 32-bit seed, a mean block_length
        from one to the row count and at least two replications (default 999). Strategies share
        stationary-bootstrap dates.

    Returns
    -------
    SelectionTest
        Global p-value for the null that no candidate improves on expected benchmark
        loss. The mean benchmark-minus-strategy differences follow column order.
        All candidates are recentered and std_errors is None. The global test
        gives no individual strategy p-values.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Losses are masked, nonfinite or misaligned, a difference is constant or the block or trial
        settings are invalid.
    RuntimeError
        Resampled loss differences or the maximum statistic exceed finite range.

    Sources
    -------
    - White (2000). A Reality Check for Data Snooping.
      https://doi.org/10.1111/1468-0262.00152
    - Politis and Romano (1994). The Stationary Bootstrap.
      https://doi.org/10.1080/01621459.1994.10476870

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> losses = [[-0.02], [0.01], [-0.04], [0.03], [-0.05], [-0.01]]
    >>> spec = {"names": ["fund"], "seed": 42, "block_length": 2}
    >>> check = econ.reality_check([0.0] * 6, losses, spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(check["differences"][0], 0.013333333333333334, atol=1e-10, rtol=0)
    """
    ...

def spa_test(benchmark: SeriesInput, losses: MatrixInput, spec: SelectionSpec) -> SelectionTest:
    """Apply Hansen's superior predictive ability test to competing strategies.

    Parameters
    ----------
    benchmark : SeriesInput
        At least three finite benchmark losses at consecutive periods. Use negative decimal returns
        to reward higher returns.
    losses : MatrixInput
        One finite loss per strategy and date, in the same units and row order as benchmark. Lower
        losses mean better performance.
    spec : SelectionSpec
        Set unique strategy names in column order, an unsigned 32-bit seed, a mean block_length
        from one to the row count and at least two replications (default 999). Strategies share
        stationary-bootstrap dates.

    Returns
    -------
    SelectionTest
        Global bootstrap p-value and the nonnegative maximum studentized difference.
        Mean benchmark-minus-strategy losses, their standard errors and flags for
        recentering at zero follow column order. Positive differences favour a strategy.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        The panel is masked, nonfinite or misaligned, a differential has no variation or resampling
        settings are invalid.
    RuntimeError
        A long-run variance or resampled statistic is numerically unresolved.

    Sources
    -------
    - Hansen (2005). A Test for Superior Predictive Ability.
      https://doi.org/10.1198/073500105000000063

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> losses = [[-0.02], [0.01], [-0.04], [0.03], [-0.05], [-0.01]]
    >>> spec = {"names": ["fund"], "seed": 42, "block_length": 2}
    >>> test = econ.spa_test([0.0] * 6, losses, spec)
    >>> # NumPy PCG64 stationary bootstrap, seed 42. There are 51 exceedances among 999 draws.
    >>> import numpy as np
    >>> np.testing.assert_allclose(test["p_value"], 0.052, atol=1e-10, rtol=0)
    """
    ...

def wald_test(fit: LinearFit, spec: WaldSpec) -> WaldTest:
    """Test a joint linear hypothesis on estimated coefficients.

    Parameters
    ----------
    fit : LinearFit
        Complete regression fit with names labelling both covariance axes, including any intercept
        in the first position.
    spec : WaldSpec
        Supply one to K independent finite rows of restrictions, each with K weights
        in fitted coefficient order. Supply one finite target, in the units of
        the weighted sum, per row. Use zero weights on terms without valid tests.

    Returns
    -------
    WaldTest
        Joint statistic, reference distribution and probability. Classical covariance uses an F
        reference and robust covariance uses asymptotic chi-squared inference.

    Raises
    ------
    TypeError
        Expected a LinearFit and a restriction specification dictionary.
    ValueError
        The fit, restrictions or targets are malformed or lack identifying variation.
    RuntimeError
        The restriction covariance cannot be solved to numerical precision.

    Sources
    -------
    - Wald (1943). Tests of Statistical Hypotheses Concerning Several Parameters When the Number
      of Observations Is Large.
      https://doi.org/10.1090/S0002-9947-1943-0012401-3

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[i] for i in range(1, 9)]
    >>> y = [1, 4, 3, 8, 9, 8, 10, 13]
    >>> spec = {"names": ["x"], "intercept": True, "covariance": "classical", "level": 0.95}
    >>> fit = econ.linear(x, y, spec)
    >>> test = econ.wald_test(fit, {"restrictions": [[0, 1]], "targets": [1]})
    >>> # SciPy F(1, 6) upper tail for the restricted slope.
    >>> import numpy as np
    >>> np.testing.assert_allclose(test["p_value"], 0.04209869966993646, atol=1e-10, rtol=0)
    """
    ...

def rolling_linear(x: MatrixInput, y: SeriesInput, spec: RollingSpec) -> RollingFit:
    """Track regression exposures with pointwise HAC uncertainty over moving windows.

    This fits one series of complete rows. Calendar gaps are allowed.
    For a panel of series or missing data, use
    :func:`finstack_quant.features.rolling_regression`, which has no
    standard errors.

    Parameters
    ----------
    x : MatrixInput
        Finite observation-by-predictor matrix, sorted by date, in slope name order without a
        constant. Pass [] for an intercept-only fit. Every window must have full rank.
    y : SeriesInput
        Finite outcomes in the same date order and outcome units for all windows.
    spec : RollingSpec
        Set names, intercept and a window length in observations greater than the
        coefficient count and no larger than the sample. Choose a nonnegative HAC
        bandwidth in periods below the window length (zero gives HC0), kernel
        'bartlett', 'parzen', 'tukey_hanning' or 'quadratic_spectral' and confidence
        level in (0, 1). Positive bandwidth b sets scale b + 1. Quadratic spectral
        uses all pairs at positive bandwidth. Optional strictly increasing signed
        32-bit periods preserve gaps for lag products. Omit for consecutive rows
        numbered from zero.

    Returns
    -------
    RollingFit
        Coefficients, standard errors and pointwise bounds by window, with one row
        per ending period and columns in name order, intercept first if fitted.
        Limits are None where variance is unresolved.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        A mask, nonfinite observation, shape mismatch, invalid lag, window length or
        dates prevent fitting, or any window loses rank.
    RuntimeError
        A window regression or covariance calculation fails numerically.

    Sources
    -------
    - Newey and West (1987). A Simple, Positive Semi-Definite, Heteroskedasticity and
      Autocorrelation Consistent Covariance Matrix.
      https://doi.org/10.2307/1913610

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[i] for i in range(1, 9)]
    >>> y = [1, 4, 3, 8, 9, 8, 10, 13]
    >>> settings = {"names": ["x"], "intercept": True, "window": 4, "bandwidth": 1, "kernel": "bartlett", "level": 0.95}
    >>> len(econ.rolling_linear(x, y, settings).end_periods)
    5
    """
    ...

def chow_test(x: MatrixInput, y: SeriesInput, split: int, spec: LinearSpec) -> ChowTest:
    """Test the stability of a regression across a prespecified break date.

    Parameters
    ----------
    x : MatrixInput
        Finite predictor matrix with one row per date and columns in slope order, excluding the
        constant.
    y : SeriesInput
        Finite outcomes in the same chronological order as the design rows.
    split : int
        Zero-based row index where the second segment begins. Prespecify the split before
        evaluating the test.
    spec : LinearSpec
        Specify names, intercept flag, 'classical' covariance and level in (0, 1). Use unweighted
        least squares with positive residual degrees of freedom in each segment.
        Omit weights, periods and cluster codes.

    Returns
    -------
    ChowTest
        Chow F statistic and upper-tail probability for equality of both coefficient vectors.

    Raises
    ------
    TypeError
        A design input has an incompatible type or split is Boolean or nonintegral.
    ValueError
        Inputs are masked, nonfinite or misaligned, the split or covariance is unsupported,
        a design loses rank or the separate fits leave no residual variation.
    OverflowError
        The split index is negative or exceeds the platform’s unsigned index range.
    RuntimeError
        The segment or pooled residual calculation fails numerically.

    Sources
    -------
    - Chow (1960). Tests of Equality Between Sets of Coefficients in Two Linear Regressions.
      https://doi.org/10.2307/1910133

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[i] for i in range(1, 9)]
    >>> y = [1, 4, 3, 8, 9, 8, 10, 13]
    >>> spec = {"names": ["x"], "intercept": True, "covariance": "classical", "level": 0.95}
    >>> # SciPy F(2, 4) upper tail from the split and pooled residual sums of squares.
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.chow_test(x, y, 4, spec)["p_value"], 0.7998856350870175, atol=1e-10, rtol=0)
    """
    ...

def cusum_test(fit: LinearFit) -> CusumTest:
    """Check parameter stability using cumulative sums of ordered OLS residuals.

    Parameters
    ----------
    fit : LinearFit
        Unweighted ordinary least-squares result of linear with an intercept. Keep at
        least three observations in chronological order with nonconstant residuals.
        The scale uses residual degrees of freedom regardless of covariance choice.

    Returns
    -------
    CusumTest
        Maximum absolute normalized cumulative sum and Brownian-bridge tail probability under
        stable parameters.

    Raises
    ------
    TypeError
        The supplied object is not a LinearFit.
    ValueError
        The supplied fit is inconsistent, weighted, missing an intercept or lacks usable residual
        variation.
    RuntimeError
        The cumulative residual statistic or its probability cannot be represented.

    Sources
    -------
    - Ploberger and Krämer (1992). The CUSUM Test with OLS Residuals.
      https://doi.org/10.2307/2951597

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[i] for i in range(1, 9)]
    >>> y = [1, 4, 3, 8, 9, 8, 10, 13]
    >>> spec = {"names": ["x"], "intercept": True, "covariance": "classical", "level": 0.95}
    >>> # SciPy Brownian bridge tail using the OLS residual partial sums.
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     econ.cusum_test(econ.linear(x, y, spec))["p_value"], 0.9957371839499214, atol=1e-10, rtol=0
    ... )
    """
    ...

def forward_returns(spec: ForwardSpec) -> ForwardReturns:
    """Pair information available at each decision with subsequent compounded returns.

    Parameters
    ----------
    spec : ForwardSpec
        Supply at least one named characteristic and signal snapshot. Each signal
        holds values in name order, with member defaulting to True. Use signed
        32-bit period ordinals for decision, availability and inclusive as_of cutoff.
        The latest snapshot available at each decision fixes membership and predictors.
        Supply decimal simple returns of at least −1 published at or after period end.
        The latest release available by as_of wins, even when missing (None).
        Choose a positive holding horizon and distinct nonnegative delays in periods.
        Delay d uses returns ending from decision + d + 1 through decision + d + horizon.

    Returns
    -------
    ForwardReturns
        Panel by decision and delay with frozen characteristic values, compounded decimal outcomes
        for matured windows and exclusions for unavailable signals. Immature windows
        and missing returns yield None with a reason. Once a matured path reaches
        −1, later gaps cannot change the total loss.

    Raises
    ------
    TypeError
        The dated study specification is not a dictionary.
    ValueError
        A release repeats an entity, period and availability key, a window exceeds
        the period grid or labels, delays, returns, dimensions or horizon are invalid.
    RuntimeError
        Compounding exceeds the supported numeric range.

    Sources
    -------
    - Fama and French (1992). The Cross-Section of Expected Stock Returns.
      https://doi.org/10.1111/j.1540-6261.1992.tb04398.x

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> obs = [{"entity": "A", "period": 1, "available": 1, "values": [3.0]}]
    >>> returns = [{"entity": "A", "period": 2, "available": 2, "value": 0.03}]
    >>> p = econ.forward_returns({
    ...     "names": ["x"],
    ...     "horizon": 1,
    ...     "delays": [0],
    ...     "as_of": 2,
    ...     "signals": obs,
    ...     "returns": returns,
    ... })
    >>> import numpy as np
    >>> np.testing.assert_allclose(p["rows"][0]["outcome"], 0.03, atol=1e-10, rtol=0)
    """
    ...

def signal_study(panel: ForwardReturns, spec: SignalSpec) -> SignalStudy:
    """Measure signal strength, rank correlation and portfolio spreads by execution delay.

    Parameters
    ----------
    panel : ForwardReturns
        Result of forward_returns or a prepared panel of dated characteristics, holding horizon and
        decimal forward returns of at least −1. Supply one row per entity, period and
        delay. Only observed scores enter the sort. Missing outcomes preserve the
        original ranking universe.
    spec : SignalSpec
        Set signal to a column name, quantiles to at least two groups, bandwidth to a Bartlett lag
        count at least horizon minus one and level to an interval probability in (0, 1), default
        0.95. Larger scores enter higher portfolios. Ties stay together and can
        leave some portfolios empty.

    Returns
    -------
    SignalStudy
        Pearson and average-tie Spearman information coefficients, equal-weight bucket returns and
        top-minus-bottom spreads by date and delay, with HAC summaries and exclusions. Normal
        inference needs 16 disjoint holding windows and more usable dates than the bandwidth.
        Correlations use matched pairs. Empty portfolios or portfolios with missing
        outcomes return None for that date.

    Raises
    ------
    TypeError
        The panel or analysis specification is not a dictionary.
    ValueError
        The signal is unknown, dated rows are malformed or quantile, lag or coverage settings are
        invalid.
    RuntimeError
        A cross-sectional moment or HAC calculation fails numerically.

    Sources
    -------
    - Spearman (1904). The Proof and Measurement of Association Between Two Things.
      https://doi.org/10.2307/1412159
    - Newey and West (1987). A Simple, Positive Semi-Definite, Heteroskedasticity and
      Autocorrelation Consistent Covariance Matrix.
      https://doi.org/10.2307/1913610

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [
    ...     {"entity": e, "period": 1, "delay": 0, "values": [i], "outcome": y}
    ...     for e, i, y in [("A", 0, 0.0), ("B", 1, 0.01), ("C", 2, 0.02)]
    ... ]
    >>> panel = {"names": ["x"], "horizon": 1, "rows": rows}
    >>> result = econ.signal_study(panel, {"signal": "x", "quantiles": 2, "bandwidth": 0})
    >>> import numpy as np
    >>> np.testing.assert_allclose(result.delays[0]["ic"]["mean"], 1.0, atol=1e-10, rtol=0)
    """
    ...

def fama_macbeth(panel: ForwardReturns, spec: FamaMacBethSpec) -> FamaMacBethFit:
    """Estimate cross-sectional return premia and their time-series uncertainty.

    Parameters
    ----------
    panel : ForwardReturns
        Output of forward_returns or an equivalent prepared panel, with characteristics in name
        order and decimal holding-period returns of at least −1. Use one row per
        entity, decision period and delay. Each regression uses only rows with
        all characteristics and the outcome observed.
    spec : FamaMacBethSpec
        Choose a Bartlett bandwidth in periods at least horizon minus one and confidence level in
        (0, 1), default 0.95.

    Returns
    -------
    FamaMacBethFit
        Individual dated regressions and equally date-weighted mean coefficients by delay, with an
        intercept first, joint HAC covariance and pointwise normal inference. Inference needs
        16 disjoint holding windows and more usable dates than the bandwidth.
        Unsupported dates retain a reason and None for coefficients. Gaps retain
        their calendar spacing in the covariance calculation.

    Raises
    ------
    TypeError
        The supplied panel or fitting specification is not a dictionary.
    ValueError
        Panel dimensions, dated keys, horizon, bandwidth or confidence level are invalid.
    RuntimeError
        The cross-sectional solve or time-series covariance is numerically unresolved.

    Sources
    -------
    - Fama and MacBeth (1973). Risk, Return, and Equilibrium: Empirical Tests.
      https://doi.org/10.1086/260061
    - Newey and West (1987). A Simple, Positive Semi-Definite, Heteroskedasticity and
      Autocorrelation Consistent Covariance Matrix.
      https://doi.org/10.2307/1913610

    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [
    ...     {"entity": e, "period": 1, "delay": 0, "values": [i], "outcome": y}
    ...     for e, i, y in [("A", 0, 0.0), ("B", 1, 0.01), ("C", 2, 0.02)]
    ... ]
    >>> panel = {"names": ["x"], "horizon": 1, "rows": rows}
    >>> fit = econ.fama_macbeth(panel, {"bandwidth": 0})
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["delays"][0]["coefficients"][1]["mean"], 0.01, atol=1e-10, rtol=0)
    """
    ...

def fama_macbeth_table(fit: FamaMacBethFit) -> ArrowTable:
    """Tabulate Fama-MacBeth mean coefficients: one row per delay and coefficient.

    Parameters
    ----------
    fit : FamaMacBethFit
        Complete :func:`fama_macbeth` result with the intercept and slope names
        aligned to each delay's coefficient summaries.

    Returns
    -------
    ArrowTable
        Columns ``delay`` (periods), ``name`` (coefficient label, intercept
        first), ``mean`` (date-average coefficient; a premium is decimal return
        per predictor unit), ``std_error``, ``statistic``, ``p_value``
        (two-sided HAC), ``lower`` and ``upper`` (interval bounds) and
        ``dates`` (dates averaged). Absent estimates are null.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``FamaMacBethFit`` schema.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [
    ...     {"entity": e, "period": 1, "delay": 0, "values": [i], "outcome": y}
    ...     for e, i, y in [("A", 0, 0.0), ("B", 1, 0.01), ("C", 2, 0.02)]
    ... ]
    >>> fit = econ.fama_macbeth({"names": ["x"], "horizon": 1, "rows": rows}, {"bandwidth": 0})
    >>> table = econ.fama_macbeth_table(fit).to_pandas().set_index("name")
    >>> round(float(table.loc["x", "mean"]), 10)
    0.01
    """
    ...

def joint_metric_table(fit: JointMetricTest) -> ArrowTable:
    """Tabulate a joint metric test: one row per metric.

    Parameters
    ----------
    fit : JointMetricTest
        Complete :func:`joint_metric_test` result containing one summary per
        callback output and bounds in each metric's original units.

    Returns
    -------
    ArrowTable
        Rows in label order. Columns ``name``, ``estimate`` and ``null_value``
        (metric units), ``std_error``, ``statistic``, ``p_value`` (unadjusted),
        ``adjusted_p_value`` (the requested family correction), ``lower`` and
        ``upper`` (pointwise bounds) and ``simultaneous_lower`` and
        ``simultaneous_upper`` (family-wide bounds). An unbounded side is null.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``JointMetricTest`` schema.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("joint_metric_test.schema.json"))["examples"][0]
    >>> table = econ.joint_metric_table(fit).to_pandas()
    >>> table["name"].tolist() == [m["name"] for m in fit["metrics"]]
    True
    >>> list(table.columns)[:3] == ["name", "estimate", "null_value"]
    True
    """
    ...

def trial_std_dev(returns: MatrixInput) -> float:
    """Measure the cross-trial dispersion of per-period Sharpe ratios.

    Computes each trial's per-period Sharpe exactly as :func:`deflated_sharpe`
    reports it, then their sample standard deviation (divisor T - 1) across
    the T trials. Pass the result as ``trial_std_dev`` in the
    :func:`deflated_sharpe` specification.

    Parameters
    ----------
    returns : MatrixInput
        Decimal excess returns with one row per period (oldest first) and one
        column per trial. Include at least two trials at a common frequency,
        including unsuccessful strategies. Every column needs at least four
        finite observations with nonzero volatility.

    Returns
    -------
    float
        Sample standard deviation of the trials' per-period Sharpe ratios.

    Raises
    ------
    TypeError
        The data cannot be read as rows of real numbers.
    ValueError
        The matrix is ragged, masked or smaller than four periods by two trials,
        or a trial contains nonfinite returns or has zero volatility.
    RuntimeError
        A Sharpe ratio or its cross-trial dispersion exceeds finite range.

    Sources
    -------
    - Bailey and López de Prado (2014). The Deflated Sharpe Ratio: Correcting for Selection Bias,
      Backtest Overfitting and Non-Normality.
      https://doi.org/10.3905/jpm.2014.40.5.094

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [[0.02, 0.04], [-0.01, -0.02], [0.03, 0.06], [0.0, 0.0]]
    >>> econ.trial_std_dev(rows)
    0.0
    """
    ...
