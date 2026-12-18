"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/brinson.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

class BrinsonPeriodResult(_FactoryOnly):
    """
    Single-period Brinson-Fachler attribution result.

    Returned by :func:`brinson_fachler`. Sector effects preserve the input
    sector order; the three effect totals sum to
    :attr:`total_excess_return`.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_fachler
    >>> sectors = [
    ...     {
    ...         "sector": "A",
    ...         "portfolio_weight": 1.0,
    ...         "benchmark_weight": 1.0,
    ...         "portfolio_return": 0.02,
    ...         "benchmark_return": 0.01,
    ...     }
    ... ]
    >>> brinson_fachler(sectors).total_excess_return
    0.01
    """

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
        >>> from finstack_quant.portfolio import BrinsonPeriodResult
        >>> doc = '{"sectors": [], "total_allocation": 0.0, "total_selection": 0.0, "total_interaction": 0.0, "portfolio_return": 0.0, "benchmark_return": 0.0, "total_excess_return": 0.0}'
        >>> BrinsonPeriodResult.from_json(doc).total_excess_return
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

class CarinoLinkedAttribution(_FactoryOnly):
    """
    Carino-linked multi-period Brinson attribution result.

    Returned by :func:`carino_link`. The linked per-sector effects sum to the
    geometrically compounded active return exactly.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_fachler, carino_link
    >>> period = [
    ...     {
    ...         "sector": "A",
    ...         "portfolio_weight": 1.0,
    ...         "benchmark_weight": 1.0,
    ...         "portfolio_return": 0.02,
    ...         "benchmark_return": 0.01,
    ...     }
    ... ]
    >>> result = carino_link([brinson_fachler(p) for p in [period, period]])
    >>> abs(result.linked_selection - 0.0203) < 1e-12
    True
    """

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
        >>> from finstack_quant.portfolio import CarinoLinkedAttribution
        >>> doc = '{"periods": [], "portfolio_return_compounded": 0.0, "benchmark_return_compounded": 0.0, "linked_sectors": [], "linked_allocation": 0.0, "linked_selection": 0.0, "linked_interaction": 0.0}'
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
) -> BrinsonPeriodResult:
    """
    Compute single-period Brinson-Fachler attribution from sector inputs.

    Parameters
    ----------
    sectors : dict | list | pandas.DataFrame | polars.DataFrame | Any
        Sequence of ``SectorPeriod`` records or a pandas/Polars
        DataFrame or Arrow table with ``sector``, ``portfolio_weight``,
        ``benchmark_weight``, ``portfolio_return``, and ``benchmark_return``
        columns. Returns are simple decimal returns for the period (e.g.
        ``0.02`` for +2%). A sector absent on one side keeps a zero weight;
        its return on that side is ignored (an unheld sector takes its
        benchmark return, so it has no selection or interaction effect; an
        off-benchmark sector takes the benchmark total).

    Returns
    -------
    BrinsonPeriodResult
        Typed result with per-sector effects, effect totals, and
        ``to_arrow()`` / ``to_pandas()`` / ``to_polars()`` / ``to_pyarrow()``
        / ``to_json()`` exits;
        serialize with ``to_json()`` for the wire string.

    Raises
    ------
    PortfolioError
        If sector weights do not sum to one or returns are invalid.
    ValueError
        If ``sectors`` is malformed.

    Sources
    -------
    See ``docs/REFERENCES.md#brinson-fachler-1985``.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_fachler
    >>> sectors = [
    ...     {
    ...         "sector": "A",
    ...         "portfolio_weight": 1.0,
    ...         "benchmark_weight": 1.0,
    ...         "portfolio_return": 0.02,
    ...         "benchmark_return": 0.01,
    ...     }
    ... ]
    >>> brinson_fachler(sectors).total_excess_return
    0.01
    """
    ...

def carino_link(
    periods: dict[str, Any] | Sequence[BrinsonPeriodResult | dict[str, Any]] | pd.DataFrame | pl.DataFrame | Any,
) -> CarinoLinkedAttribution:
    """
    Carino-link already-computed single-period Brinson-Fachler results.

    Binds Rust ``carino_link``, like :func:`campisi_carino_link` and
    :func:`grid_carino_link`. To link raw sector inputs, attribute each period
    first: ``carino_link([brinson_fachler(p) for p in periods])``. The same
    input the WASM ``carinoLink`` takes.

    Parameters
    ----------
    periods : dict | sequence | pandas.DataFrame | polars.DataFrame | Any
        Chronological sequence of typed ``BrinsonPeriodResult`` objects (as
        returned by :func:`brinson_fachler`) or their dict form (for example
        ``json.loads(brinson_fachler(...).to_json())`` per period) with identical
        sector ordering in every period.

    Returns
    -------
    CarinoLinkedAttribution
        Typed result with linked per-sector effects and compounded returns;
        use serialize with ``to_json()`` for the wire string.

    Raises
    ------
    PortfolioError
        If the sequence is empty or changes sector ordering, or a period
        return is non-finite or at most ``-1``.
    ValueError
        If ``periods`` is malformed.

    Sources
    -------
    See ``docs/REFERENCES.md#carino-1999``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.portfolio import brinson_fachler, carino_link
    >>> period = [
    ...     {
    ...         "sector": "A",
    ...         "portfolio_weight": 1.0,
    ...         "benchmark_weight": 1.0,
    ...         "portfolio_return": 0.02,
    ...         "benchmark_return": 0.01,
    ...     }
    ... ]
    >>> result = json.loads(brinson_fachler(period).to_json())
    >>> linked = carino_link([result, result])
    >>> abs(linked.linked_selection - 0.0203) < 1e-12
    True
    """
    ...

def brinson_linked(
    periods: list[list[dict[str, Any]]]
    | Sequence[pd.DataFrame | pl.DataFrame | Any]
    | pd.DataFrame
    | pl.DataFrame
    | Any,
) -> CarinoLinkedAttribution:
    """
    Attribute each period with Brinson-Fachler and Carino-link the results.

    Binds Rust ``brinson_linked``: the multi-period Brinson-Fachler report in
    one call, identical to ``carino_link([brinson_fachler(p) for p in periods])``.
    The same input the WASM ``brinsonLinked`` takes.

    Parameters
    ----------
    periods : list[list[dict]] | sequence[DataFrame] | pd.DataFrame | pl.DataFrame | Any
        Chronological periods given as a list of per-period ``SectorPeriod``
        record lists, a sequence of per-period pandas/Polars DataFrames or Arrow
        tables, or a single tidy pandas/Polars DataFrame or Arrow table with a
        ``period`` column grouping periods in first-appearance order. Each row
        holds ``sector``, ``portfolio_weight``,
        ``benchmark_weight``, ``portfolio_return``, and ``benchmark_return``.
        Weights are decimal fractions summing to one on each side; returns are
        decimal period returns (``0.015`` is +1.5 %). Every period lists the
        same sectors in the same order; a sector absent on one side keeps a
        zero weight, and its return on that side is ignored (an unheld sector
        has no selection or interaction effect).

    Returns
    -------
    CarinoLinkedAttribution
        Per-period sector allocation, selection and interaction
        (``periods``), linked effects by sector (``linked_sectors``) and by
        effect (``linked_allocation``, ``linked_selection``,
        ``linked_interaction``), and the compounded portfolio and benchmark
        returns. The linked effects sum to the compounded active return.

    Raises
    ------
    PortfolioError
        If there are no periods, a period fails Brinson-Fachler (no sectors,
        a non-finite input, or weights not summing to one; the message names
        the zero-based period), the sector ordering changes between periods,
        or a period return is at most ``-1``.
    ValueError
        If ``periods`` is malformed or a row has an unknown field.

    Sources
    -------
    See ``docs/REFERENCES.md#brinson-fachler-1985`` and
    ``docs/REFERENCES.md#carino-1999``.

    Examples
    --------
    >>> from finstack_quant.portfolio import brinson_linked
    >>> def row(sector, wp, wb, rp, rb):
    ...     return {
    ...         "sector": sector,
    ...         "portfolio_weight": wp,
    ...         "benchmark_weight": wb,
    ...         "portfolio_return": rp,
    ...         "benchmark_return": rb,
    ...     }
    >>> periods = [
    ...     [row("Tech", 0.7, 0.5, 0.10, 0.06), row("Energy", 0.3, 0.5, 0.04, 0.05)],
    ...     [row("Tech", 0.6, 0.5, 0.02, 0.03), row("Energy", 0.4, 0.5, -0.01, 0.00)],
    ... ]
    >>> report = brinson_linked(periods)
    >>> abs(report.portfolio_return_compounded - 0.090656) < 1e-15
    True
    >>> abs(report.benchmark_return_compounded - 0.070825) < 1e-15
    True
    >>> abs(report.linked_allocation - 0.005228245158636377) < 1e-12
    True
    >>> abs(report.linked_selection - 0.004487942619210513) < 1e-12
    True
    >>> abs(report.linked_interaction - 0.010114812222153127) < 1e-12
    True
    >>> [s["sector"] for s in report.linked_sectors]
    ['Tech', 'Energy']
    """
    ...
