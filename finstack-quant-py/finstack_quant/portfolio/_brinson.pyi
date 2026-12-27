"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/brinson.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.portfolio import AttributionPeriodConfig
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import BrinsonPeriodResultPlots, CarinoLinkedAttributionPlots

class BrinsonPeriodResult(_FactoryOnly):
    """
    Single-period Brinson-Fachler attribution result.

    Returned by :func:`brinson_fachler`. Sector effects preserve the input
    sector order; the three effect totals sum to
    :attr:`total_excess_return`.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_fachler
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
    >>> sectors = [
    ...     {
    ...         "sector": "A",
    ...         "portfolio_weight": "1",
    ...         "benchmark_weight": "1",
    ...         "portfolio_return": 0.02,
    ...         "benchmark_return": 0.01,
    ...     }
    ... ]
    >>> brinson_fachler(sectors, cfg).total_excess_return
    0.01
    """

    @property
    def plot(self) -> BrinsonPeriodResultPlots:
        """
        Charts of this result.

        ``result.plot()`` compares each sector's allocation, selection and
        interaction effects.
        See :class:`~finstack_quant.reporting.accessors.BrinsonPeriodResultPlots`.

        Returns
        -------
        BrinsonPeriodResultPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def source(self) -> dict[str, object]:
        """
        Retained configuration and sector inputs used to verify deserialization.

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
    def sectors(self) -> list[dict[str, object]]:
        """
        Per-sector effects as records, in the order supplied.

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
    def total_allocation(self) -> float:
        """
        Sum of allocation effects across sectors.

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
        Sum of selection effects across sectors.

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
    def total_interaction(self) -> float:
        """
        Sum of interaction effects across sectors.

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
    def total_excess_return(self) -> float:
        """
        Active return; equals the sum of the three effect totals.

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
        Per-sector effects as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``sector``, ``allocation``, ``selection``, ``interaction``, ``total``. The schema is pinned, so an empty result keeps the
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
        Per-sector effects as a pandas ``DataFrame``.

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
        Per-sector effects as a Polars ``DataFrame``.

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
        Per-sector effects as a ``pyarrow.Table``.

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
    def from_json(json: str) -> BrinsonPeriodResult:
        """
        Deserialize a ``BrinsonPeriodResult`` from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json` or the paired
            ``*_json`` wire function.

        Returns
        -------
        BrinsonPeriodResult
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``BrinsonPeriodResult`` schema.

        Examples
        --------
        >>> from finstack_quant.portfolio import BrinsonPeriodResult, brinson_fachler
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
        >>> row = {
        ...     "sector": "A",
        ...     "portfolio_weight": "1",
        ...     "benchmark_weight": "1",
        ...     "portfolio_return": 0.02,
        ...     "benchmark_return": 0.01,
        ... }
        >>> doc = brinson_fachler([row], cfg).to_json()
        >>> BrinsonPeriodResult.from_json(doc).total_excess_return
        0.01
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

class CarinoLinkedAttribution(_FactoryOnly):
    """
    Carino-linked multi-period Brinson attribution result.

    Returned by :func:`carino_link`. The linked per-sector effects sum to the
    geometrically compounded active return exactly.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_fachler, carino_link
    >>> basis = {
    ...     "portfolio_series_id": "P",
    ...     "benchmark_series_id": "B",
    ...     "return_policy": "total_return",
    ...     "valuation": "eod",
    ...     "fx": "USD",
    ...     "fees": "gross",
    ... }
    >>> row = {
    ...     "sector": "A",
    ...     "portfolio_weight": "1",
    ...     "benchmark_weight": "1",
    ...     "portfolio_return": 0.02,
    ...     "benchmark_return": 0.01,
    ... }
    >>> p1 = brinson_fachler([row], {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis})
    >>> p2 = brinson_fachler([row], {"start": "2025-02-01", "end": "2025-03-01", "currency": "USD", "basis": basis})
    >>> result = carino_link([p1, p2])
    >>> round(result.linked_selection, 4)
    0.0203
    """

    @property
    def plot(self) -> CarinoLinkedAttributionPlots:
        """
        Charts of this result.

        ``linked.plot()`` compares each sector's effects linked over several periods.
        See :class:`~finstack_quant.reporting.accessors.CarinoLinkedAttributionPlots`.

        Returns
        -------
        CarinoLinkedAttributionPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def periods(self) -> list[dict[str, object]]:
        """
        Per-period decompositions as records, in chronological order.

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
    def linked_sectors(self) -> list[dict[str, object]]:
        """
        Per-sector Carino-smoothed effects summed across periods.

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
    def linked_allocation(self) -> float:
        """
        Sum of per-sector linked allocation effects.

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
        Sum of per-sector linked selection effects.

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
    def linked_interaction(self) -> float:
        """
        Sum of per-sector linked interaction effects.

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
        Linked per-sector effects as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``sector``, ``allocation``, ``selection``, ``interaction``, ``total``. The schema is pinned, so an empty result keeps the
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
        Linked per-sector effects as a pandas ``DataFrame``.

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
        Linked per-sector effects as a Polars ``DataFrame``.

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
        Linked per-sector effects as a ``pyarrow.Table``.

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
    def from_json(json: str) -> CarinoLinkedAttribution:
        """
        Deserialize a ``CarinoLinkedAttribution`` from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json` or the paired
            ``*_json`` wire function.

        Returns
        -------
        CarinoLinkedAttribution
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``CarinoLinkedAttribution`` schema.

        Examples
        --------
        >>> from finstack_quant.portfolio import CarinoLinkedAttribution, brinson_linked
        >>> basis = {
        ...     "portfolio_series_id": "P",
        ...     "benchmark_series_id": "B",
        ...     "return_policy": "total_return",
        ...     "valuation": "eod",
        ...     "fx": "USD",
        ...     "fees": "gross",
        ... }
        >>> row = {
        ...     "sector": "A",
        ...     "portfolio_weight": "1",
        ...     "benchmark_weight": "1",
        ...     "portfolio_return": 0.02,
        ...     "benchmark_return": 0.01,
        ... }
        >>> doc = brinson_linked([
        ...     {
        ...         "config": {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis},
        ...         "sectors": [row],
        ...     },
        ... ]).to_json()
        >>> CarinoLinkedAttribution.from_json(doc).linked_allocation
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

def brinson_fachler(
    sectors: dict[str, Any] | list[Any] | pd.DataFrame | pl.DataFrame | Any,
    config: AttributionPeriodConfig,
) -> BrinsonPeriodResult:
    """
    Compute single-period Brinson-Fachler attribution over exact decimal weights.

    Parameters
    ----------
    sectors : dict | list | pandas.DataFrame | polars.DataFrame | Any
        Sequence of ``SectorPeriod`` records or a pandas/Polars DataFrame or
        Arrow table with ``sector``, ``portfolio_weight``, ``benchmark_weight``,
        ``portfolio_return``, and ``benchmark_return`` columns. Weights are
        exact decimal strings (or ``decimal.Decimal``) summing exactly to
        ``1`` on each side. Zero-weight sides must omit their return (``None``).
    config : AttributionPeriodConfig
        ``AttributionPeriodConfig`` dictionary with ``start``, ``end``, ``currency``,
        and nonblank ``basis`` fields.

    Returns
    -------
    BrinsonPeriodResult
        Typed result with retained ``source``, per-sector effects, totals, and
        tabular/JSON exits.

    Raises
    ------
    PortfolioError
        If dates or basis are invalid, weights fail exact ``1`` sums, return
        presence disagrees with zero/nonzero weights, or outputs fail bounds.
    ValueError
        If ``sectors`` or ``config`` is malformed.

    Sources
    -------
    See ``docs/REFERENCES.md#brinson-fachler-1985``.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_fachler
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
    >>> sectors = [
    ...     {
    ...         "sector": "A",
    ...         "portfolio_weight": "1",
    ...         "benchmark_weight": "1",
    ...         "portfolio_return": 0.02,
    ...         "benchmark_return": 0.01,
    ...     }
    ... ]
    >>> brinson_fachler(sectors, cfg).total_excess_return
    0.01
    """
    ...

def carino_link(
    periods: dict[str, Any] | Sequence[BrinsonPeriodResult | dict[str, Any]] | pd.DataFrame | pl.DataFrame | Any,
) -> CarinoLinkedAttribution:
    """
    Carino-link already-computed single-period Brinson-Fachler results.

    Binds Rust ``carino_link``, like :func:`campisi_carino_link` and
    :func:`grid_carino_link`. Replays retained period sources into exact
    rational arithmetic and links over contiguous windows with matching basis
    and sector ordering.

    Parameters
    ----------
    periods : dict | sequence | pandas.DataFrame | polars.DataFrame | Any
        Chronological, contiguous sequence of typed ``BrinsonPeriodResult``
        objects (or their dict wire form) with matching currency, basis, and
        identical sector ordering in every period.

    Returns
    -------
    CarinoLinkedAttribution
        Typed result with linked per-sector effects and compounded portfolio,
        benchmark, and active returns; call ``to_json()`` for wire JSON.

    Raises
    ------
    PortfolioError
        If the sequence is empty, dates have gaps or overlaps, currency/basis
        differs, sector ordering changes, a period fails source replay, or a
        period return is at or below ``-1``.
    ValueError
        If ``periods`` is malformed.

    Sources
    -------
    See ``docs/REFERENCES.md#carino-1999``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.portfolio import brinson_fachler, carino_link
    >>> basis = {
    ...     "portfolio_series_id": "P",
    ...     "benchmark_series_id": "B",
    ...     "return_policy": "total_return",
    ...     "valuation": "eod",
    ...     "fx": "USD",
    ...     "fees": "gross",
    ... }
    >>> row = {
    ...     "sector": "A",
    ...     "portfolio_weight": "1",
    ...     "benchmark_weight": "1",
    ...     "portfolio_return": 0.02,
    ...     "benchmark_return": 0.01,
    ... }
    >>> p1 = json.loads(
    ...     brinson_fachler(
    ...         [row], {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis}
    ...     ).to_json()
    ... )
    >>> p2 = json.loads(
    ...     brinson_fachler(
    ...         [row], {"start": "2025-02-01", "end": "2025-03-01", "currency": "USD", "basis": basis}
    ...     ).to_json()
    ... )
    >>> linked = carino_link([p1, p2])
    >>> round(linked.linked_selection, 4)
    0.0203
    """
    ...

def brinson_linked(
    periods: Sequence[dict[str, Any]]
    | list[list[dict[str, Any]]]
    | Sequence[pd.DataFrame | pl.DataFrame | Any]
    | pd.DataFrame
    | pl.DataFrame
    | Any,
    configs: Sequence[AttributionPeriodConfig] | dict[str, AttributionPeriodConfig] | None = None,
) -> CarinoLinkedAttribution:
    """
    Attribute each period with Brinson-Fachler and Carino-link the results.

    Binds Rust ``brinson_linked``.

    Parameters
    ----------
    periods : sequence[dict] | list[list[dict]] | sequence[DataFrame] | pd.DataFrame | pl.DataFrame | Any
        Either a chronological sequence of ``BrinsonAttributionSource`` dicts
        (each ``{"config": AttributionPeriodConfig, "sectors": list[SectorPeriod]}``
        when ``configs`` is ``None``), or per-period sector sequences / a tidy
        DataFrame with a ``period`` column paired with ``configs``.
    configs : sequence[AttributionPeriodConfig] | dict[str, AttributionPeriodConfig] | None, default None
        Period configurations (`AttributionPeriodConfig`) matching each period in
        ``periods`` when ``periods`` omits inline ``config`` wrappers, or keyed
        by ``period`` label for a tidy DataFrame.

    Returns
    -------
    CarinoLinkedAttribution
        Per-period decompositions, linked effects by sector and total, and
        compounded portfolio, benchmark, and active returns.

    Raises
    ------
    PortfolioError
        If periods are empty, fail validation, have date gaps or overlaps,
        change sector ordering or basis, or include a return at or below ``-1``.
    ValueError
        If ``periods`` or ``configs`` is malformed.

    Sources
    -------
    See ``docs/REFERENCES.md#brinson-fachler-1985`` and
    ``docs/REFERENCES.md#carino-1999``.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_linked
    >>> basis = {
    ...     "portfolio_series_id": "P",
    ...     "benchmark_series_id": "B",
    ...     "return_policy": "total_return",
    ...     "valuation": "eod",
    ...     "fx": "USD",
    ...     "fees": "gross",
    ... }
    >>> def row(sector, wp, wb, rp, rb):
    ...     return {
    ...         "sector": sector,
    ...         "portfolio_weight": wp,
    ...         "benchmark_weight": wb,
    ...         "portfolio_return": rp,
    ...         "benchmark_return": rb,
    ...     }
    >>> periods = [
    ...     {
    ...         "config": {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis},
    ...         "sectors": [row("Tech", "0.7", "0.5", 0.10, 0.06), row("Energy", "0.3", "0.5", 0.04, 0.05)],
    ...     },
    ...     {
    ...         "config": {"start": "2025-02-01", "end": "2025-03-01", "currency": "USD", "basis": basis},
    ...         "sectors": [row("Tech", "0.6", "0.5", 0.02, 0.03), row("Energy", "0.4", "0.5", -0.01, 0.00)],
    ...     },
    ... ]
    >>> report = brinson_linked(periods)
    >>> linked = report.linked_allocation + report.linked_selection + report.linked_interaction
    >>> abs(linked - report.active_return_compounded) < 1e-12
    True
    >>> [s["sector"] for s in report.linked_sectors]
    ['Tech', 'Energy']
    """
    ...
