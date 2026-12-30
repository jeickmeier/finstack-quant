"""Study persistence, form a hedge and score subsequent spread observations.

Keep the hedge and observation units fixed across windows. Numeric inputs must
be complete, unmasked and finite. Supply matrices as observation rows, with
one security per column. Target positions describe signals before execution.

>>> from finstack_quant import econ
>>> spread = econ.basket_spread([[4, 2], [6, 2], [8, 2]], [1, -2])
>>> econ.spread_scores(spread[:2], spread[2:])
[3.0]
"""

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
        At least three consecutive finite levels in common units, equally spaced and oldest first.
    spec : KpssSpec
        Set regression to 'constant' for a fixed mean or 'trend' for a linear trend. The integer
        bandwidth is the largest Bartlett lag in periods, from zero through the level count minus
        one. Zero uses residual variance alone.

    Returns
    -------
    KpssTest
        KPSS statistic, critical values and right-tail probability interpolated between 0.01 and
        0.10. Outside the table, p_value gives the nearest endpoint and p_bound is 'above' or
        'below'. Reject stationarity above the chosen critical value.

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
    - Kwiatkowski, Phillips, Schmidt and Shin (1992). Testing the Null Hypothesis of Stationarity
      Against the Alternative of a Unit Root.
      https://doi.org/10.1016/0304-4076(92)90104-Y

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
        At least four finite levels with varying changes, equally spaced and oldest first. Use log
        prices for continuously compounded changes.
    horizons : Sequence[int]
        One or more distinct integer holding periods measured in observations. Each must be at least
        two and shorter than the number of one-period changes.

    Returns
    -------
    VarianceRatioTest
        Debiased variance ratios in the requested order, heteroskedasticity-robust statistics,
        two-sided p-values and Holm corrections across horizons. A ratio of one is the random-walk
        benchmark.

    Raises
    ------
    TypeError
        Levels or the sequence of integer horizons have incompatible types.
    OverflowError
        A horizon is negative or exceeds the platform's unsigned index range.
    ValueError
        The levels are masked or nonfinite, the horizons are invalid or too costly, increments lack
        variation or a robust standard error is unresolved.
    RuntimeError
        A variance sum or tail probability cannot be computed reliably.

    Sources
    -------
    - Lo and MacKinlay (1987). Stock Market Prices Do Not Follow Random Walks: Evidence From a
      Simple Specification Test.
      https://www.nber.org/papers/w2168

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
        At least eight consecutive finite levels in common units, equally spaced and oldest first.
        The AR(1) model assumes independent innovations and nonexplosive persistence.
    spec : HalfLifeSpec
        Supply an unsigned 32-bit seed for the innovation draws shared across candidates. Set
        replications per candidate (B, at least two, default 999) and equal-tail level in (0, 1 −
        2/(B+1)], default 0.95.

    Returns
    -------
    HalfLifeInterval
        Unrestricted persistence estimate phi, accepted coefficient range on [−1, 1] and shock
        magnitude half-life bounds in sampling periods. The point half-life is unavailable when
        |phi| ≥ 1. If either unit root is accepted, unbounded is true and upper is unavailable.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        The levels are masked, nonfinite, too short or degenerate, coverage is unattainable, work
        exceeds the limit, more than 5% of resamples at a candidate are degenerate or the accepted
        grid is empty.
    RuntimeError
        A constrained simulation or inversion fails numerically.

    Sources
    -------
    - Hansen (1999). The Grid Bootstrap and the Autoregressive Model.
      https://users.ssc.wisc.edu/~behansen/papers/restat_99.pdf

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
        At least four finite levels in common units, consecutive and equally spaced, oldest first.
        The fitted AR(1) coefficient must lie strictly between zero and one.
    time_step : float
        Positive finite elapsed time per observation. For annual parameters use year fractions, for
        example 1/252 for trading-day observations.

    Returns
    -------
    OuFit
        Equilibrium and stationary standard deviation in level units, reversion speed per chosen
        time unit, diffusion in level units per square root of time and half-life in the chosen time
        unit.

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
    - Uhlenbeck and Ornstein (1930). On the Theory of the Brownian Motion.
      https://doi.org/10.1103/PhysRev.36.823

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
        Dependent leg in finite, equally spaced consecutive levels, oldest first. Both legs are
        assumed integrated of order one.
    x : SeriesInput
        One finite hedge-leg level per observation of y on the same dates, in consistent units.
        Swapping the legs changes the fitted relation.
    spec : EngleGrangerSpec
        Use regression 'constant' for an intercept or 'trend' for an intercept and linear trend. Set
        lags to the nonnegative count of lagged residual changes. Zero gives the unaugmented test.
        Leave positive residual degrees of freedom in both steps.

    Returns
    -------
    EngleGrangerTest
        Hedge slope in y units per x unit, deterministic terms, residuals in y units and residual
        unit-root statistic. Small asymptotic MacKinnon p-values favor cointegration. Finite-sample
        critical values extrapolate below 20 first differences.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        A series is masked or nonfinite, lengths differ, regression terms or lags are invalid, a fit
        lacks rank or degrees of freedom, the first fit is exact or work exceeds the limit.
    RuntimeError
        A regression, residual statistic or probability calculation fails numerically.

    Sources
    -------
    - Engle and Granger (1987). Co-Integration and Error Correction: Representation, Estimation,
      and Testing.
      https://doi.org/10.2307/1913236
    - MacKinnon (2010). Critical Values for Cointegration Tests.
      https://ageconsearch.umn.edu/record/273723/files/qed_wp_1227.pdf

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
        Supply two to twelve nonblank names in column order, unique after trimming. Set lags to the
        positive VAR order in levels. Project out one fewer lag of changes and the terms selected by
        regression ('none', 'constant' or 'trend'). Leave at least twice the series count in
        residual degrees of freedom.

    Returns
    -------
    JohansenTest
        Descending eigenvalues with one hedge vector per row in column order, scaled so the largest
        absolute loading becomes +1. Trace and maximum-eigenvalue tests give separate sequential
        rank choices at 5%.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Columns are masked, nonfinite or mislabelled, the lag order is infeasible or the system has
        insufficient rank.
    RuntimeError
        The reduced-rank decomposition fails or a hedge weight or test statistic cannot be
        represented.

    Sources
    -------
    - Johansen (1991). Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian
      Vector Autoregressive Models.
      https://doi.org/10.2307/2938278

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
        For n levels use nonnegative ADF lags, KPSS bandwidth from 0 to n−1, Hurst max_lag from 2 to
        n−2 and distinct nonempty variance-ratio horizons from 2 to n−2, all in periods. Set
        regression to 'constant' or 'trend' for both tests. Supply interval with unsigned 32-bit
        seed, replications (default 999) and level 0.90, 0.95 (default) or 0.99. Coverage sets test
        cutoffs even in trend mode.

    Returns
    -------
    ReversionReport
        Joint ADF and KPSS evidence, Hurst slope and variance ratios. A trend omits the fixed-mean
        AR(1) fit. Persistence of magnitude at least one retains that fit but omits the stationary
        deviation, Z-score, CUSUM and half-life interval. See unavailable for the reason.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        Levels are masked, nonfinite or insufficient for a component test, settings are unsupported
        or work exceeds the limit. A stationary fixed-mean fit needs at least eight levels for the
        interval.
    RuntimeError
        A component test or spread standardization is numerically unresolved.

    Sources
    -------
    - Kwiatkowski, Phillips, Schmidt and Shin (1992). Testing the null hypothesis of stationarity
      against the alternative of a unit root.
      https://doi.org/10.1016/0304-4076(92)90104-Y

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
    """Evaluate a training hedge or supplied weights on a later holdout.

    Parameters
    ----------
    data : MatrixInput
        Observation-by-security matrix of finite consecutive levels. For pairs, the first column is
        the dependent leg. Supply all observations in chronological order.
    spec : SpreadStudySpec
        Supply 2–12 nonblank names unique after trimming in column order and one consecutive
        increasing signed 32-bit period per row in periods. The inclusive train_end ordinal must
        leave a holdout. Set report.regression to 'constant'. The holdout ADF lag count report.lags
        also sets training residual lags for pairs or the Johansen levels order minus one for
        baskets. Optional weights override the estimated hedge without skipping the training test.
        Supply one finite multiplier per column, first nonzero.

    Returns
    -------
    SpreadStudy
        Training cointegration test and signed weights. By default a pair uses [1, −hedge ratio] and
        a basket uses the leading Johansen vector. Both windows use uncentered weighted levels.
        Holdout Z-scores use the training mean and population standard deviation. The separate
        holdout report uses later observations alone.

    Raises
    ------
    TypeError
        The input data have an incompatible type or the specification is not a dictionary.
    ValueError
        The panel, periods, split, weights or settings are invalid, training dispersion is zero, a
        fit is unidentified, a test lacks observations or work exceeds the limit.
    RuntimeError
        A training fit, normalization or holdout diagnostic fails numerically.

    Sources
    -------
    - Engle and Granger (1987). Co-integration and Error Correction: Representation, Estimation,
      and Testing.
      https://ideas.repec.org/a/ecm/emetrp/v55y1987i2p251-76.html
    - Johansen (1991). Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian
      Vector Autoregressive Models.
      https://doi.org/10.2307/2938278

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
    """Tabulate variance ratio tests with one row per horizon in requested order.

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
        At least two finite chronological rows of strictly positive total-return indices including
        reinvested distributions. Each column is rebased to one at its first value.
    names : Sequence[str]
        At least two nonblank security labels in column order, unique after trimming.

    Returns
    -------
    list[list[float]]
        Symmetric matrix of summed squared path differences with both axes in names order and zero
        diagonal. A small distance measures similarity without testing cointegration.

    Raises
    ------
    TypeError
        The panel must contain numeric rows and the labels must be strings.
    ValueError
        The panel is incomplete, nonpositive, nonfinite, too large or has invalid labels.
    RuntimeError
        Rebasing or summing squared differences loses numerical resolution.

    Sources
    -------
    - Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value
      Arbitrage Rule.
      https://www.nber.org/papers/w7032

    docs/REFERENCES.md#econ-finance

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
        Consecutive, equally spaced formation levels in fixed units per column, oldest first. For k
        legs supply at least 2k + 2 finite rows. Both lag and response blocks must have full rank
        after centering.
    names : Sequence[str]
        At least two nonblank security labels in column order, unique after trimming.

    Returns
    -------
    list[float]
        Dense weights in column order and original units, scaled so the largest absolute loading
        becomes +1. The VAR(1) includes an intercept and all lagged columns. Check stationarity and
        exposures separately.

    Raises
    ------
    TypeError
        The panel must contain numeric rows and the labels must be strings.
    ValueError
        The panel is incomplete, nonfinite, too short, too large or rank deficient, the labels are
        invalid or the minimum is tied.
    RuntimeError
        The projection or conversion back to original hedge units cannot be resolved.

    Sources
    -------
    - Cuturi and d’Aspremont (2013). Mean Reversion with a Variance Threshold.
      https://proceedings.mlr.press/v28/cuturi13.html

    docs/REFERENCES.md#econ-finance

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
        The panel must contain numeric rows and the weights must be a numeric vector.
    ValueError
        Rows or weights are missing, inconsistent, nonfinite, all weights are zero or the work
        limit is exceeded.
    RuntimeError
        A weighted sum is outside the representable range.

    Sources
    -------
    - Cuturi and d’Aspremont (2013). Mean Reversion with a Variance Threshold.
      https://proceedings.mlr.press/v28/cuturi13.html

    docs/REFERENCES.md#econ-finance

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
        At least two finite spread levels with positive dispersion. The reference variance divides
        by the full training count.
    holdout : SeriesInput
        One or more later finite levels under the same hedge in matching units, oldest first. These
        observations never update the reference moments.

    Returns
    -------
    list[float]
        One dimensionless Z-score per holdout observation, in input order.

    Raises
    ------
    TypeError
        Training and holdout must be numeric vectors.
    ValueError
        Either window is empty, nonfinite or too large, or training dispersion is zero.
    RuntimeError
        The training scale or a holdout Z-score is unrepresentable.

    Sources
    -------
    - Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value
      Arbitrage Rule.
      https://www.nber.org/papers/w7032

    docs/REFERENCES.md#econ-finance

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
        The levels must be numeric and the window must be an integer.
    ValueError
        The history is nonfinite, window length is invalid, a window is constant or work exceeds
        the limit.
    OverflowError
        The window is outside the unsigned integer range.
    RuntimeError
        A trailing scale or Z-score is unrepresentable.

    Sources
    -------
    - Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value
      Arbitrage Rule.
      https://www.nber.org/papers/w7032

    docs/REFERENCES.md#econ-finance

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
        threshold to short, down to or below its negative to go long. While flat only the crossed
        threshold matters. With entry 2, a jump from -3 to +2 qualifies for a short target.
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
        The scores must be a numeric vector and the thresholds must be real numbers.
    ValueError
        The scores are empty, nonfinite or too large, or the thresholds violate the stated bounds.

    Sources
    -------
    - Gatev, Goetzmann and Rouwenhorst (1999). Pairs Trading: Performance of a Relative Value
      Arbitrage Rule.
      https://www.nber.org/papers/w7032

    docs/REFERENCES.md#econ-finance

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
        List nonblank names unique after trimming in column order. Set gross_units to the positive
        sum of absolute holdings. The shared grid must include zero and both signs, with distinct
        integers of magnitude at most gross_units. Set max_net_units from zero to gross_units and
        max_legs from two to the column count. Set nonnegative min_std and optional max_std in
        unannualized spread units. Optional exposures impose inclusive lower and upper bounds on
        loadings weighted by unit-gross weights. Optional turnover.max_units caps absolute changes
        from turnover.previous_units summed over both sides. Supply one loading and previous holding
        per leg when applicable.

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

    Sources
    -------
    - Cuturi and d’Aspremont (2013). Mean Reversion with a Variance Threshold.
      https://proceedings.mlr.press/v28/cuturi13.html

    docs/REFERENCES.md#econ-finance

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
        One finite explanatory level per observation of y, with variation in the formation window.
    training : int
        Integer formation row count from four through the full sample size. Later observations
        update only the filter.
    persistence : SeriesInput
        Nonempty grid of candidate transient AR coefficients strictly between −1 and 1.
    shares : SeriesInput
        Nonempty grid of transient fractions of shock variance in [0, 1]. Zero gives a pure random
        walk with reported persistence zero. One gives a fixed permanent level.

    Returns
    -------
    PartialFit
        Slope beta in y units per x unit, training log likelihood, shock scales and filtered
        components of y − beta × x on every row. The first spread initializes the permanent level,
        with transient level zero. Innovations start at row two. Exact ties favor the first
        candidate in persistence then share order.

    Raises
    ------
    TypeError
        Levels and both grids must be numeric vectors and training must be an integer.
    OverflowError
        The training count is negative or exceeds the platform’s unsigned index range.
    ValueError
        Levels are incomplete, nonfinite or misaligned, the prefix or grids are invalid, a hedge is
        singular, spread variance is unresolved or the search exceeds resource limits.
    RuntimeError
        The fitted slope, likelihood, scale or filter updates cannot be represented reliably.

    Sources
    -------
    - Clegg and Krauss (2018). Pairs Trading with Partial Cointegration.
      https://doi.org/10.1080/14697688.2017.1370122

    docs/REFERENCES.md#econ-finance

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
        Aligned chronological rows of finite returns or comparable stationary measures, in fixed
        units per column. Each training column must vary. The final column is the target.
    names : Sequence[str]
        At least two nonblank labels unique after trimming, in conditioning order with the target
        last.
    training : int
        Integer prefix length for estimating empirical margins and dependence. It must exceed the
        column count and leave at least one later row.

    Returns
    -------
    VineFit
        Triangular partial correlations linking each root to all later columns, conditional on
        earlier roots. Each holdout row receives one conditional CDF value. A low value indicates a
        low target given its peers. Two columns give a bivariate copula.

    Raises
    ------
    TypeError
        The panel must contain numeric rows, labels must be strings and training must be an integer.
    OverflowError
        The training count is negative or exceeds the platform’s unsigned index range.
    ValueError
        The panel, names or split are invalid, a training margin is constant, a conditional edge is
        singular or the fit exceeds resource limits.
    RuntimeError
        A normal score, partial correlation or conditional probability cannot be resolved.

    Sources
    -------
    - Aas, Czado, Frigessi and Bakken (2009). Pair-Copula Constructions of Multiple Dependence.
      https://doi.org/10.1016/j.insmatheco.2007.02.001

    docs/REFERENCES.md#econ-finance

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
        Finite absorbing level in spread units, above or below the starting level. Equal endpoints
        give zero. Otherwise both endpoints must lie within 26 × diffusion / sqrt(speed) of the
        mean.
    mean : float
        Finite long-run equilibrium in spread units.
    speed : float
        Finite positive mean-reversion rate per chosen time unit. A rate per year gives durations in
        years.
    diffusion : float
        Finite positive instantaneous volatility in spread units per square root of the same time
        unit. Use the fitted diffusion coefficient, distinct from the stationary spread deviation.

    Returns
    -------
    float
        Expected duration in the supplied time unit, zero when already at the target.

    Raises
    ------
    TypeError
        The levels, speed and diffusion must be real numbers.
    ValueError
        An input is nonfinite, speed or diffusion is nonpositive or unequal endpoints exceed the
        integration range.
    RuntimeError
        The diffusion scale, passage integral or expected duration is unresolved.

    Sources
    -------
    - Bertram (2010). Analytic Solutions for Optimal Statistical Arbitrage Trading.
      https://doi.org/10.1016/j.physa.2010.01.045

    docs/REFERENCES.md#econ-finance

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
        Finite positive mean-reversion rate per chosen time unit. A rate per year gives durations in
        years.
    diffusion : float
        Finite positive instantaneous volatility in spread units per square root of the same time
        unit. Use the fitted diffusion coefficient, distinct from the stationary spread deviation.
    cost : float
        Finite positive total cost for one round trip in spread units, including entry and
        liquidation.

    Returns
    -------
    OuBands
        Absolute entry below the mean and liquidation above it, mean cycle time including the flat
        wait for reentry and net spread units earned per time unit. Assumes immediate fills and
        fixed round-trip cost.

    Raises
    ------
    TypeError
        The equilibrium, speed, diffusion and cost must be real numbers.
    ValueError
        An input is nonfinite, speed, diffusion or cost is nonpositive or the optimal half-width
        exceeds 26 × diffusion / sqrt(speed).
    RuntimeError
        The optimal width, distinct entry and exit levels, cycle time or reward rate cannot be
        resolved.

    Sources
    -------
    - Bertram (2010). Analytic Solutions for Optimal Statistical Arbitrage Trading.
      https://doi.org/10.1016/j.physa.2010.01.045

    docs/REFERENCES.md#econ-finance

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
        Supply at least two nonblank names unique after trimming in conditioning order, target last.
        The training prefix must exceed the column count and leave a holdout. Set selection.mode to
        'per_edge' for triangular families of lengths k−1 down to one or 'automatic' with a nonempty
        list of distinct families for training-only AIC. Ties favor the first listed. Choose
        independence, gaussian, student_t, frank, clayton or gumbel. For Clayton and Gumbel suffix
        90 reflects the root, 180 both and 270 the child. Supply finite student_df above two exactly
        when requesting student_t.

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
        Supply numeric rows and a dictionary with JSON-compatible fields.
    ValueError
        The panel, names, training split, family layout or Student degrees of freedom are invalid,
        training margins are constant or the fit exceeds resource limits.
    RuntimeError
        A likelihood or conditional probability cannot be resolved.

    Sources
    -------
    - Aas, Czado, Frigessi and Bakken (2009). Pair-Copula Constructions of Multiple Dependence.
      https://doi.org/10.1016/j.insmatheco.2007.02.001

    docs/REFERENCES.md#econ-finance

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
        List nonblank names unique after trimming in column order and set max_legs from two through
        the column count. Set search to 'exhaustive' to refit all subsets at every size or 'forward'
        to greedily add one leg at a time to the best pair.

    Returns
    -------
    SparseFit
        Subsets, counts and fitted variance shares by size, unrestricted lower bound and final
        weights in column order. Excluded legs receive zero and the largest absolute loading becomes
        +1. All lagged columns predict the basket. No turnover or neutrality limits apply.

    Raises
    ------
    TypeError
        Supply numeric rows and a dictionary with JSON-compatible fields.
    ValueError
        The panel, labels, support size or search mode are invalid, lag or response blocks lack
        rank, the winning direction is unidentified or the search exceeds resource limits.
    RuntimeError
        The projection, fitted variance share or final hedge weights cannot be resolved.

    Sources
    -------
    - d’Aspremont (2007). Identifying Small Mean Reverting Portfolios.
      https://arxiv.org/abs/0708.3048

    docs/REFERENCES.md#econ-finance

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
        At least four aligned formation rows of finite observations, in fixed units per column. Each
        column must vary.
    names : Sequence[str]
        At least two nonblank security labels in column order, unique after trimming.
    cutoff : float
        Minimum distance correlation in [0, 1] for a direct link. Equality counts. Zero connects
        every pair.

    Returns
    -------
    ClusterFit
        Symmetric unsigned dependence matrix and zero-based component labels in column order. Chains
        can connect endpoints whose dependence is below the cutoff.

    Raises
    ------
    TypeError
        Supply numeric rows, string labels and a real threshold.
    ValueError
        The panel or labels are invalid, a column is constant, the cutoff is outside [0, 1] or the
        distance matrices exceed resource limits.
    RuntimeError
        A normalized distance matrix or correlation cannot be resolved.

    Sources
    -------
    - Székely, Rizzo and Bakirov (2007). Measuring and Testing Dependence by Correlation of
      Distances.
      https://doi.org/10.1214/009053607000000505

    docs/REFERENCES.md#econ-finance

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
        Aligned chronological rows of finite observations in fixed units per column. Every predictor
        must vary during training. The last column is the response.
    names : Sequence[str]
        At least two nonblank labels unique after trimming, predictors first and response last.
    training : int
        Number of initial rows used for scaling and fitting, at least two. Leave one or more later
        rows for evaluation.
    bandwidth : float
        Positive Gaussian length scale after population standardization of predictors on training rows.
    penalty : float
        Positive ridge on the kernel diagonal for summed squared errors. The intercept is unpenalized.

    Returns
    -------
    list[float]
        Held-out target minus prediction in target units, one per later row. Contemporaneous
        predictors and target must be observed before a residual is available.

    Raises
    ------
    TypeError
        Supply numeric rows, string labels, an integer training count and real bandwidth and
        penalty.
    OverflowError
        The training count is negative or exceeds the platform’s unsigned index range.
    ValueError
        The panel, names or split are invalid, a training predictor is constant, bandwidth or
        penalty is nonfinite or nonpositive, or the kernel fit exceeds resource limits.
    RuntimeError
        The penalty is too small to change the kernel diagonal, the linear solve fails or a
        prediction is unrepresentable.

    Sources
    -------
    - Saunders, Gammerman and Vovk (1998). Ridge Regression Learning Algorithm in Dual Variables.
      https://eprints.soton.ac.uk/258942/1/Dualrr_ICML98.pdf

    docs/REFERENCES.md#econ-finance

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
