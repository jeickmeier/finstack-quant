"""Python declarations for the spreads.rs spread and persistence diagnostics."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from collections.abc import Sequence

from finstack_quant.econ._results import SpreadStudy
from finstack_quant._wire.econ import (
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
