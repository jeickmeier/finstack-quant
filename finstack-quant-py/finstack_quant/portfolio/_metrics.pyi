"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/metrics.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio._valuation import PortfolioValuation

class PortfolioMetrics(_FactoryOnly):
    """
    Typed wrapper around Rust-aggregated portfolio metrics.

    Examples
    --------
    >>> from finstack_quant.portfolio import PortfolioMetrics
    >>> metrics = PortfolioMetrics.from_json('{"aggregated":{},"by_position":{}}')
    >>> metrics.metric_series("pv")
    []
    """

    @staticmethod
    def from_json(json: str) -> PortfolioMetrics:
        """
        Deserialize canonical ``PortfolioMetrics`` JSON.

        Parameters
        ----------
        json : str
            Canonical metric payload returned by ``aggregate_metrics``.

        Returns
        -------
        PortfolioMetrics
            Validated `PortfolioMetrics` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.portfolio import PortfolioMetrics
        >>> metrics = PortfolioMetrics.from_json('{"aggregated":{},"by_position":{}}')
        >>> metrics.metric_series("pv")
        []
        """
        ...

    def to_json(self) -> str:
        """
        Serialize canonical ``PortfolioMetrics`` JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioMetrics`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def aggregated(self) -> dict[str, Any]:
        """
        Portfolio-wide aggregated metrics keyed by metric id.

        Returns
        -------
        dict[str, Any]
            Each value carries ``metric_id``, ``total`` and the ``by_entity``
            breakdown, in canonical Rust ``IndexMap`` insertion order. Only
            summable metrics are aggregated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def by_position(self) -> dict[str, Any]:
        """
        Per-position metric values keyed by position id.

        Size-linear measures, including the unqualified Greeks ``delta``,
        ``gamma`` and ``vega``, are position-sized (multiplied by the signed
        position quantity); ratios and levels such as ``ytm`` stay per unit.

        Returns
        -------
        dict[str, Any]
            Each value carries the position's native ``currency`` — non-summable
            metrics are quoted in it — and its ``metrics`` mapping.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def skipped_metrics(self) -> list[Any]:
        """
        Metric values excluded from aggregation because they were non-finite.

        Returns
        -------
        list[Any]
            A non-empty list means aggregation is incomplete; each entry records
            the ``position_id``, ``metric_id`` and the offending ``value``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def degraded_positions(self) -> list[str]:
        """
        Positions that carried no risk measures because their valuation fell
        back to PV-only.

        Returns
        -------
        list[str]
            Position identifiers contributing zero to every total without a
            ``skipped_metrics`` entry — the only signal that the aggregate is
            partial.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def inapplicable_positions(self) -> dict[str, list[str]]:
        """
        Positions each requested metric was not computed for, keyed by metric.

        A position whose instrument type has no calculator for a requested
        metric contributes nothing to that metric's total. Usually it has no
        such exposure, but not always (a basket of bonds has rate risk and no
        ``dv01`` calculator), so read each total together with this mapping.

        Returns
        -------
        dict[str, list[str]]
            Position identifiers per metric identifier, in portfolio order.
            Empty when every position supports every requested metric.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def unaggregated_metrics(self) -> list[str]:
        """
        Metric identifiers present in ``by_position`` that were not aggregated
        into a portfolio total because they are not summable across positions.

        Returns
        -------
        list[str]
            Sorted, de-duplicated metric ids (for example ``ytm`` or
            ``duration``); per-position values remain in ``by_position``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def metric_series(
        self,
        base: str,
    ) -> list[tuple[list[str], float, dict[str, float]]]:
        """
        Return decoded components, total, and entity values in wire order.

        Entity mappings preserve Rust ``IndexMap`` insertion order. Canonical wire keys decode to unique coordinates.

        Parameters
        ----------
        base : str
            Metric namespace prefix used to select matching metric series.

        Returns
        -------
        list[tuple[list[str], float, dict[str, float]]]
            Ordered ``(components, total, by_entity)`` entries below ``base``;
            the scalar base entry is excluded.

        Notes
        -----
        An unknown canonical prefix returns an empty list.

        Raises
        ------
        ValueError
            If the base metric key is not canonically encoded.
        """
        ...

    def get_metric(self, metric_id: str) -> dict[str, Any] | None:
        """
        One aggregated metric.

        Parameters
        ----------
        metric_id : str
            Fully qualified metric key (for example ``"dv01"``).

        Returns
        -------
        dict[str, Any] | None
            ``{"metric_id", "total", "by_entity"}`` or ``None`` when the
            metric was not aggregated.

        Notes
        -----
        This method does not raise; an absent key yields ``None``.
        """
        ...

    def get_position_metrics(self, position_id: str) -> dict[str, Any] | None:
        """
        One position's raw metrics.

        Parameters
        ----------
        position_id : str
            Position identifier.

        Returns
        -------
        dict[str, Any] | None
            ``{"currency", "metrics"}`` or ``None`` when absent.

        Notes
        -----
        This method does not raise; an absent key yields ``None``.
        """
        ...

    def get_total(self, metric_id: str) -> float | None:
        """
        Portfolio total of one aggregated metric.

        Parameters
        ----------
        metric_id : str
            Fully qualified metric key.

        Returns
        -------
        float | None
            Sum across positions, or ``None`` when absent.

        Notes
        -----
        This method does not raise; an absent key yields ``None``.
        """
        ...

    def require_total(self, metric_id: str) -> float:
        """
        Portfolio total of one aggregated metric, raising when it is absent.

        Binds the Rust method ``PortfolioMetrics::require_total``.

        Parameters
        ----------
        metric_id : str
            Fully qualified metric key (for example ``"dv01"`` or
            ``"bucketed_dv01::USD-OIS::10y"``).

        Returns
        -------
        float
            Sum across positions in the portfolio base currency.

        Raises
        ------
        KeyError
            If no aggregate was produced for ``metric_id``.

        Examples
        --------
        >>> from finstack_quant.portfolio import PortfolioMetrics
        >>> metrics = PortfolioMetrics.from_json('{"aggregated":{},"by_position":{}}')
        >>> try:
        ...     metrics.require_total("dv01")
        ... except KeyError:
        ...     print("missing")
        missing
        """
        ...

    def bucketed_table(self, base: str) -> ArrowTable:
        """Present the decoded portfolio risk buckets for one metric as an ArrowTable.

        Parameters
        ----------
        base : str
            Canonical base metric identifier for the bucket series, such as
            ``"bucketed_dv01"``. An unbucketed aggregate under this key is excluded.

        Returns
        -------
        ArrowTable
            One row per bucket in aggregation order with columns ``components``
            (JSON-serialized list of ordered identifiers), ``total`` (in portfolio
            base currency and the metric's risk units) and ``by_entity``
            (JSON-serialized mapping of entity totals in the same units). When
            there are no buckets, the table retains its columns.

        Raises
        ------
        ValueError
            If the base metric identifier is invalid.
        """

    def to_arrow(self) -> ArrowTable:
        """
        Export the portfolio-wide aggregated metrics as an :class:`~finstack_quant.core.table.ArrowTable`.

        One row per entry of the ``aggregated`` map, in canonical Rust
        ``IndexMap`` insertion order. Built from the canonical Rust
        ``aggregated_metrics_to_table`` envelope so the table cannot drift
        from the Rust table export. The per-entity breakdown is not
        flattened here — reach it through :meth:`metric_series`.

        Returns
        -------
        ArrowTable
            One row per aggregated metric; columns ``metric_id``, ``total``
            (sum across positions; only summable metrics are aggregated) and
            the completeness counts ``positions_degraded`` (PV-only fallbacks,
            in no total), ``positions_inapplicable`` (no calculator for that
            metric) and ``values_skipped`` (non-finite values left out).

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the portfolio-wide aggregated metrics as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per aggregated metric; columns as :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the portfolio-wide aggregated metrics as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per aggregated metric; columns as :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the portfolio-wide aggregated metrics as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per aggregated metric; columns as :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_position_table(self) -> ArrowTable:
        """
        Export the raw per-position metric values in long format as an
        :class:`~finstack_quant.core.table.ArrowTable`.

        One row per ``(position, metric)`` pair — the row count is the total
        number of metric values across positions, not the number of positions.
        Built from the canonical Rust ``metrics_to_table`` envelope so the
        table cannot drift from the Rust table export.

        Columns: ``metric_id``, ``position_id``, ``currency`` (the position's
        native currency; non-summable metrics are quoted in it), ``value``.

        Returns
        -------
        ArrowTable
            Long-format per-position metric values.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

def aggregate_metrics(
    valuation: PortfolioValuation,
) -> PortfolioMetrics:
    """
    Aggregate portfolio metrics from a valuation.

    Metrics are aggregated in the valuation's base currency. Each out-of-base
    position's metrics convert with the spot rate its valuation stamped
    (``PositionValue.fx_rate``), the same factor that converted its PV, so no
    market is needed.

    Parameters
    ----------
    valuation : PortfolioValuation
        Valuation to aggregate; its base currency is the aggregation currency.

    Returns
    -------
    PortfolioMetrics
        Typed aggregate-metrics wrapper with ``aggregated`` /
        ``by_position`` getters and DataFrame exits; use
        serialize with ``to_json()`` for the wire string.

    Raises
    ------
    TypeError
        If ``valuation`` is not a ``PortfolioValuation``.
    KeyError
        If an out-of-base position carries no stamped FX rate (a hand-built
        or edited valuation).

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, aggregate_metrics, value_portfolio
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> valuation = value_portfolio(Portfolio.from_json(spec), MarketContext())
    >>> aggregate_metrics(valuation).aggregated
    {}
    """
    ...
