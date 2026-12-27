"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/grid_attribution.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.portfolio import AttributionPeriodConfig
from finstack_quant.core.table import ArrowTable

class GridAttributionResult(_FactoryOnly):
    """
    Single-period hierarchical duration-cell x sector grid attribution result.

    Returned by :func:`grid_attribution`. ``total_curve``, ``total_sector``
    and ``total_selection`` sum to :attr:`active_return` to floating-point
    precision for well-conditioned inputs.

    Examples
    --------
    >>> from finstack_quant.portfolio import grid_attribution
    >>> cfg = {
    ...     "start": "2025-01-01",
    ...     "end": "2025-04-01",
    ...     "currency": "USD",
    ...     "basis": {
    ...         "portfolio_series_id": "P",
    ...         "benchmark_series_id": "B",
    ...         "return_policy": "total_return",
    ...         "valuation": "eod",
    ...         "fx": "USD",
    ...         "fees": "gross",
    ...     },
    ... }
    >>> portfolio = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.02}]
    >>> benchmark = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.01}]
    >>> result = grid_attribution(portfolio, benchmark, cfg)
    >>> round(result.total_selection, 4)
    0.01
    """

    @property
    def source(self) -> dict[str, object]:
        """
        Retained configuration and side positions used to verify deserialization.

        Returns
        -------
        dict[str, object]
            JSON-shaped view of the canonical Rust field.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def portfolio_return(self) -> float:
        """
        Portfolio total return for the period.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def benchmark_return(self) -> float:
        """
        Benchmark total return for the period.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def active_return(self) -> float:
        """
        Active return; portfolio minus benchmark total return.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def curve_effects(self) -> list[dict[str, object]]:
        """
        Per-cell curve effects as records, in first-appearance order.

        Returns
        -------
        list[dict[str, object]]
            JSON-shaped view of the canonical Rust field.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def sector_effects(self) -> list[dict[str, object]]:
        """
        Per-(cell, sector) allocation effects as records.

        Returns
        -------
        list[dict[str, object]]
            JSON-shaped view of the canonical Rust field.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def total_curve(self) -> float:
        """
        Sum of the per-cell curve effects.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def total_sector(self) -> float:
        """
        Sum of the sector allocation effects.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def total_selection(self) -> float:
        """
        Sum of the selection effects.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Per-cell curve effects as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``cell``, ``portfolio_weight``, ``benchmark_weight``, ``benchmark_cell_return``, ``curve_effect``. The schema is pinned, so an empty result keeps the
        same dtypes as a populated one.
        The primary table is the duration-cell axis; the two (cell,
        sector) tables come from :meth:`to_sector_effects_table` and
        the ``selection_effect`` column of :meth:`to_sector_effects_table`.

        Returns
        -------
        ArrowTable
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Per-cell curve effects as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Per-cell curve effects as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Per-cell curve effects as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_sector_effects_table(self) -> ArrowTable:
        """
        Per-(cell, sector) allocation effects as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``cell``, ``sector``, ``allocation_effect``, ``selection_effect``. The schema is pinned, so an empty result keeps the
        same dtypes as a populated one.

        Returns
        -------
        ArrowTable
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this result to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation, suitable for a matching
            :meth:`from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> GridAttributionResult:
        """
        Deserialize a ``GridAttributionResult`` from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json` or the paired
            ``*_json`` wire function.

        Returns
        -------
        GridAttributionResult
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``GridAttributionResult`` schema.

        Examples
        --------
        >>> from finstack_quant.portfolio import GridAttributionResult, grid_attribution
        >>> cfg = {
        ...     "start": "2025-01-01",
        ...     "end": "2025-04-01",
        ...     "currency": "USD",
        ...     "basis": {
        ...         "portfolio_series_id": "P",
        ...         "benchmark_series_id": "B",
        ...         "return_policy": "total_return",
        ...         "valuation": "eod",
        ...         "fx": "USD",
        ...         "fees": "gross",
        ...     },
        ... }
        >>> pos = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.0}]
        >>> doc = grid_attribution(pos, pos, cfg).to_json()
        >>> GridAttributionResult.from_json(doc).active_return
        0.0
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class GridCarinoLinkedResult(_FactoryOnly):
    """
    Multi-period Carino-linked hierarchical grid attribution result.

    Returned by :func:`grid_carino_link`. Only the three top-level effects
    are linked; their sum reconstructs the compounded active return exactly.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.portfolio import grid_attribution, grid_carino_link
    >>> basis = {
    ...     "portfolio_series_id": "P",
    ...     "benchmark_series_id": "B",
    ...     "return_policy": "total_return",
    ...     "valuation": "eod",
    ...     "fx": "USD",
    ...     "fees": "gross",
    ... }
    >>> portfolio = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.02}]
    >>> benchmark = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.01}]
    >>> p1 = json.loads(
    ...     grid_attribution(
    ...         portfolio, benchmark, {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis}
    ...     ).to_json()
    ... )
    >>> p2 = json.loads(
    ...     grid_attribution(
    ...         portfolio, benchmark, {"start": "2025-02-01", "end": "2025-03-01", "currency": "USD", "basis": basis}
    ...     ).to_json()
    ... )
    >>> result = grid_carino_link([p1, p2])
    >>> round(result.linked_selection, 4)
    0.0203
    """

    @property
    def periods(self) -> list[dict[str, object]]:
        """
        Per-period single-period results as records, in chronological order.

        Returns
        -------
        list[dict[str, object]]
            JSON-shaped view of the canonical Rust field.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def portfolio_return_compounded(self) -> float:
        """
        Geometrically compounded portfolio return.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def benchmark_return_compounded(self) -> float:
        """
        Geometrically compounded benchmark return.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def active_return_compounded(self) -> float:
        """
        Independently compounded active return ``G_p - G_b``.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def linked_curve(self) -> float:
        """
        Sum of per-period Carino-scaled curve effects.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def linked_sector(self) -> float:
        """
        Sum of per-period Carino-scaled sector allocation effects.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def linked_selection(self) -> float:
        """
        Sum of per-period Carino-scaled selection effects.

        Returns
        -------
        float
            The stored value from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Single-row :class:`~finstack_quant.core.table.ArrowTable` view of the linked totals.

        Columns: ``portfolio_return_compounded``, ``benchmark_return_compounded``, ``active_return_compounded``, ``linked_curve``, ``linked_sector``, ``linked_selection``. The schema is pinned, so an empty result keeps the
        same dtypes as a populated one.

        Returns
        -------
        ArrowTable
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Single-row pandas ``DataFrame`` view of the linked totals.

        Returns
        -------
        pd.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Single-row Polars ``DataFrame`` view of the linked totals.

        Returns
        -------
        pl.DataFrame
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Single-row ``pyarrow.Table`` view of the linked totals.

        Returns
        -------
        pyarrow.Table
            One row per entry, with the pinned column schema above.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """
        Serialize this result to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation, suitable for a matching
            :meth:`from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> GridCarinoLinkedResult:
        """
        Deserialize a ``GridCarinoLinkedResult`` from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json` or the paired
            ``*_json`` wire function.

        Returns
        -------
        GridCarinoLinkedResult
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``GridCarinoLinkedResult`` schema.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.portfolio import GridCarinoLinkedResult, grid_attribution, grid_carino_link
        >>> basis = {
        ...     "portfolio_series_id": "P",
        ...     "benchmark_series_id": "B",
        ...     "return_policy": "total_return",
        ...     "valuation": "eod",
        ...     "fx": "USD",
        ...     "fees": "gross",
        ... }
        >>> pos = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.0}]
        >>> p1 = json.loads(
        ...     grid_attribution(
        ...         pos, pos, {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis}
        ...     ).to_json()
        ... )
        >>> doc = grid_carino_link([p1]).to_json()
        >>> GridCarinoLinkedResult.from_json(doc).linked_curve
        0.0
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

def grid_attribution(
    portfolio: dict[str, Any] | list[Any] | pd.DataFrame | pl.DataFrame | Any,
    benchmark: dict[str, Any] | list[Any] | pd.DataFrame | pl.DataFrame | Any,
    config: AttributionPeriodConfig,
) -> GridAttributionResult:
    """
    Compute a single-period hierarchical duration-cell x sector grid attribution.

    Binds Rust ``finstack_quant_portfolio::grid_attribution`` (Dynkin, Hyman
    & Vankudre 1998, Appendix A): validates exact decimal weight sums equal to
    ``1`` and computes curve, sector-allocation, and security-selection effects
    in widened rational arithmetic.

    Parameters
    ----------
    portfolio : dict | list | pandas.DataFrame | polars.DataFrame | Any
        Sequence of ``GridPosition`` records or DataFrame/Arrow table with
        ``cell``, ``sector``, ``weight`` (exact decimal string or
        ``decimal.Decimal``), and ``total_return`` columns summing to exact
        ``1``.
    benchmark : dict | list | pandas.DataFrame | polars.DataFrame | Any
        Sequence of ``GridPosition`` records or DataFrame/Arrow table for the
        benchmark side; same exact weight-sum requirement.
    config : AttributionPeriodConfig
        ``AttributionPeriodConfig`` dictionary with ``start``, ``end``,
        ``currency``, and nonblank ``basis`` fields.

    Returns
    -------
    GridAttributionResult
        Typed result with retained ``source``, ``total_curve``,
        ``total_sector``, and ``total_selection`` summing to ``active_return``.

    Raises
    ------
    PortfolioError
        If dates/basis are invalid, any return is non-finite, weights do not
        sum to exact ``1``, or a bucket nets to zero or near zero relative to
        its gross weight.
    ValueError
        If any argument is malformed or carries unknown fields.

    Sources
    -------
    See ``docs/REFERENCES.md#dynkin-hyman-vankudre-1998``.

    Examples
    --------
    >>> from finstack_quant.portfolio import grid_attribution
    >>> cfg = {
    ...     "start": "2025-01-01",
    ...     "end": "2025-04-01",
    ...     "currency": "USD",
    ...     "basis": {
    ...         "portfolio_series_id": "P",
    ...         "benchmark_series_id": "B",
    ...         "return_policy": "total_return",
    ...         "valuation": "eod",
    ...         "fx": "USD",
    ...         "fees": "gross",
    ...     },
    ... }
    >>> portfolio = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.02}]
    >>> benchmark = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.01}]
    >>> result = grid_attribution(portfolio, benchmark, cfg)
    >>> round(result.total_selection, 4)
    0.01
    """
    ...

def grid_carino_link(
    periods: dict[str, Any] | Sequence[GridAttributionResult | dict[str, Any]] | pd.DataFrame | pl.DataFrame | Any,
) -> GridCarinoLinkedResult:
    """
    Carino-link multi-period hierarchical grid attribution results.

    Binds Rust ``finstack_quant_portfolio::grid_carino_link`` (Carino 1999):
    replays retained period sources into exact rational arithmetic and links
    the three top-level effects across contiguous windows with matching basis.

    Parameters
    ----------
    periods : dict | sequence | pandas.DataFrame | polars.DataFrame | Any
        Chronological, contiguous sequence of typed ``GridAttributionResult``
        objects (or their dict wire form) with matching currency and basis.

    Returns
    -------
    GridCarinoLinkedResult
        Typed result with the three linked effects and compounded portfolio,
        benchmark, and active returns.

    Raises
    ------
    PortfolioError
        If ``periods`` is empty, dates have gaps or overlaps, currency/basis
        differs, a period fails source replay, or any return is at or below
        ``-1``.
    ValueError
        If ``periods`` is malformed.

    Sources
    -------
    See ``docs/REFERENCES.md#carino-1999`` and
    ``docs/REFERENCES.md#dynkin-hyman-vankudre-1998``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.portfolio import grid_attribution, grid_carino_link
    >>> basis = {
    ...     "portfolio_series_id": "P",
    ...     "benchmark_series_id": "B",
    ...     "return_policy": "total_return",
    ...     "valuation": "eod",
    ...     "fx": "USD",
    ...     "fees": "gross",
    ... }
    >>> portfolio = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.02}]
    >>> benchmark = [{"cell": "0-3", "sector": "GOVT", "weight": "1", "total_return": 0.01}]
    >>> p1 = json.loads(
    ...     grid_attribution(
    ...         portfolio, benchmark, {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis}
    ...     ).to_json()
    ... )
    >>> p2 = json.loads(
    ...     grid_attribution(
    ...         portfolio, benchmark, {"start": "2025-02-01", "end": "2025-03-01", "currency": "USD", "basis": basis}
    ...     ).to_json()
    ... )
    >>> result = grid_carino_link([p1, p2])
    >>> round(result.linked_selection, 4)
    0.0203
    """
    ...
