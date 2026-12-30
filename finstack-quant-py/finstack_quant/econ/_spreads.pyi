"""Python declarations for the spreads.rs spread and persistence diagnostics."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from collections.abc import Sequence

from finstack_quant.econ._results import SpreadStudy
from finstack_quant._wire.econ import (
    BasketFit,
    BasketSpec,
    ClusterFit,
    OuBands,
    PartialFit,
    SparseFit,
    SparseSpec,
    VineSpec,
    MixedVineFit,
    VineFit,
    EngleGrangerSpec,
    EngleGrangerTest,
    HalfLifeInterval,
    HalfLifeSpec,
    JohansenSpec,
    JohansenTest,
    KpssSpec,
    KpssTest,
    OuFit,
    ReversionReport,
    ReversionSpec,
    SpreadStudySpec,
    VarianceRatioTest,
)
from finstack_quant.core.math.stats import MatrixInput, SeriesInput

def kpss(y: SeriesInput, spec: KpssSpec) -> KpssTest:
    """Test whether a series is stationary about a level or deterministic linear trend.

    Parameters
    ----------
    y : SeriesInput
        Consecutive finite levels in time order, equally spaced and in common units such as spread
        basis points. Supply at least three observations.
    spec : KpssSpec
        Use regression 'constant' for a fixed mean or 'trend' for a linear trend. Set bandwidth to
        the maximum Bartlett lag from zero through the sample length minus one.

    Returns
    -------
    KpssTest
        KPSS statistic, critical values and interpolated right-tail p-value. A p_bound of 'above'
        or 'below' flags a probability beyond the tabulated range of 0.01 to 0.10. Reject
        stationarity above the chosen critical value.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Levels are masked, nonfinite or too short, residual variation is negligible or the
        bandwidth is unsupported.
    RuntimeError
        The long-run variance or partial sums cannot be resolved.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> result = econ.kpss(spread, {"bandwidth": 2, "regression": "constant"})
    >>> result["critical_5pct"]
    0.463
    """
    ...

def variance_ratio(y: SeriesInput, horizons: Sequence[int]) -> VarianceRatioTest:
    """Compare overlapping multi-period variance with random-walk scaling.

    Parameters
    ----------
    y : SeriesInput
        Consecutive finite levels in time order, equally spaced and in common units such as spread
        basis points. Supply log prices to study continuously compounded changes.
    horizons : Sequence[int]
        Distinct holding periods in observations, each at least two and shorter than the number of
        one-period changes.

    Returns
    -------
    VarianceRatioTest
        Debiased variance ratios in horizon order, heteroskedasticity-robust statistics, two-sided
        p-values and Holm corrections across the supplied horizons. A ratio of one is the
        random-walk benchmark.

    Raises
    ------
    TypeError
        Levels or the sequence of integer horizons have incompatible types.
    OverflowError
        A horizon is negative or exceeds the platform's unsigned index range.
    ValueError
        The levels are masked or nonfinite, horizons are invalid or the sample cannot identify the
        variance ratio.
    RuntimeError
        A horizon variance or standard error is numerically unresolved.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> [item["horizon"] for item in econ.variance_ratio(spread, [2, 4])["tests"]]
    [2, 4]
    """
    ...

def half_life_interval(y: SeriesInput, spec: HalfLifeSpec) -> HalfLifeInterval:
    """Estimate an AR(1) shock half-life interval by inverting a persistence grid bootstrap.

    Parameters
    ----------
    y : SeriesInput
        Consecutive finite levels in time order, equally spaced and in common units such as spread
        basis points. Supply at least four observations. The AR(1) model assumes independent
        innovations and a nonexplosive coefficient.
    spec : HalfLifeSpec
        Set an unsigned 32-bit seed, bootstrap replications per candidate (default 999) and
        confidence level in (0, 1 - 2/(B+1)], default 0.95, where B is the number of replications.

    Returns
    -------
    HalfLifeInterval
        Persistence bounds and half-life bounds in sampling periods. Negative persistence uses the
        absolute shock magnitude. A confidence set reaching a unit root has no finite upper
        half-life, indicated by unbounded and an absent upper endpoint.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        The levels are masked, nonfinite, too short or lack residual variation, or the draw count
        and level are incompatible.
    RuntimeError
        A constrained simulation or inversion fails numerically.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> result = econ.half_life_interval(spread, {"seed": 42})
    >>> # OLS slope from the 15 lagged pairs, including a constant.
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     [result["phi"], econ.mean_reversion(spread)["phi"]],
    ...     [0.6180811808118073, 0.6180811808118073],
    ...     atol=1e-10,
    ...     rtol=0,
    ... )
    """
    ...

def ou_fit(y: SeriesInput, time_step: float) -> OuFit:
    """Calibrate an Ornstein–Uhlenbeck process using its exact Gaussian transition.

    Parameters
    ----------
    y : SeriesInput
        Consecutive finite levels in time order, equally spaced and in common units such as spread
        basis points. Supply at least four observations with positive fitted persistence below one.
    time_step : float
        Positive finite elapsed time per observation. For annual parameters use year fractions, for
        example 1/252 for trading-day observations.

    Returns
    -------
    OuFit
        Fitted equilibrium and stationary volatility in level units, speed per time unit, diffusion
        in level units per square-root time and half-life in the chosen time unit.

    Raises
    ------
    TypeError
        The input series or numeric time step has an incompatible type.
    ValueError
        Levels are masked, nonfinite or insufficient, the AR(1) cannot identify a stationary OU
        model or time_step is invalid.
    RuntimeError
        A transition parameter or stationary moment is outside finite range.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> model = econ.ou_fit(spread, time_step=1.0)
    >>> # Continuous-time equivalent of the AR(1) slope 0.6180811808118073.
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     [model["speed"], model["half_life"]], [0.4811354696145811, 1.4406486828235685], atol=1e-10, rtol=0
    ... )
    """
    ...

def engle_granger(y: SeriesInput, x: SeriesInput, spec: EngleGrangerSpec) -> EngleGrangerTest:
    """Test for cointegration in a pair of integrated series using fitted regression residuals.

    Parameters
    ----------
    y : SeriesInput
        Dependent leg in finite, consecutive levels, oldest first. The first-stage regression fits
        this series on x.
    x : SeriesInput
        Hedge leg aligned by date to y, in its own consistent level units. Swapping the two series
        changes the fitted relation.
    spec : EngleGrangerSpec
        Use regression 'constant' or 'trend' for first-stage terms. Set lags to the nonnegative
        count of lagged residual differences.

    Returns
    -------
    EngleGrangerTest
        Intercept, trend, hedge ratio, fitted spread, residual unit-root statistic and
        cointegration-specific MacKinnon probabilities and critical values under no cointegration.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        A series is masked or nonfinite, dates are mismatched, degrees of freedom are insufficient
        or a regression is unidentified.
    RuntimeError
        A regression, residual statistic or probability calculation fails numerically.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [1, 3, 2, 2, 5, 7, 6, 8, 6, 5, 7, 9]
    >>> x = [3, 2, 4, 2, 3, 6, 7, 7, 6, 4, 5, 8]
    >>> test = econ.engle_granger(y, x, {"lags": 0, "regression": "constant"})
    >>> # MacKinnon response surface at residual t = -4.18388906846.
    >>> import numpy as np
    >>> np.testing.assert_allclose(test["p_value"], 0.0038582602148638694, atol=1e-10, rtol=0)
    """
    ...

def johansen(x: MatrixInput, spec: JohansenSpec) -> JohansenTest:
    """Estimate cointegrating directions and test system rank using Johansen statistics.

    Parameters
    ----------
    x : MatrixInput
        Aligned finite levels in an observation-by-series matrix, oldest first, with consecutive
        periods and consistent units per column.
    spec : JohansenSpec
        Supply unique names in column order, lags as the VAR order in levels (one or more), and
        deterministic regression 'none', 'constant' or 'trend'. The differenced design uses one
        fewer lag.

    Returns
    -------
    JohansenTest
        Eigenvalues, normalized cointegration vectors, trace and maximum-eigenvalue tests and
        sequential rank choices at 5% significance.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Columns are masked, nonfinite or mislabelled, the lag order is infeasible or the system has
        insufficient rank.
    RuntimeError
        The reduced-rank decomposition fails or produces an invalid eigenvalue.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> y = [1, 3, 2, 2, 5, 7, 6, 8, 6, 5, 7, 9]
    >>> x = [3, 2, 4, 2, 3, 6, 7, 7, 6, 4, 5, 8]
    >>> data = [[a, b] for a, b in zip(y, x)]
    >>> fit = econ.johansen(data, {"names": ["y", "x"], "lags": 2, "regression": "constant"})
    >>> # Largest squared canonical correlation after projecting off lagged differences.
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["eigenvalues"][0], 0.5495771546514374, atol=1e-10, rtol=0)
    """
    ...

def reversion_report(y: SeriesInput, spec: ReversionSpec) -> ReversionReport:
    """Combine stationarity, persistence, scaling and stability evidence for a spread.

    Parameters
    ----------
    y : SeriesInput
        Consecutive finite levels in time order, equally spaced and in common units such as spread
        basis points. Use an observed spread or weights frozen before evaluation.
    spec : ReversionSpec
        Choose ADF lags, KPSS bandwidth, Hurst max_lag and variance ratio horizons in periods. Use
        matching 'constant' or 'trend' regression. Supply interval seed, replications (default 999)
        and level 0.90, 0.95 (default) or 0.99.

    Returns
    -------
    ReversionReport
        ADF and KPSS evidence, Hurst slope and variance ratios, plus fixed-mean AR(1) diagnostics,
        standardized deviation, half-life uncertainty and stability where supported. The
        unavailable field explains missing diagnostics.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        The series is masked, nonfinite or insufficient for the requested diagnostics, or a lag or
        significance setting is unsupported.
    RuntimeError
        A component test or spread standardization is numerically unresolved.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> spec = {
    ...     "lags": 1,
    ...     "bandwidth": 2,
    ...     "max_lag": 5,
    ...     "horizons": [2, 4],
    ...     "regression": "constant",
    ...     "interval": {"seed": 42},
    ... }
    >>> econ.reversion_report(spread, spec)["current"]
    16.0
    """
    ...

def spread_study(data: MatrixInput, spec: SpreadStudySpec) -> SpreadStudy:
    """Fit a hedge on a training window and evaluate the frozen spread out of sample.

    Parameters
    ----------
    data : MatrixInput
        Observation-by-security matrix of finite consecutive levels. For pairs, the first column is
        the dependent leg. Supply all observations in chronological order.
    spec : SpreadStudySpec
        Supply two to twelve unique names, aligned consecutive integer periods, the inclusive last training
        period train_end, and report settings for reversion_report with 'constant' regression.
        Include enough observations in both windows.

    Returns
    -------
    SpreadStudy
        Engle–Granger training hedge for a pair or leading Johansen vector for a basket.
        Holdout Z-scores use fixed training weights and normalization moments. The persistence
        report uses the holdout alone and is conditional on the training hedge.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Periods, names, data or split are invalid, a window is too short or the training
        relationship cannot be estimated.
    RuntimeError
        A training fit, normalization or holdout diagnostic fails numerically.

    Sources
    -------
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "lags": 1,
    ...     "bandwidth": 2,
    ...     "max_lag": 5,
    ...     "horizons": [2, 4],
    ...     "regression": "constant",
    ...     "interval": {"seed": 42},
    ... }
    >>> rows = [
    ...     [10, 0],
    ...     [14, 2],
    ...     [17, 4],
    ...     [23, 3],
    ...     [23, 5],
    ...     [29, 7],
    ...     [34, 6],
    ...     [35, 8],
    ...     [40, 10],
    ...     [40, 9],
    ...     [40, 11],
    ...     [45, 13],
    ...     [41, 12],
    ...     [45, 14],
    ...     [43, 16],
    ...     [46, 15],
    ...     [42, 17],
    ...     [46, 19],
    ...     [49, 18],
    ...     [55, 20],
    ...     [55, 22],
    ...     [61, 21],
    ...     [66, 23],
    ...     [67, 25],
    ...     [72, 24],
    ...     [72, 26],
    ...     [72, 28],
    ...     [77, 27],
    ...     [73, 29],
    ...     [77, 31],
    ...     [75, 30],
    ...     [78, 32],
    ...     [74, 34],
    ...     [78, 33],
    ...     [81, 35],
    ...     [87, 37],
    ...     [87, 36],
    ...     [93, 38],
    ...     [98, 40],
    ...     [99, 39],
    ...     [104, 41],
    ...     [104, 43],
    ...     [104, 42],
    ...     [109, 44],
    ...     [105, 46],
    ...     [109, 45],
    ...     [107, 47],
    ...     [110, 49],
    ...     [106, 48],
    ...     [110, 50],
    ...     [113, 52],
    ...     [119, 51],
    ...     [119, 53],
    ...     [125, 55],
    ...     [130, 54],
    ...     [131, 56],
    ...     [136, 58],
    ...     [136, 57],
    ...     [136, 59],
    ...     [141, 61],
    ...     [137, 60],
    ...     [141, 62],
    ...     [139, 64],
    ...     [142, 63],
    ... ]
    >>> study = econ.spread_study(
    ...     rows, {"names": ["y", "x"], "periods": list(range(64)), "train_end": 31, "report": spec}
    ... )
    >>> len(study.holdout_spread)
    32
    """
    ...

def variance_ratio_table(test: VarianceRatioTest) -> ArrowTable:
    """Tabulate variance ratio tests: one row per horizon, in requested order.

    Parameters
    ----------
    test : VarianceRatioTest
        Result of :func:`variance_ratio`, or the ``variance_ratio`` field of a
        reversion report.

    Returns
    -------
    ArrowTable
        Columns ``horizon`` (periods per difference), ``ratio``, ``statistic``,
        ``p_value`` and ``adjusted_p_value`` (Holm-adjusted across horizons).

    Raises
    ------
    TypeError
        If ``test`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``test`` does not match the ``VarianceRatioTest`` schema.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> econ.variance_ratio_table(econ.variance_ratio(spread, [2, 4])).to_pandas()["horizon"].tolist()
    [2, 4]
    """
    ...

def reversion_table(report: ReversionReport) -> ArrowTable:
    """Tabulate the headline readings of a reversion report as one row.

    Parameters
    ----------
    report : ReversionReport
        Result of :func:`reversion_report`, or the ``holdout`` report of
        :func:`spread_study`.

    Returns
    -------
    ArrowTable
        One row with ``n_obs``, ``current`` (last spread level, original
        units), ``evidence`` (joint ADF and KPSS reading, such as
        ``level_stationary``), ``phi`` (AR(1) persistence), ``half_life``
        (observation periods), ``half_life_lower`` and ``half_life_upper``
        (interval bounds), ``hurst`` (scaling exponent), ``stationary_std``
        (spread units), ``z_score``, ``break_detected`` and ``unavailable``
        (why fixed-mean readings are missing). Absent readings are null.

    Raises
    ------
    TypeError
        If ``report`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``report`` does not match the ``ReversionReport`` schema.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16]
    >>> spec = {
    ...     "lags": 1,
    ...     "bandwidth": 2,
    ...     "max_lag": 5,
    ...     "horizons": [2, 4],
    ...     "regression": "constant",
    ...     "interval": {"seed": 42},
    ... }
    >>> econ.reversion_table(econ.reversion_report(spread, spec)).to_pandas()["current"].tolist()
    [16.0]
    """
    ...

def pair_distances(x: MatrixInput, names: Sequence[str]) -> list[list[float]]:
    """Compare normalized price paths over the formation window.

    Parameters
    ----------
    x : MatrixInput
        At least two rows of positive total-return indices in chronological order, aligned by
        column. Each column is rebased to one at the first row.
    names : Sequence[str]
        Distinct nonempty security labels in column order, at least two.

    Returns
    -------
    list[list[float]]
        Symmetric matrix of summed squared path differences in column order. A small distance
        measures similarity without testing cointegration.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        The panel is incomplete, nonpositive, nonfinite, too large or has invalid labels.
    RuntimeError
        The numerical result cannot be represented reliably.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.pair_distances([[2, 4], [4, 4], [2, 6]], ["a", "b"])
    [[0.0, 1.25], [1.25, 0.0]]
    """
    ...

def least_predictable_basket(x: MatrixInput, names: Sequence[str]) -> list[float]:
    """Fit the unconstrained Box–Tiao basket with the smallest one-step regression R².

    Parameters
    ----------
    x : MatrixInput
        Consecutive, equally spaced formation levels in fixed units per column, oldest first.
        Supply at least 2k + 2 rows for k legs. The VAR(1) includes an intercept.
    names : Sequence[str]
        Distinct nonempty security labels in column order, at least two.

    Returns
    -------
    list[float]
        Dense hedge weights in original column units, largest absolute weight normalized to +1.
        Check stationarity and exposures separately.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        The panel is incomplete, nonfinite, too short, too large or rank deficient, the labels are
        invalid or the minimum is tied.
    RuntimeError
        The numerical result cannot be represented reliably.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[1, 2], [2, 4], [3, 5], [5, 2], [2, 7], [6, 8], [9, 2]]
    >>> len(econ.least_predictable_basket(x, ["a", "b"]))
    2
    """
    ...

def basket_spread(data: MatrixInput, weights: SeriesInput) -> list[float]:
    """Apply fixed signed weights to an aligned pair or basket without refitting.

    Parameters
    ----------
    data : MatrixInput
        One or more finite chronological rows of leg levels in the units assumed by the hedge.
    weights : SeriesInput
        At least two finite signed multipliers in column order with at least one nonzero leg.
        Positive means long for a positive target.

    Returns
    -------
    list[float]
        Uncentered weighted spread levels in row order, without normalization.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Rows or weights are missing, inconsistent, nonfinite, all weights are zero or the work
        limit is exceeded.
    RuntimeError
        The numerical result cannot be represented reliably.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.basket_spread([[5, 2], [8, 3]], [1, -2])
    [1.0, 2.0]
    """
    ...

def spread_scores(training: SeriesInput, holdout: SeriesInput) -> list[float]:
    """Standardize new spreads with frozen training moments.

    Parameters
    ----------
    training : SeriesInput
        Finite nonconstant spread levels used to estimate the mean and population standard
        deviation.
    holdout : SeriesInput
        One or more later levels under the same hedge in matching units, oldest first.

    Returns
    -------
    list[float]
        One dimensionless Z-score per holdout observation, in input order.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Either window is empty, nonfinite or too large, or training dispersion is zero.
    RuntimeError
        The numerical result cannot be represented reliably.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.spread_scores([0, 2], [4, 2, 0])
    [3.0, 1.0, -1.0]
    """
    ...

def rolling_spread_scores(y: SeriesInput, window: int) -> list[float]:
    """Compute spread Z-scores using strictly prior observations.

    Parameters
    ----------
    y : SeriesInput
        Finite consecutive spread levels in constant units, oldest first.
    window : int
        Number of preceding levels in each population mean and standard deviation, at least two and
        shorter than the history. Every window must vary.

    Returns
    -------
    list[float]
        Dimensionless scores in time order starting at zero-based index window. The current level
        never enters its own baseline.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        The history is nonfinite, window length is invalid, a window is constant or work exceeds
        the limit.
    OverflowError
        The window is outside the unsigned integer range.
    RuntimeError
        The numerical result cannot be represented reliably.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.rolling_spread_scores([0, 2, 4, 2, 0], 2)
    [3.0, -1.0, -3.0]
    """
    ...

def band_positions(scores: SeriesInput, entry: float, exit: float) -> list[int]:
    """Generate contrarian target directions from outward Z-score crossings.

    Parameters
    ----------
    scores : SeriesInput
        Nonempty finite chronological Z-scores. The first observation establishes the prior value
        and starts flat.
    entry : float
        Positive finite outer threshold in standard deviations. Cross up to or beyond the positive
        threshold to short, down to or below its negative to go long.
    exit : float
        Nonnegative finite inner threshold strictly below entry. Close shorts at or below exit and
        longs at or above negative exit. No same-row reversal.

    Returns
    -------
    list[int]
        Targets after each observation, +1 long the spread, −1 short and 0 flat. No fills, costs or
        forced final liquidation.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        The scores are empty, nonfinite or too large, or the thresholds violate the stated bounds.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.band_positions([0, 2, 1, 0, -2], 2, 0)
    [0, -1, -1, 0, 1]
    """
    ...

def constrained_basket(x: MatrixInput, spec: BasketSpec) -> BasketFit:
    """Find the least predictable feasible basket on an explicit signed integer grid.

    Parameters
    ----------
    x : MatrixInput
        Consecutive, equally spaced training levels in time order, one column per leg.
        Supply at least 2k + 2 finite rows for k columns in consistent units per leg.
    spec : BasketSpec
        Ordered names and distinct signed grid including zero and both signs. Set positive
        gross_units, absolute max_net_units, max_legs and nonnegative min_std. Each grid unit
        represents 1 / gross_units. Optional max_std bounds response dispersion from above.
        Optional exposures bound linear combinations of weights. Optional turnover limits
        the sum of absolute changes from previous_units, counting both sides.

    Returns
    -------
    BasketFit
        Signed units, unit-gross weights, population spread deviation on all rows after
        the first, one-step R² against all lagged legs, unconstrained lower bound, attained
        exposures, turnover when requested and feasible count. Exact ties favor the
        lexicographically largest holdings in column order.

    Raises
    ------
    TypeError
        The data have an incompatible type or the specification is not a dictionary.
    ValueError
        Data or limits are invalid, a block lacks rank, the grid is infeasible or the
        computation exceeds resource limits.
    RuntimeError
        Dispersion or projection arithmetic cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[1, 2], [2, 4], [3, 5], [5, 2], [2, 7], [6, 8], [9, 2]]
    >>> econ.constrained_basket(
    ...     x,
    ...     {
    ...         "names": ["a", "b"],
    ...         "grid": [-1, 0, 1],
    ...         "gross_units": 2,
    ...         "max_net_units": 0,
    ...         "max_legs": 2,
    ...         "min_std": 0,
    ...     },
    ... )["weights"]
    [0.5, -0.5]
    """
    ...

def partial_cointegration(
    y: SeriesInput, x: SeriesInput, training: int, persistence: SeriesInput, shares: SeriesInput
) -> PartialFit:
    """Fit a Gaussian partial cointegration hedge on a caller-specified parameter grid.

    Parameters
    ----------
    y : SeriesInput
        Finite dependent levels in consistent units at consecutive equally spaced dates, oldest first.
    x : SeriesInput
        Explanatory levels aligned to y, with variation in the formation window.
    training : int
        Formation row count from four through the full sample size. Later observations update only the filter.
    persistence : SeriesInput
        Nonempty grid of candidate transient AR coefficients strictly between −1 and 1.
    shares : SeriesInput
        Nonempty transient shock variance fractions in [0,1]. Zero permits a pure random walk and one a fixed permanent level.

    Returns
    -------
    PartialFit
        Hedge slope, conditional log likelihood, shock scales and sequential permanent and transient components. The first spread initializes the permanent level. Innovations start at row two. Exact ties favor the first candidate.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid inputs, a singular hedge or an unresolved spread variance, or excessive work.
    RuntimeError
        Numerical evaluation cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> fit = econ.partial_cointegration([1, 4, 3, 8, 9, 8, 10, 13], [1, 2, 3, 4, 5, 6, 7, 8], 7, [0.0], [1.0])
    >>> fit["share"]
    1.0
    """
    ...

def vine_scores(x: MatrixInput, names: Sequence[str], training: int) -> VineFit:
    """Fit an ordered Gaussian C-vine with frozen empirical midrank margins.

    Parameters
    ----------
    x : MatrixInput
        Finite observations in chronological rows and fixed units per column, aligned across securities.
    names : Sequence[str]
        Distinct nonempty column names in conditioning order, target last, at least two.
    training : int
        Number of training rows, greater than the column count. Leave at least one later row.

    Returns
    -------
    VineFit
        Tree-ordered partial correlations and conditional probabilities of the last column for held-out rows only. A low probability indicates a relatively low target. Two columns give a bivariate copula.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid inputs, constant margins or a singular training edge, or excessive work.
    RuntimeError
        Numerical evaluation cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [
    ...     [1, 2, 4],
    ...     [2, 4, 3],
    ...     [3, 5, 6],
    ...     [5, 2, 2],
    ...     [2, 7, 8],
    ...     [6, 8, 4],
    ...     [9, 2, 1],
    ...     [4, 8, 7],
    ...     [3, 9, 6],
    ...     [7, 3, 4],
    ...     [8, 7, 3],
    ...     [2, 8, 2],
    ... ]
    >>> names = ["a", "b", "c"]
    >>> len(econ.vine_scores(x, names, 8)["probabilities"])
    4
    """
    ...

def ou_passage(start: float, target: float, mean: float, speed: float, diffusion: float) -> float:
    """Compute mean first hitting time for a continuously monitored Ornstein–Uhlenbeck spread.

    Parameters
    ----------
    start : float
        Finite initial spread level in the same units as the mean.
    target : float
        Finite absorbing spread level in the same units as the initial level.
    mean : float
        Finite long-run equilibrium in spread units.
    speed : float
        Positive mean reversion speed per desired time unit.
    diffusion : float
        Positive diffusion in spread units per square root of time.

    Returns
    -------
    float
        Expected duration in the supplied time unit, zero when already at the target.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid inputs, endpoints beyond 26 diffusion units divided by the square root of speed from equilibrium, or excessive work.
    RuntimeError
        Numerical evaluation cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.ou_passage(1, 1, 0, 1, 1)
    0.0
    """
    ...

def ou_thresholds(mean: float, speed: float, diffusion: float, cost: float) -> OuBands:
    """Optimize a symmetric long-spread renewal cycle under continuous OU monitoring.

    Parameters
    ----------
    mean : float
        Finite long-run equilibrium in spread units.
    speed : float
        Positive mean reversion speed per desired time unit.
    diffusion : float
        Positive diffusion in spread units per square root of time.
    cost : float
        Strictly positive total round-trip cost in spread units per completed cycle.

    Returns
    -------
    OuBands
        Lower entry, upper liquidation, mean cycle time including the flat wait, and net spread units per time unit. Assumes immediate fills and fixed round-trip cost.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid inputs, a nonpositive cost or an optimum outside the supported integration range, or excessive work.
    RuntimeError
        Numerical evaluation cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> round(econ.ou_thresholds(0, 1, 1, 0.5)["exit"], 4)
    0.7786
    """
    ...

def mixed_vine(x: MatrixInput, spec: VineSpec) -> MixedVineFit:
    """Fit a mixed-family C-vine and score the last column given its peers.

    Parameters
    ----------
    x : MatrixInput
        Aligned finite observations in chronological rows, in fixed units per column.
        Use returns or comparable stationary measures. The last column is the target.
    spec : VineSpec
        Unique names in conditioning order, at least two. The training prefix must exceed
        the column count and leave at least one later row. Use selection mode 'per_edge'
        with triangular rows of lengths k-1 down to one, or 'automatic' with distinct
        candidates for training-only AIC. Families include independence, gaussian, student_t,
        frank, clayton and gumbel. Suffix 90 reflects the root, 180 both and 270 the child
        for Clayton and Gumbel. Supply student_df above two exactly when using student_t.

    Returns
    -------
    MixedVineFit
        Fitted edge families and parameters in tree order, training log likelihoods, AIC,
        search boundary flags and conditional CDFs on held-out rows. The search uses
        correlations in [-0.999, 0.999], Clayton in [0, 30], Gumbel in [1, 30] and Frank
        in [-35, 35]. Intermediate probabilities are clipped 1e-12 from the endpoints.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid settings, constant training margins, malformed panel or excessive work.
    RuntimeError
        A likelihood or conditional probability cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [[1, 2, 4], [2, 4, 3], [3, 5, 6], [5, 2, 2], [2, 7, 8], [6, 8, 4]]
    >>> fit = econ.mixed_vine(
    ...     rows,
    ...     {
    ...         "names": ["a", "b", "c"],
    ...         "training": 5,
    ...         "selection": {"mode": "per_edge", "families": [["gaussian", "clayton90"], ["frank"]]},
    ...     },
    ... )
    >>> fit["edges"][1][0]["family"]
    'frank'
    """
    ...

def sparse_basket(x: MatrixInput, spec: SparseSpec) -> SparseFit:
    """Select continuous basket weights by exhaustive or forward subset search.

    Parameters
    ----------
    x : MatrixInput
        Finite chronological formation observations in fixed units per column.
        For k legs supply at least 2k + 2 aligned rows.
    spec : SparseSpec
        Distinct names in column order and max_legs between two and the column count.
        Set search to 'exhaustive' to refit all subsets at every size or 'forward' to
        add one leg greedily to the best pair. Work limits never change the search method.

    Returns
    -------
    SparseFit
        Chosen subsets, counts and fitted variance share at each size, unrestricted lower
        bound and final weights with largest magnitude normalized to +1. Every lagged column
        predicts. There are no turnover or neutrality constraints.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid inputs, rank loss or an unidentified winning direction, or excessive work.
    RuntimeError
        Numerical evaluation cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [
    ...     [1, 2, 4],
    ...     [2, 4, 3],
    ...     [3, 5, 6],
    ...     [5, 2, 2],
    ...     [2, 7, 8],
    ...     [6, 8, 4],
    ...     [9, 2, 1],
    ...     [4, 8, 7],
    ...     [3, 9, 6],
    ...     [7, 3, 4],
    ...     [8, 7, 3],
    ...     [2, 8, 2],
    ... ]
    >>> names = ["a", "b", "c"]
    >>> econ.sparse_basket(x, {"names": names, "max_legs": 2, "search": "exhaustive"})["selected"]
    ['a', 'c']
    """
    ...

def pair_clusters(x: MatrixInput, names: Sequence[str], cutoff: float) -> ClusterFit:
    """Group securities by single linkage on biased sample distance correlation.

    Parameters
    ----------
    x : MatrixInput
        Finite observations in chronological rows and fixed units per column, aligned across securities.
    names : Sequence[str]
        Distinct nonempty column names in panel order, at least two.
    cutoff : float
        Inclusive distance correlation threshold in [0,1]. Supply at least four formation rows.

    Returns
    -------
    ClusterFit
        Symmetric unsigned dependence matrix and zero-based component labels in column order. Chains may link weakly related endpoints.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid inputs, constant training columns, or excessive work.
    RuntimeError
        Numerical evaluation cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [
    ...     [1, 2, 4],
    ...     [2, 4, 3],
    ...     [3, 5, 6],
    ...     [5, 2, 2],
    ...     [2, 7, 8],
    ...     [6, 8, 4],
    ...     [9, 2, 1],
    ...     [4, 8, 7],
    ...     [3, 9, 6],
    ...     [7, 3, 4],
    ...     [8, 7, 3],
    ...     [2, 8, 2],
    ... ]
    >>> names = ["a", "b", "c"]
    >>> econ.pair_clusters(x, names, 0.501)["labels"]
    [0, 1, 0]
    """
    ...

def kernel_residuals(
    x: MatrixInput, names: Sequence[str], training: int, bandwidth: float, penalty: float
) -> list[float]:
    """Fit Gaussian kernel ridge regression on a frozen training prefix.

    Parameters
    ----------
    x : MatrixInput
        Finite observations in chronological rows and fixed units per column, aligned across securities.
    names : Sequence[str]
        Distinct nonempty column names in conditioning order, target last, at least two.
    training : int
        Number of training rows, at least two. Leave one or more later observations.
    bandwidth : float
        Positive Gaussian length scale after population standardization of predictors on training rows.
    penalty : float
        Positive ridge on the kernel diagonal for summed squared errors. The intercept is unpenalized.

    Returns
    -------
    list[float]
        Held-out target minus prediction in target units, one per later row. Contemporaneous predictors must be observed before a residual is available.

    Raises
    ------
    TypeError
        An argument has an incompatible type.
    ValueError
        Invalid inputs, constant predictors or nonpositive hyperparameters, or excessive work.
    RuntimeError
        Numerical evaluation cannot be resolved.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [
    ...     [1, 2, 4],
    ...     [2, 4, 3],
    ...     [3, 5, 6],
    ...     [5, 2, 2],
    ...     [2, 7, 8],
    ...     [6, 8, 4],
    ...     [9, 2, 1],
    ...     [4, 8, 7],
    ...     [3, 9, 6],
    ...     [7, 3, 4],
    ...     [8, 7, 3],
    ...     [2, 8, 2],
    ... ]
    >>> names = ["a", "b", "c"]
    >>> len(econ.kernel_residuals(x, names, 8, 1, 0.1))
    4
    """
    ...
