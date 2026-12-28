"""Python declarations for the research.rs portfolio inference and signal studies."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from collections.abc import Callable
from typing import Literal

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
    LinearFit,
    LinearSpec,
    RollingFit,
    RollingSpec,
    SelectionSpec,
    SelectionTest,
    SignalSpec,
    SignalStudy,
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
        Deterministic synchronous function receiving a fresh list of rows per draw. Return one
        finite real value or a dictionary of finite reals with fixed nonblank string keys. Use
        consistent units on every draw. Callback exceptions propagate unchanged.
    spec : JointMetricSpec
        Supply unique column names in order, an unsigned 32-bit seed and block_length from one
        through half the row count. Defaults are 999 replications, level 0.95, alternative
        'two_sided' and adjustment 'romano_wolf'. Alternatives also include 'less' and 'greater'.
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
        deferred object, invalid label or nonnumeric value.
    ValueError
        The sample is masked, nonfinite or misaligned, labels change across draws, a statistic has
        no bootstrap variation or the resampling settings are invalid.
    RuntimeError
        The bootstrap covariance or interval calculation exceeds finite precision.

    Sources
    -------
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
        At least four finite, nonconstant per-period decimal excess returns, after matching cash
        returns are subtracted.
    spec : DeflatedSharpeSpec
        Set effective_trials to the positive number of independent trials and trial_std_dev to
        their nonnegative standard deviation in per-period Sharpe units. Include unsuccessful
        trials. The Sharpe uncertainty calculation assumes independent observations with finite
        fourth moments.

    Returns
    -------
    DeflatedSharpe
        Selection-adjusted probability and upper-tail p-value accounting for the trial opportunity
        set, sample skewness and kurtosis.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        The sample is short, masked, constant or nonfinite, or trial assumptions are invalid.
    RuntimeError
        The Sharpe hurdle or moment calculation cannot be represented.

    Sources
    -------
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
        Global p-value for the null that no strategy improves on expected benchmark loss, with each
        mean benchmark-minus-strategy loss difference.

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
        Studentized global comparison with the benchmark, its bootstrap p-value and expected loss
        differences estimated in column order.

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
        Supply independent rows of restrictions in coefficient order and one target in matching
        units per row. Each row specifies a linear combination of coefficients.

    Returns
    -------
    WaldTest
        Joint statistic, reference distribution and probability. Classical covariance uses an F
        reference and robust covariance uses asymptotic chi-squared inference.

    Raises
    ------
    TypeError
        The fit or restriction specification is not a dictionary.
    ValueError
        The fit, restrictions or targets are malformed or lack identifying variation.
    RuntimeError
        The restriction covariance cannot be solved to numerical precision.

    Sources
    -------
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

    This fits one series without gaps. For a panel of series, or missing data,
    use :func:`finstack_quant.features.rolling_regression`, which has no
    standard errors.

    Parameters
    ----------
    x : MatrixInput
        Finite observation-by-predictor matrix, sorted by date, in slope name order without a
        constant.
    y : SeriesInput
        Finite outcomes in the same date order and outcome units for all windows.
    spec : RollingSpec
        Set names, intercept, window size in observations, maximum HAC lag bandwidth, kernel
        'bartlett' or 'parzen' and confidence level in (0, 1). Optional strictly increasing integer
        periods preserve gaps for lag products. Omit for consecutive rows.

    Returns
    -------
    RollingFit
        Coefficients and uncertainty by window with each window labelled by its final observation
        period.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        A mask, nonfinite observation, shape mismatch, invalid lag, window length or dates prevent
        fitting.
    RuntimeError
        A window regression or covariance calculation fails numerically.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[i] for i in range(1, 9)]
    >>> y = [1, 4, 3, 8, 9, 8, 10, 13]
    >>> settings = {"names": ["x"], "intercept": True, "window": 4, "bandwidth": 1, "kernel": "bartlett", "level": 0.95}
    >>> len(econ.rolling_linear(x, y, settings)["end_periods"])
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

    Returns
    -------
    ChowTest
        Chow F statistic and upper-tail probability for equality of both coefficient vectors.

    Raises
    ------
    TypeError
        A design input has an incompatible type or split is Boolean or nonintegral.
    ValueError
        Inputs are masked, nonfinite or misaligned, the design loses rank or the split or
        covariance is unsupported.
    OverflowError
        The split index is negative or exceeds the platform’s unsigned index range.
    RuntimeError
        The segment or pooled residual calculation fails numerically.

    Sources
    -------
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
        Unweighted linear fit with an intercept, retaining nonconstant residuals in chronological
        order.

    Returns
    -------
    CusumTest
        Maximum absolute normalized cumulative sum and Brownian-bridge tail probability under
        stable parameters.

    Raises
    ------
    TypeError
        The supplied linear fit is not a dictionary.
    ValueError
        The supplied fit is inconsistent, weighted, missing an intercept or lacks usable residual
        variation.
    RuntimeError
        The cumulative residual statistic or its probability cannot be represented.

    Sources
    -------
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
        Supply named characteristics, dated signals and decimal simple returns by entity, a
        positive holding horizon, nonnegative execution delays and an inclusive as_of scoring
        cutoff. Dates and availability use common integer periods. Each return window begins one
        period after the delayed decision. Signal member defaults to True. Later releases cannot
        change previously frozen characteristics or membership. Use None for missing cells.

    Returns
    -------
    ForwardReturns
        Panel by decision and delay with frozen characteristic values, compounded decimal outcomes
        for complete matured windows and exclusions for unavailable data. Gaps remain missing.

    Raises
    ------
    TypeError
        The dated study specification is not a dictionary.
    ValueError
        Identifiers, periods, delays, return values, signal dimensions or horizon are invalid.
    RuntimeError
        An offset or compounded return exceeds the supported numeric range.

    Sources
    -------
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
        decimal forward returns. Missing outcomes preserve the original ranking universe.
    spec : SignalSpec
        Set signal to a column name, quantiles to at least two groups, bandwidth to a Bartlett lag
        count at least horizon minus one and level to an interval probability in (0, 1), default
        0.95.

    Returns
    -------
    SignalStudy
        Pearson and average-tie Spearman information coefficients, equal-weight bucket returns and
        top-minus-bottom spreads by date and delay, with HAC summaries and exclusions. Normal
        inference needs 16 disjoint holding windows and more usable dates than the bandwidth.
        Unsupported cells are None.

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
    >>> np.testing.assert_allclose(result["delays"][0]["ic"]["mean"], 1.0, atol=1e-10, rtol=0)
    """
    ...

def fama_macbeth(panel: ForwardReturns, spec: FamaMacBethSpec) -> FamaMacBethFit:
    """Estimate cross-sectional return premia and their time-series uncertainty.

    Parameters
    ----------
    panel : ForwardReturns
        Output of forward_returns or an equivalent prepared panel, with characteristics in name
        order and decimal holding-period returns by date and delay.
    spec : FamaMacBethSpec
        Choose a Bartlett bandwidth in periods at least horizon minus one and confidence level in
        (0, 1), default 0.95.

    Returns
    -------
    FamaMacBethFit
        Individual dated regressions and equally date-weighted mean coefficients by delay, with an
        intercept first, joint HAC covariance and pointwise normal inference. Inference needs
        16 disjoint holding windows and more usable dates than the bandwidth.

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

def signal_study_table(study: SignalStudy) -> ArrowTable:
    """Tabulate a signal decay profile: one row per entry delay.

    Parameters
    ----------
    study : SignalStudy
        Result of :func:`signal_study`.

    Returns
    -------
    ArrowTable
        Columns ``delay`` (periods), ``dates`` (decision dates with a
        high-minus-low spread), ``ic`` and ``rank_ic`` (date-mean
        correlations), ``bottom`` and ``top`` (date-mean return of the lowest
        and highest signal quantile), ``spread`` (date-mean high-minus-low
        return) and ``spread_p_value`` (two-sided HAC p-value). Returns are
        decimals per holding period; absent estimates are null.

    Raises
    ------
    TypeError
        If ``study`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``study`` does not match the ``SignalStudy`` schema.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [
    ...     {"entity": e, "period": 1, "delay": 0, "values": [i], "outcome": y}
    ...     for e, i, y in [("A", 0, 0.0), ("B", 1, 0.01), ("C", 2, 0.02)]
    ... ]
    >>> study = econ.signal_study(
    ...     {"names": ["x"], "horizon": 1, "rows": rows}, {"signal": "x", "quantiles": 2, "bandwidth": 0}
    ... )
    >>> table = econ.signal_study_table(study).to_pandas()
    >>> table["delay"].tolist(), round(float(table["ic"][0]), 10)
    ([0], 1.0)
    """
    ...

def fama_macbeth_table(fit: FamaMacBethFit) -> ArrowTable:
    """Tabulate Fama-MacBeth mean coefficients: one row per delay and coefficient.

    Parameters
    ----------
    fit : FamaMacBethFit
        Result of :func:`fama_macbeth`.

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
        Result of :func:`joint_metric_test`.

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
        column per trial, for example a DataFrame of strategies. Every trial
        needs at least four finite, nonconstant returns. Include unsuccessful
        trials.

    Returns
    -------
    float
        Sample standard deviation of the trials' per-period Sharpe ratios.

    Raises
    ------
    ValueError
        If there are fewer than two trials or four periods, or a trial's
        returns are nonfinite or constant.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [[0.02, 0.04], [-0.01, -0.02], [0.03, 0.06], [0.0, 0.0]]
    >>> econ.trial_std_dev(rows)
    0.0
    """
    ...
