"""Stub declarations mirroring ``finstack-quant-py/src/bindings/features/transforms.rs``."""

from __future__ import annotations

from finstack_quant.features import ExposureColumns, FactorColumns, KeyColumn, TransformParams, ValueColumn
from finstack_quant.features._ops import CrossSectionalOp, PairwiseOp, TimeSeriesOp
from finstack_quant.features._panel import PanelTransformResult

def transform_timeseries(
    values: ValueColumn,
    entity: KeyColumn,
    order: KeyColumn,
    op: str | TimeSeriesOp,
    params: TransformParams | None = None,
) -> list[float | None]:
    """
    Transform a panel value column within each entity over time.

    The input is a flat panel column. Rows are grouped by ``entity``, sorted by
    ``order`` within each group, transformed, and returned in the original input
    order. ``order`` is lexicographic; use ISO-8601 for calendar chronology.
    ``window`` spans rows, including missing rows; ``min_periods`` counts
    finite observations within that window and must not exceed ``window``.
    ``periods``, ``half_life``, and EWMA ``span`` use finite observation time.
    Aggregates may emit at missing current rows; current-value transforms
    require finite current inputs. NaN and infinities are treated as missing.
    Non-finite calculation results raise ``ValueError`` on every entry point.

    Parameters
    ----------
    values : list[float | None]
        Numeric input column. ``None`` represents missing data.
    entity : KeyColumn
        Entity key for each row; length must match ``values``.
    order : KeyColumn
        Sort key for each row within an entity; length must match
        ``values``. Ties preserve input order. Aware datetimes normalize to
        UTC at fixed nanosecond precision; naive datetimes retain wall time.
        Use only strings, dates, naive datetimes or aware datetimes in any
        one key column. Mixing them raises ``ValueError``. Opaque strings
        require a consistent timezone and precision for chronological order.
    op : str or TimeSeriesOp
        Operation name or matching TimeSeriesOp value. Supported names are ``"returns"``,
        ``"log_returns"``, ``"diff"``, ``"lag"``,
        ``"rolling_mean"``, ``"rolling_sum"``, ``"rolling_std"``,
        ``"rolling_min"``, ``"rolling_max"``, ``"rolling_zscore"``,
        ``"rolling_robust_zscore"``,
        ``"rolling_rank"``, ``"rolling_quantile"``, ``"rolling_skew"``,
        ``"rolling_kurtosis"``, ``"rolling_slope"``,
        ``"rolling_sharpe"``, ``"rolling_winsorize"``, ``"drawdown"``,
        ``"hampel_filter"``, ``"exponential_decay_weights"``,
        ``"ewma_mean"``, ``"ewma_vol"``, and ``"ewma_zscore"``.
    params : TransformParams or None
        Optional operation parameters:
        ``periods`` for ``returns``, ``log_returns``, ``diff``, and
        ``lag`` (default ``1``); ``window`` and ``min_periods`` for
        rolling operations (defaults ``1`` and ``window``); optional
        ``risk_free`` for ``rolling_sharpe`` (default ``0.0``, same units
        as the return series, no annualization); required
        finite pandas ``span >= 1`` for EWMA operations (not a
        RiskMetrics ``lambda``); required positive finite ``half_life``
        for ``exponential_decay_weights``.

    Returns
    -------
    list[float | None]
        Output column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    TypeError
        If ``op`` is neither a string nor a TimeSeriesOp value, including
        an enum from another operation family.
    ValueError
        If lengths differ, ``op`` is unsupported, or params are
        malformed. Counts must be in 1 through 4294967295. EWMA operations require
        a finite ``span >= 1``.

    Notes
    -----
    ``returns`` and ``log_returns`` return ``None`` when the prior value is
    missing or zero. ``rolling_std`` and
    ``rolling_zscore`` use sample standard deviation and require at least
    two finite observations. ``ewma_mean``, ``ewma_vol``, and
    ``ewma_zscore`` expect a **return** series and share one pandas
    ``adjust=False`` centered-variance recursion. The first finite
    observation has vol and z-score ``None``. After two finite rows,
    constant series have volatility and z-score ``0.0``. Variance is biased, equivalent
    to ``adjust=False, ignore_na=True, bias=True`` on observed rows. Missing
    rows skip without decaying. Rolling slope is measured per row position,
    retaining missing-row gaps. ``rolling_sharpe`` is a period feature
    ``(mean - risk_free) / sample_std`` on returns, not the annualized
    ``analytics`` / GIPS Sharpe. ``risk_free`` defaults to ``0.0`` in the
    same units as the return series.

    ``rolling_zscore`` and ``ewma_zscore`` count the current value in their own
    mean and deviation, which caps the score. With ``n`` values
    ``rolling_zscore`` cannot pass ``(n - 1) / sqrt(n)``: 2.04 for 6 values, and
    a score of 3 needs at least 11. ``ewma_zscore`` cannot pass
    ``sqrt((1 - alpha) / alpha)`` with ``alpha = 2 / (span + 1)``: 1.58 at span
    6. ``rolling_robust_zscore`` has no cap. It measures the current value from
    the median of the window in median absolute deviations, scaled to match the
    standard deviation of normal data. It needs two finite values, gives ``0.0``
    for a constant window, and ``None`` when more than half of a varying window
    holds one value, as for the daily changes of a rarely marked bond.

    ``drawdown`` takes a **level**
    series; the ``analytics`` drawdown takes **returns**.

    Examples
    --------
    >>> from finstack_quant.features import transform_timeseries
    >>> transform_timeseries([1.0, 3.0, 6.0], ["A"] * 3, ["1", "2", "3"], "diff")
    [None, 2.0, 3.0]
    """
    ...

def transform_cross_sectional(
    values: ValueColumn,
    time_key: KeyColumn,
    op: str | CrossSectionalOp,
    params: TransformParams | None = None,
    *,
    groups: KeyColumn | None = None,
) -> list[float | None]:
    """
    Transform a panel value column across entities at each timestamp.

    Rows are partitioned by ``time_key`` (or ``(time_key, groups)`` when
    ``groups`` is supplied) and the selected operation is applied
    independently within each partition. Results are returned in the original
    input order. ``None`` and non-finite numeric values are skipped.

    Parameters
    ----------
    values : list[float | None]
        Numeric input column. ``None`` represents missing data.
    time_key : KeyColumn
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Use only
        strings, dates, naive datetimes or aware datetimes in any one key
        column. Mixing them raises ``ValueError``. Strings stay opaque.
    op : str or CrossSectionalOp
        Operation name or matching CrossSectionalOp value. Supported names are ``"zscore"``, ``"rank"``,
        ``"percentile_rank"``, ``"quantile_bucket"``, ``"demean"``,
        ``"robust_zscore"``, ``"minmax_scale"``, ``"clip"``,
        ``"clip_by_sigma"``,
        ``"normal_score_transform"``, ``"long_short_weights"``,
        ``"cap_weights"``,
        ``"fill_missing"``, ``"is_finite"``, ``"nan_mask"``, and
        ``"winsorize"``.
    params : TransformParams or None
        Optional operation parameters. ``quantile_bucket`` accepts
        ``buckets``; ``clip`` accepts explicit ``lower`` and ``upper``;
        ``clip_by_sigma`` accepts ``sigma``; ``winsorize`` accepts ``lower``
        and ``upper`` quantile
        probabilities; ``cap_weights`` accepts a final weight cap ``max_abs``
        (default 1.0, must satisfy ``0 < max_abs <= 1``);
        ``fill_missing`` accepts ``value``.
    groups : KeyColumn or None, keyword-only
        Optional secondary partition key combined with ``time_key``; when
        supplied, length must match ``values`` and strings stay opaque like
        ``time_key``.

    Returns
    -------
    list[float | None]
        Output column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    TypeError
        If ``op`` is neither a string nor a CrossSectionalOp value, including
        an enum from another operation family.
    ValueError
        If lengths differ, ``op`` is unsupported, params are
        malformed, explicit clip bounds are inverted, ``sigma`` is
        negative, or quantile bounds do not satisfy
        ``0 <= lower <= upper <= 1``, a final weight cap is infeasible,
        or arithmetic produces a non-finite result.

    Notes
    -----
    ``zscore`` uses population standard deviation and returns ``0.0`` for
    finite rows when the partition is constant. Signed zeros always tie.
    ``rank`` returns percentile ranks in ``[0, 1]``; ties share the lowest
    tied rank and a single finite row maps to ``0.0``. ``percentile_rank``
    returns open-interval ranks using average tied positions. ``cap_weights``
    retains demeaned-signal signs, allocates gross 0.5 to each side, and
    redistributes capped exposure proportionally within each side. A side
    with insufficient capacity raises ``ValueError``. Constant signals give
    zero weights; other feasible partitions have zero net and unit gross.

    Examples
    --------
    >>> from finstack_quant.features import transform_cross_sectional
    >>> transform_cross_sectional([1.0, 2.0, 3.0], ["2026-01-01"] * 3, "rank")
    [0.0, 0.5, 1.0]
    >>> transform_cross_sectional(
    ...     [1.0, 3.0, 10.0, 14.0],
    ...     ["2026-01-01"] * 4,
    ...     "zscore",
    ...     groups=["tech", "tech", "finance", "finance"],
    ... )
    [-1.0, 1.0, -1.0, 1.0]
    """
    ...

def combine_columns(
    columns: ExposureColumns,
    params: TransformParams | None = None,
) -> list[float | None]:
    """
    Average several aligned columns into one signal, row by row.

    Each row gives ``sum(w * x) / sum(|w|)`` over the columns present on it.
    With no gaps and weights whose sizes add up to 1, this is the plain weighted
    sum. When a column is missing on a row, its weight leaves the divisor too,
    so the other columns keep their proportions. The columns should share a
    scale: standardize raw measures first, for example with
    ``transform_cross_sectional(..., "zscore")``.

    Parameters
    ----------
    columns : list[list[float | None]] or DataFrame
        Columns of equal length, as a sequence of columns or a pandas, Polars
        or Arrow table. ``None``, NaN and infinities are missing.
    params : TransformParams or None
        Optional parameters. ``weights`` is a list with one finite number per
        column, in column order (default: 1 each). Only their proportions
        matter. A negative weight flips its column's sign, and a column with
        weight zero is ignored, gaps included. ``min_count`` is how many columns
        with a nonzero weight a row needs (default: all of them); a row with
        fewer is ``None``.

    Returns
    -------
    list[float | None]
        Weighted average for each row, in the units of the columns.

    Raises
    ------
    ValueError
        If there is no column, column lengths differ, ``weights`` does not match
        the columns or is all zero, ``min_count`` exceeds the number of columns
        with a nonzero weight, or another parameter is unknown or malformed.
    TypeError
        If ``columns`` is not a table or a sequence of numeric columns.

    Examples
    --------
    >>> from finstack_quant.features import combine_columns
    >>> value, momentum, leverage = [1.0, -0.5, None], [0.5, None, 1.5], [-2.0, 1.0, -1.0]
    >>> signal = combine_columns(
    ...     [value, momentum, leverage],
    ...     {"weights": [0.4, 0.4, -0.2], "min_count": 2},
    ... )
    >>> [round(score, 3) for score in signal]
    [1.0, -0.667, 1.333]
    """
    ...

def neutralize(
    values: ValueColumn,
    time_key: KeyColumn,
    exposures: ExposureColumns,
    params: TransformParams | None = None,
    *,
    groups: KeyColumn | None = None,
    weights: ValueColumn | None = None,
) -> list[float | None]:
    """
    Remove what exposures and groups explain, by least squares on each date.

    On each date ``values`` is regressed on the exposure columns and the
    residuals are returned: the part of a spread that duration does not explain,
    for example. ``groups`` gives every group present its own level, so sector
    and duration are removed together. ``weights`` sets how much each row counts
    in the fit.

    Rows without a value, an exposure or a positive weight are left out and give
    ``None``. A date with no usable row, such as one before a rolling exposure
    starts, stays ``None`` throughout.

    Parameters
    ----------
    values : list[float | None]
        Signal column to neutralize. ``None`` represents missing data.
    time_key : KeyColumn
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Use only
        strings, dates, naive datetimes or aware datetimes in any one key
        column. Mixing them raises ``ValueError``. Strings stay opaque.
    exposures : list[list[float | None]]
        Exposure columns, each aligned to ``values`` (same length and
        row order). May be empty when ``groups`` or the intercept is fitted.
    params : TransformParams or None
        Optional parameters. ``fit_intercept`` (default ``True``) adds an
        intercept term to the regression. ``output`` selects ``"residual"``
        (default) or ``"zscore"``, which divides the residuals by their
        population standard deviation on the date and requires
        ``fit_intercept=True``.
    groups : KeyColumn or None, keyword-only
        Group label for each row, such as a sector. Needs
        ``fit_intercept=True``. A name alone in its group on a date gets a
        residual of zero, up to rounding.
    weights : ValueColumn or None, keyword-only
        Nonnegative regression weight for each row, such as issue size, on any
        common scale. They are not positions. ``None`` counts rows equally. A
        row with a zero or missing weight gives ``None``. Cannot be combined
        with ``output="zscore"``: a weighted fit makes the weighted mean of the
        residuals zero, not their plain mean.

    Returns
    -------
    list[float | None]
        Residual (or z-scored residual) column aligned to ``values``. The output
        length always matches the input length.

    Raises
    ------
    ValueError
        If lengths differ, a weight is negative, params are malformed,
        ``fit_intercept=False`` is combined with ``output="zscore"``, ``groups``
        or empty ``exposures``, ``weights`` is combined with
        ``output="zscore"``, or a requested result cannot be represented.
        Standardized output does not require the raw residuals to fit in
        binary64. The design may have at most 16,000,000 entries (complete
        rows times fitted terms, including group levels). Also if a date
        has too few usable rows for its terms, an exposure that is constant
        inside every group, or weights so far apart that the ratio of the
        smallest to the largest rounds to zero; the error names the
        ``time_key``.
    RuntimeError
        If the least-squares solver does not converge.

    Notes
    -----
    Each group takes one term per date, so thin dates fail: five names in five
    sectors leave nothing to fit an exposure on. Drop such dates first.

    Each date has its own slopes. For one slope over all dates, with standard
    errors, use :func:`finstack_quant.econ.fixed_effects`.

    Under ``output="residual"``, representable raw residuals are preserved
    directly without per-row exact-fit clamping. Under ``output="zscore"``, an
    exact linear fit gives ``0.0`` instead of amplified rounding noise.

    Examples
    --------
    >>> from finstack_quant.features import neutralize
    >>> residuals = neutralize([1.0, 2.0, 2.0, 4.0], ["2026-01-01"] * 4, [[0.0, 1.0, 0.0, 1.0]])
    >>> [round(value, 3) for value in residuals]
    [-0.5, -1.0, 0.5, 1.0]

    Remove sector and duration together, counting large issues more:

    >>> residuals = neutralize(
    ...     [100.0, 130.0, 150.0, 200.0, 215.0, 260.0],
    ...     ["2026-01-31"] * 6,
    ...     [[2.0, 4.0, 6.0, 3.0, 5.0, 7.0]],
    ...     groups=["bank", "bank", "bank", "energy", "energy", "energy"],
    ...     weights=[1.0, 1.0, 1.0, 2.0, 1.0, 1.0],
    ... )
    >>> [round(value, 2) for value in residuals]
    [0.44, 3.33, -3.77, 1.58, -10.53, 7.37]
    """
    ...

def transform_timeseries_pairwise(
    values: ValueColumn,
    other: ValueColumn,
    entity: KeyColumn,
    order: KeyColumn,
    op: str | PairwiseOp,
    params: TransformParams | None = None,
) -> list[float | None]:
    """
    Transform two panel columns per entity with a pairwise operation.

    Rows are grouped by ``entity`` and sorted by ``order`` within each group.
    ``order`` is lexicographic; use ISO-8601 for calendar chronology. Only
    complete finite pairs count, and no parameter counts calendar days.

    The rolling operations use the pairs within the trailing ``window`` rows,
    including missing rows. ``min_periods <= window`` counts complete pairs.
    A missing current row can receive an estimate if enough pairs remain.
    ``"ewma_corr"`` uses every pair so far and leaves incomplete rows missing.

    Parameters
    ----------
    values : list[float | None]
        Response for beta. ``None`` and nonfinite values in either column
        make the pair missing.
    other : list[float | None]
        Regressor for beta. Row order and length must match ``values``.
    entity : KeyColumn
        Entity key for each row; length must match ``values``.
    order : KeyColumn
        Sort key for each row within an entity; length must match
        ``values``. Ties preserve input order. Aware datetimes normalize to
        UTC at fixed nanosecond precision; naive datetimes retain wall time.
        Use only strings, dates, naive datetimes or aware datetimes in any
        one key column. Mixing them raises ``ValueError``. Opaque strings
        require a consistent timezone and precision for chronological order.
    op : str or PairwiseOp
        Operation name or matching PairwiseOp value. Supported names are ``"rolling_cov"``,
        ``"rolling_corr"``, ``"rolling_beta"``, and ``"ewma_corr"``.
    params : TransformParams or None
        Optional parameters. For rolling operations, ``window`` (default ``1``)
        and ``min_periods`` (default ``window``) bound the trailing window. For
        ``"ewma_corr"``, ``span`` counts pairs (required, at least ``1``) and
        ``min_periods`` counts pairs through the current row (default ``span``,
        rounded up). Explicit counts must be integers from 1 to 4,294,967,295.

    Returns
    -------
    list[float | None]
        Output column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    TypeError
        If a key has an unsupported type or ``op`` is neither a string nor a
        PairwiseOp value.
    ValueError
        If lengths differ, a key column mixes representations, a timestamp
        cannot be represented, the operation or parameters are invalid, or a
        computed statistic is outside the representable range.

    Notes
    -----
    At least two paired finite observations are always required, regardless
    of ``min_periods``.

    ``"rolling_cov"`` divides the centered product sum by n − 1 and returns
    zero for a constant side. ``"rolling_beta"`` is the slope of ``values``
    on ``other``, in response units per regressor unit. A constant regressor
    gives ``None``. A constant response with a varying regressor gives zero.
    :func:`rolling_regression` fits several factors together.

    Both correlation operations return ``None`` for zero dispersion on either
    side, including at EWMA span 1. Two pairs with positive dispersion on
    both sides give 1 or −1 once the minimum count is met.

    ``"ewma_corr"`` weights pairs by age with ``alpha = 2 / (span + 1)``, so a
    RiskMetrics decay of 0.94 is ``span`` 32.3. It removes both means, unlike the
    RiskMetrics formula, and equals pandas ``ewm(span=..., adjust=False).corr()``
    on the complete pairs. A row with a missing side is skipped and stays
    ``None``. For two unrelated series at span 60 the average size of the
    result is 0.36 after 10 pairs and 0.14 after 60, against 0.10 in the
    long run. For a forecast use
    :func:`finstack_quant.econ.dcc`.

    Examples
    --------
    >>> from finstack_quant.features import transform_timeseries_pairwise
    >>> beta = transform_timeseries_pairwise(
    ...     [1.0, 2.0, 3.0],
    ...     [1.0, 2.0, 4.0],
    ...     ["A"] * 3,
    ...     ["1", "2", "3"],
    ...     "rolling_beta",
    ...     {"window": 3, "min_periods": 3},
    ... )
    >>> [None if value is None else round(value, 3) for value in beta]
    [None, None, 0.643]
    """
    ...

def rolling_regression(
    values: ValueColumn,
    factors: FactorColumns,
    entity: KeyColumn,
    order: KeyColumn,
    params: TransformParams | None = None,
) -> PanelTransformResult:
    """
    Fit a regression on named factors over a trailing window, entity by entity.

    Rows are grouped by ``entity`` and sorted by ``order``. Each row gets the
    equal-weighted OLS fit of ``values`` on the factors over the last ``window``
    rows of its entity, using the complete rows among them.

    Parameters
    ----------
    values : ValueColumn
        Dependent observations, such as returns. ``None`` and NaN are missing.
    factors : FactorColumns
        Factors by name, each aligned to ``values``: a pandas, polars or Arrow
        table, or a ``dict`` of columns. A name must not be blank, ``"values"``
        or repeated.
    entity : KeyColumn
        Entity key for each row; a window does not cross entities.
    order : KeyColumn
        Sort key for each row within an entity; length must match
        ``values``. Ties preserve input order. Aware datetimes normalize to
        UTC at fixed nanosecond precision; naive datetimes retain wall time.
        Use only strings, dates, naive datetimes or aware datetimes in any
        one key column. Mixing them raises ``ValueError``. Opaque strings
        require a consistent timezone and precision for chronological order.
    params : TransformParams or None
        Optional parameters: ``window`` in rows (default ``1``),
        ``min_periods`` in complete rows (default ``window``, and no larger)
        and ``fit_intercept`` (default ``True``).

    Returns
    -------
    PanelTransformResult
        Columns aligned to ``values``: ``intercept`` (unless
        ``fit_intercept=False``), ``beta_<name>`` for each factor in the order
        given, ``r_squared`` and ``residual``. A beta is in units of ``values``
        per unit of its factor. ``r_squared`` is measured about the mean, or
        about zero without an intercept, and is missing when the window's
        values do not vary, or without an intercept when they are all zero.
        ``residual`` is the row's own value less its fitted
        value; the row is part of its own fit.

    Raises
    ------
    TypeError
        If ``factors`` is neither a table nor a ``dict`` with ``str`` names.
    ValueError
        If lengths differ, a factor name is blank, reserved or repeated,
        ``factors`` is empty with ``fit_intercept=False``, params are malformed,
        or an output cannot be represented. A fit exceeding 16,000,000 design
        entries (complete rows times coefficients) fails the entire call.
    RuntimeError
        If the solver does not converge.

    Notes
    -----
    A window with fewer than ``min_periods`` complete rows, fewer rows than
    coefficients or collinear factors is missing in every column. That is
    intentional and unlike :func:`neutralize`, which fails the call. The betas
    and ``r_squared`` are also given at a row whose own data are missing, as
    long as its window can be fitted; ``residual`` is not.

    For one factor, ``"rolling_beta"`` in :func:`transform_timeseries_pairwise`
    gives the same beta in about a fifth of the time. For one series without
    gaps, :func:`finstack_quant.econ.rolling_linear` adds standard errors and
    confidence limits.

    Examples
    --------
    >>> from finstack_quant.features import rolling_regression
    >>> fit = rolling_regression(
    ...     [1.0, 2.0, 5.0],
    ...     {"market": [0.0, 1.0, 2.0]},
    ...     ["A"] * 3,
    ...     ["1", "2", "3"],
    ...     {"window": 3},
    ... )
    >>> fit.columns
    ['intercept', 'beta_market', 'r_squared', 'residual']
    >>> [None if value is None else round(value, 3) for value in fit.get_column("beta_market")]
    [None, None, 2.0]
    >>> [None if value is None else round(value, 3) for value in fit.get_column("residual")]
    [None, None, 0.333]
    """
    ...

def risk_scaled_weights(
    values: ValueColumn,
    time_key: KeyColumn,
    volatility: ValueColumn,
) -> list[float | None]:
    """
    Convert a signal to dollar-neutral inverse-risk-scaled weights.

    Within each ``time_key`` partition, finite rows with ``vol > 0``
    become ``raw = signal / vol``, then ``centered = raw - mean(raw)``,
    then ``weight = centered / sum(|centered|)``.

    Parameters
    ----------
    values : list[float | None]
        Signal column. ``None`` represents missing data.
    time_key : KeyColumn
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Use only
        strings, dates, naive datetimes or aware datetimes in any one key
        column. Mixing them raises ``ValueError``. Strings stay opaque.
    volatility : list[float | None]
        Nonnegative risk estimate per row, aligned to ``values``, with a
        common horizon and units. Negative estimates raise ``ValueError``;
        zero, missing and non-finite estimates produce missing weights.
    Returns
    -------
    list[float | None]
        Weight column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    ValueError
        If lengths differ, volatility is negative, or arithmetic is non-finite.

    Notes
    -----
    Rows with missing ``values`` or zero/missing/non-finite volatility map
    to ``None``. Exactly proportional pairs emit ``0.0``. Ambiguous ratios
    are resolved from the original binary64 observations. An exhausted
    precision budget or an unrepresentable weight raises ``ValueError``.

    Examples
    --------
    >>> from finstack_quant.features import risk_scaled_weights
    >>> risk_scaled_weights([1.0, 2.0, 2.0, 4.0], ["2026-01-01"] * 4, [1.0, 2.0, 1.0, 2.0])
    [-0.25, -0.25, 0.25, 0.25]
    """
    ...
