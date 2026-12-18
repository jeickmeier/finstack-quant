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
    observation has vol ``None`` and z-score ``0.0``. After two finite rows,
    constant series have volatility ``0.0``. Variance is biased, equivalent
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
) -> list[float | None]:
    """
    Transform a panel value column across entities at each timestamp.

    Rows are partitioned by ``time_key`` and the selected operation is applied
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
    """
    ...

def transform_cross_sectional_grouped(
    values: ValueColumn,
    time_key: KeyColumn,
    groups: KeyColumn,
    op: str | CrossSectionalOp,
    params: TransformParams | None = None,
) -> list[float | None]:
    """
    Transform a panel value column within each timestamp/group sub-partition.

    Rows are partitioned by the ``(time_key, groups)`` pair and the selected
    cross-sectional operation is applied independently within each
    sub-partition. Results are returned in the original input order.

    Parameters
    ----------
    values : list[float | None]
        Numeric input column. ``None`` represents missing data.
    time_key : list[str]
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Mixing
        aware and naive datetimes raises ``ValueError``; strings stay opaque.
    groups : list[str]
        Secondary partition key combined with ``time_key``; length must
        match ``values``.
    op : str or CrossSectionalOp
        Cross-sectional operation name. Accepts the same operations as
        :func:`transform_cross_sectional`.
    params : TransformParams or None
        Optional operation parameters, forwarded to the chosen ``op``.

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
        If lengths differ, ``op`` is unsupported, or params are
        malformed.

    Examples
    --------
    >>> from finstack_quant.features import transform_cross_sectional_grouped
    >>> scores = transform_cross_sectional_grouped(
    ...     [1.0, 3.0, 10.0, 14.0],
    ...     ["2026-01-01"] * 4,
    ...     ["tech", "tech", "finance", "finance"],
    ...     "zscore",
    ... )
    >>> import numpy as np
    >>> np.testing.assert_allclose(scores, [-1.0, 1.0, -1.0, 1.0], atol=1e-10, rtol=0)
    """
    ...

def neutralize(
    values: ValueColumn,
    time_key: KeyColumn,
    exposures: ExposureColumns,
    params: TransformParams | None = None,
) -> list[float | None]:
    """
    Return cross-sectional OLS residuals after regressing on exposures.

    Within each ``time_key`` partition, ``values`` is regressed on the exposure
    columns by ordinary least squares and the residuals are returned. Rows whose
    ``values`` or any exposure is missing are excluded from the fit and map to
    ``None`` in the output.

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
        intercept term to the regression.

    Returns
    -------
    list[float | None]
        Residual column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    ValueError
        If lengths differ, an exposure column has the wrong length,
        params are malformed, or a ``time_key`` partition is singular
        or underdetermined (the error names that ``time_key``).

    Examples
    --------
    >>> from finstack_quant.features import neutralize
    >>> residuals = neutralize([1.0, 2.0, 2.0, 4.0], ["2026-01-01"] * 4, [[0.0, 1.0, 0.0, 1.0]])
    >>> import numpy as np
    >>> np.testing.assert_allclose(residuals, [-0.5, -1.0, 0.5, 1.0], atol=1e-10, rtol=0)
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
    >>> beta[:2]
    [None, None]
    >>> import numpy as np
    >>> np.testing.assert_allclose(beta[2:], [0.6428571428571429], atol=1e-10, rtol=0)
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
        or params are malformed.

    Notes
    -----
    Rank-deficient windows emit ``None`` for that row. That is intentional
    and unlike :func:`neutralize`, which fails the call.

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
    >>> residual[:2]
    [None, None]
    >>> import numpy as np
    >>> np.testing.assert_allclose(residual[2:], [0.3333333333333333], atol=1e-10, rtol=0)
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
    to ``None``. A partition with zero centered gross emits ``0.0``.

    Examples
    --------
    >>> from finstack_quant.features import risk_scaled_weights
    >>> risk_scaled_weights([1.0, 2.0, 2.0, 4.0], ["2026-01-01"] * 4, [1.0, 2.0, 1.0, 2.0])
    [-0.25, -0.25, 0.25, 0.25]
    """
    ...

def rank_to_weights(
    values: ValueColumn,
    time_key: KeyColumn,
) -> list[float | None]:
    """
    Convert cross-sectional ranks into gross-normalized long/short weights.

    Within each ``time_key`` partition, values are ranked, demeaned, and scaled
    so the sum of absolute weights is ``1``, yielding a dollar-neutral long/short
    profile.

    Parameters
    ----------
    values : list[float | None]
        Signal column. ``None`` represents missing data.
    time_key : list[str]
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Mixing
        aware and naive datetimes raises ``ValueError``; strings stay opaque.
    Returns
    -------
    list[float | None]
        Weight column aligned to ``values``. The output length always matches
        the input length.

    Raises
    ------
    ValueError
        If lengths differ.

    Examples
    --------
    >>> from finstack_quant.features import rank_to_weights
    >>> rank_to_weights([1.0, 2.0, 100.0], ["2026-01-01"] * 3)
    [-0.5, 0.0, 0.5]
    """
    ...

def neutralize_and_zscore(
    values: ValueColumn,
    time_key: KeyColumn,
    exposures: ExposureColumns,
) -> list[float | None]:
    """
    Neutralize a signal against exposures, then cross-sectional z-score.

    Runs :func:`neutralize` to residualize ``values`` on the exposure columns
    with an intercept within each ``time_key`` partition, then applies a
    ``"zscore"`` transform to the residuals.

    Parameters
    ----------
    values : list[float | None]
        Signal column. ``None`` represents missing data.
    time_key : list[str]
        Cross-sectional partition key for each row; length must match
        ``values``. Aware datetime keys normalize to UTC with fixed precision,
        so different offsets for the same instant share a partition. Mixing
        aware and naive datetimes raises ``ValueError``; strings stay opaque.
    exposures : list[list[float | None]]
        Exposure columns, each aligned to ``values`` (same length and
        row order).

    Returns
    -------
    list[float | None]
        Z-scored residual column aligned to ``values``. The output length always
        matches the input length.

    Raises
    ------
    ValueError
        If lengths differ, an exposure column has the wrong length,
        or a ``time_key`` partition is singular or underdetermined (the error
        names that ``time_key``).

    Examples
    --------
    >>> from finstack_quant.features import neutralize_and_zscore
    >>> scores = neutralize_and_zscore([1.0, 2.0, 2.0, 4.0], ["2026-01-01"] * 4, [[0.0, 1.0, 0.0, 1.0]])
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     scores,
    ...     [-0.6324555320336759, -1.2649110640673518, 0.6324555320336759, 1.2649110640673518],
    ...     atol=1e-10,
    ...     rtol=0,
    ... )
    """
    ...
