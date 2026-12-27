"""Stub declarations mirroring ``finstack-quant-py/src/bindings/features/transforms.rs``."""

from __future__ import annotations

from finstack_quant.features import ExposureColumns, KeyColumn, TransformParams, ValueColumn
from finstack_quant.features._ops import CrossSectionalOp, PairwiseOp, TimeSeriesOp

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
    entity : list[str]
        Entity key for each row; length must match ``values``.
    order : list[str]
        Sort key for each row within an entity; length must match
        ``values``. Ties preserve input order. Aware datetimes normalize to
        UTC at fixed nanosecond precision; naive datetimes retain wall time.
        Mixing aware and naive datetimes raises ``ValueError``. Opaque strings
        require a consistent timezone and precision for chronological order.
    op : str or TimeSeriesOp
        Operation name or matching TimeSeriesOp value. Supported names are ``"returns"``,
        ``"log_returns"``, ``"diff"``, ``"lag"``,
        ``"rolling_mean"``, ``"rolling_sum"``, ``"rolling_std"``,
        ``"rolling_min"``, ``"rolling_max"``, ``"rolling_zscore"``,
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
        malformed. Integer params must be positive. EWMA operations require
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
    same units as the return series. ``drawdown`` takes a **level**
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
    time_key : list[str]
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Mixing
        aware and naive datetimes raises ``ValueError``; strings stay opaque.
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
        If lengths differ, keys are blank, ``op`` is unsupported, params are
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
) -> list[float | None]:
    """
    Return cross-sectional OLS residuals (or z-scored residuals) after regressing on exposures.

    Within each ``time_key`` partition, ``values`` is regressed on the exposure
    columns by ordinary least squares and the residuals are returned. Rows whose
    ``values`` or any exposure is missing are excluded from the fit and map to
    ``None`` in the output. A partition with no complete row, such as a date
    before a rolling exposure starts, therefore stays ``None`` throughout. Pass
    ``params={"output": "zscore"}`` to standardize the residuals within each
    partition with whole-vector roundoff suppression.

    Parameters
    ----------
    values : list[float | None]
        Signal column to neutralize. ``None`` represents missing data.
    time_key : list[str]
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Mixing
        aware and naive datetimes raises ``ValueError``; strings stay opaque.
    exposures : list[list[float | None]]
        Exposure columns, each aligned to ``values`` (same length and
        row order).
    params : TransformParams or None
        Optional parameters. ``fit_intercept`` (default ``True``) adds an
        intercept term to the regression. ``output`` selects ``"residual"``
        (default) or ``"zscore"`` (requires ``fit_intercept=True``).

    Returns
    -------
    list[float | None]
        Residual (or z-scored residual) column aligned to ``values``. The output
        length always matches the input length.

    Raises
    ------
    ValueError
        If lengths differ, an exposure column has the wrong length,
        params are malformed (including ``output="zscore"`` with
        ``fit_intercept=False``), ``exposures`` is empty with
        ``fit_intercept=False``, a ``time_key`` partition with at least one
        complete row is singular or underdetermined (the error names that
        ``time_key``), or residual projection overflows.

    Notes
    -----
    Under ``output="residual"``, representable raw residuals are preserved
    directly without per-row exact-fit clamping. Under ``output="zscore"``,
    whole-vector numerical roundoff in centered scaled coordinates is set to
    zero before standardizing so exact linear fits emit ``0.0`` rather than
    amplifying floating-point noise across a cross-section.

    Examples
    --------
    >>> from finstack_quant.features import neutralize
    >>> residuals = neutralize([1.0, 2.0, 2.0, 4.0], ["2026-01-01"] * 4, [[0.0, 1.0, 0.0, 1.0]])
    >>> [round(value, 3) for value in residuals]
    [-0.5, -1.0, 0.5, 1.0]
    >>> zscores = neutralize(
    ...     [1.0, 2.0, 2.0, 4.0],
    ...     ["2026-01-01"] * 4,
    ...     [[0.0, 1.0, 0.0, 1.0]],
    ...     {"output": "zscore"},
    ... )
    >>> [round(value, 3) for value in zscores]
    [-0.632, -1.265, 0.632, 1.265]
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
    Transform two panel columns per entity with a rolling pairwise operation.

    Rows are grouped by ``entity`` and sorted by ``order`` within each group.
    ``order`` is lexicographic; use ISO-8601 for calendar chronology. Each
    output row uses complete finite pairs within the trailing ``window``
    rows, including missing rows. ``min_periods <= window`` counts complete
    pairs; the current row may be missing if enough pairs remain. Neither
    parameter counts calendar days.

    Parameters
    ----------
    values : list[float | None]
        First numeric column. ``None`` represents missing data.
    other : list[float | None]
        Second numeric column aligned to ``values``; length must match.
    entity : list[str]
        Entity key for each row; length must match ``values``.
    order : list[str]
        Sort key for each row within an entity; length must match
        ``values``. Ties preserve input order. Aware datetimes normalize to
        UTC at fixed nanosecond precision; naive datetimes retain wall time.
        Mixing aware and naive datetimes raises ``ValueError``. Opaque strings
        require a consistent timezone and precision for chronological order.
    op : str or PairwiseOp
        Operation name or matching PairwiseOp value. Supported names are ``"rolling_cov"``,
        ``"rolling_corr"``, and ``"rolling_beta"``.
    params : TransformParams or None
        Optional parameters. ``window`` (default ``1``) and
        ``min_periods`` (default ``window``) bound the trailing window.

    Returns
    -------
    list[float | None]
        Output column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    TypeError
        If ``op`` is neither a string nor a PairwiseOp value, including
        an enum from another operation family.
    ValueError
        If lengths differ, ``op`` is unsupported, or params are
        malformed.

    Notes
    -----
    At least two paired finite observations are always required, regardless
    of ``min_periods``.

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

def rolling_regression_residual(
    values: ValueColumn,
    exposures: ExposureColumns,
    entity: KeyColumn,
    order: KeyColumn,
    params: TransformParams | None = None,
) -> list[float | None]:
    """
    Return rolling per-entity OLS residuals against exposure columns.

    Rows are grouped by ``entity`` and sorted by ``order``. For each row, an OLS
    fit of ``values`` on the exposure columns is computed over the trailing
    ``window`` rows, retaining missing-row gaps and fitting only complete
    rows within it. A missing current response or exposure yields ``None``.

    Parameters
    ----------
    values : list[float | None]
        Signal column. ``None`` represents missing data.
    exposures : list[list[float | None]]
        Exposure columns, each aligned to ``values`` (same length and
        row order).
    entity : list[str]
        Entity key for each row; length must match ``values``.
    order : list[str]
        Sort key for each row within an entity; length must match
        ``values``. Ties preserve input order. Aware datetimes normalize to
        UTC at fixed nanosecond precision; naive datetimes retain wall time.
        Mixing aware and naive datetimes raises ``ValueError``. Opaque strings
        require a consistent timezone and precision for chronological order.
    params : TransformParams or None
        Optional parameters. ``window`` (default ``1``); ``min_periods``
        (default ``window``) is the minimum number of complete rows required
        to fit; ``fit_intercept`` (default ``True``).

    Returns
    -------
    list[float | None]
        Residual column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    ValueError
        If lengths differ, an exposure column has the wrong length,
        ``exposures`` is empty with ``fit_intercept=False``, params are
        malformed, or residual projection encounters a numerical failure.

    Notes
    -----
    Rank-deficient windows emit ``None`` for that row. That is intentional
    and unlike :func:`neutralize`, which fails the call. Representable raw
    residuals are preserved without per-row clamping.

    Examples
    --------
    >>> from finstack_quant.features import rolling_regression_residual
    >>> residual = rolling_regression_residual(
    ...     [1.0, 2.0, 5.0],
    ...     [[0.0, 1.0, 2.0]],
    ...     ["A"] * 3,
    ...     ["1", "2", "3"],
    ...     {"window": 3, "min_periods": 3},
    ... )
    >>> [None if value is None else round(value, 3) for value in residual]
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
    time_key : list[str]
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Mixing
        aware and naive datetimes raises ``ValueError``; strings stay opaque.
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
