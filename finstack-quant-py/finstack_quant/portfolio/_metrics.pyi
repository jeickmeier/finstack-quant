"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/metrics.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.portfolio import AggregatedMetric, MetricSeriesEntry, PositionMetrics, SkippedMetric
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
    def aggregated(self) -> dict[str, AggregatedMetric]:
        """Return complete totals with one financial basis per key.

        Returns
        -------
        dict[str, AggregatedMetric]
            Totals with their basis, currency for money, optional theta
            horizon and entity breakdown. Partial or ambiguous keys appear
            only in ``subtotals``.

        Raises
        ------
        ValueError
            If the stored totals cannot be converted to Python values.
        """
        ...

    @property
    def subtotals(self) -> dict[str, list[AggregatedMetric]]:
        """Inspect incompatible financial bases and incomplete contributions.

        Returns
        -------
        dict[str, list[AggregatedMetric]]
            Groups by key and basis. Each group retains its entity amounts,
            currency for monetary contributions, realized theta period where
            applicable and ``missing_positions``. Empty if there are no groups.

        Raises
        ------
        ValueError
            If the stored subtotals cannot be converted to Python values.
        """
        ...

    @property
    def by_position(self) -> dict[str, PositionMetrics]:
        """Read measures and unit declarations for each holding.

        Returns
        -------
        dict[str, PositionMetrics]
            Values include the holding's native currency, signed position-sized
            sensitivities and unchanged levels or ratios. Inspect ``metric_bases``
            for the unit and shock convention. Quantities remain in factor units.
            Isolated failures include ``metric_failure`` with the cause and
            the withheld keys.

        Raises
        ------
        ValueError
            If the stored positions cannot be converted to Python values.
        """
        ...

    @property
    def skipped_metrics(self) -> list[SkippedMetric]:
        """
        Metric values excluded from aggregation because they were non-finite.

        Returns
        -------
        list[SkippedMetric]
            Each skipped value records the ``position_id``, ``metric_id`` and
            its non-finite ``value`` as ``"NaN"``, ``"inf"`` or ``"-inf"``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def degraded_positions(self) -> list[str]:
        """
        Positions with an admitted mark and a failed risk batch.

        Returns
        -------
        list[str]
            Holdings with withheld risk. Inspect ``subtotals`` for the
            missing contributions to each affected measure.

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
    ) -> list[MetricSeriesEntry]:
        """
        Read decoded risk groups with units and coverage in Rust order.

        Multiple financial bases may share the same coordinates.

        Parameters
        ----------
        base : str
            Metric namespace prefix used to select matching metric series.

        Returns
        -------
        list[MetricSeriesEntry]
            Each entry carries ``components``, ``total``, ``by_entity``, ``basis``,
            ``currency``, ``theta_period_days`` and ``missing_positions``.
            Check ``complete`` before using a group as a key-only total.
            The scalar base is excluded.

        Notes
        -----
        An unknown canonical prefix returns an empty list.

        Raises
        ------
        ValueError
            If the base metric key is not canonically encoded.
        """
        ...

    def get_metric(self, metric_id: str) -> AggregatedMetric | None:
        """
        One aggregated metric.

        Parameters
        ----------
        metric_id : str
            Fully qualified metric key (for example ``"dv01"``).

        Returns
        -------
        AggregatedMetric | None
            Complete sum with basis and entity breakdown, or ``None``
            when the metric is absent, incomplete or ambiguous.

        Notes
        -----
        This method does not raise; an absent key yields ``None``.
        """
        ...

    def get_position_metrics(self, position_id: str) -> PositionMetrics | None:
        """
        Read one position's reported metrics.

        Parameters
        ----------
        position_id : str
            Position identifier.

        Returns
        -------
        PositionMetrics | None
            Position-sized sensitivities, levels and declared bases, or ``None``
            for an unknown holding.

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
            Complete sum, or ``None`` when absent, ambiguous or incomplete.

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
            Complete sum in reporting currency for money or original factor units for quantities.

        Raises
        ------
        KeyError
            If ``metric_id`` is unknown to the valuation.
        ValueError
            If the key has incompatible financial bases, incomplete coverage or
            no available additive contribution.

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
            One row per bucket in aggregation order. The decoded key
            components become text columns ``component_1`` ... ``component_k``
            (``k`` the most any row has, at least one; null where a row has
            fewer): for ``bucketed_dv01::USD-OIS::10y`` the curve ``USD-OIS``
            and the tenor ``10y``. Then ``total`` (in portfolio base currency
            and the metric's risk units), ``by_entity`` (JSON-serialized entity
            totals), the basis as ``aggregation`` (e.g. ``native_money``) and
            ``shock`` (e.g. ``direct_rate``, ``rate_quote``), optional
            ``currency``, ``theta_period_days``, JSON-encoded
            ``missing_positions`` and a boolean ``complete`` flag for
            eligibility as a key-only total. Empty results keep one
            ``component_1`` column and the others.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.portfolio import PortfolioMetrics
        >>> basis = {"aggregation": "native_money", "shock": "direct_rate"}
        >>> metrics = PortfolioMetrics.from_json(
        ...     json.dumps({
        ...         "aggregated": {
        ...             "bucketed_dv01::USD-OIS::10y": {
        ...                 "metric_id": "bucketed_dv01::USD-OIS::10y",
        ...                 "basis": basis,
        ...                 "currency": "USD",
        ...                 "total": -1.0,
        ...                 "by_entity": {},
        ...             }
        ...         },
        ...         "by_position": {},
        ...     })
        ... )
        >>> [
        ...     (r["component_1"], r["component_2"], r["shock"], r["total"])
        ...     for r in metrics.bucketed_table("bucketed_dv01").to_records()
        ... ]
        [('USD-OIS', '10y', 'direct_rate', -1.0)]

        Raises
        ------
        ValueError
            If the base metric identifier is invalid.
        """

    def bucketed_wide_table(self, base: str) -> ArrowTable:
        """Present a two-level bucket series as a ladder, tenors across.

        Parameters
        ----------
        base : str
            Canonical base metric identifier, such as ``"bucketed_dv01"``.
            An unmatched base gives no rows.

        Returns
        -------
        ArrowTable
            One row per first key component and shock, in first-occurrence
            order: ``component_1`` (for ``bucketed_dv01::USD-OIS::10y`` the
            curve ``USD-OIS``), ``shock`` (e.g. ``direct_rate``), then one
            column per second component (``10y``). When every second
            component is a tenor the columns run from shortest to longest,
            otherwise in first-occurrence order. Cells are the bucket totals
            in portfolio base currency and the metric's risk units, null where
            the row has no such bucket. Keys with other than two components
            are left out.

        Raises
        ------
        ValueError
            If the base identifier is invalid or two buckets share a row and
            column.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.portfolio import PortfolioMetrics
        >>> basis = {"aggregation": "native_money", "shock": "direct_rate"}
        >>> bucket = lambda key, total: {
        ...     "metric_id": key,
        ...     "basis": basis,
        ...     "currency": "USD",
        ...     "total": total,
        ...     "by_entity": {},
        ... }
        >>> metrics = PortfolioMetrics.from_json(
        ...     json.dumps({
        ...         "aggregated": {
        ...             "bucketed_dv01::USD-OIS::10y": bucket("bucketed_dv01::USD-OIS::10y", -2.0),
        ...             "bucketed_dv01::USD-OIS::2y": bucket("bucketed_dv01::USD-OIS::2y", -1.0),
        ...         },
        ...         "by_position": {},
        ...     })
        ... )
        >>> metrics.bucketed_wide_table("bucketed_dv01").to_pandas().values.tolist()
        [['USD-OIS', 'direct_rate', -1.0, -2.0]]
        """

    def to_arrow(self) -> ArrowTable:
        """
        Export the portfolio-wide aggregated metrics as an :class:`~finstack_quant.core.table.ArrowTable`.

        Amounts remain split by basis and coverage, including subtotals.

        Returns
        -------
        ArrowTable
            Metric key, total, completeness counts, the basis as
            ``aggregation`` (e.g. ``native_money``) and ``shock`` (e.g.
            ``direct_rate``, ``rate_quote``, ``z_spread``), optional currency
            and theta horizon, missing position IDs encoded as JSON, and
            ``complete`` indicating eligibility for key-only lookup.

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
    def position_metrics_table(self, metrics: list[str]) -> ArrowTable:
        """Present the requested metrics per position, one row per position and one column per metric.

        Parameters
        ----------
        metrics : list[str]
            Canonical metric keys to show as columns, in column order, such as
            ``"dv01"``, ``"cs01"`` or ``"bucketed_dv01::USD-OIS::10y"``.

        Returns
        -------
        ArrowTable
            Columns ``position_id``, ``currency`` (the position's native
            currency) and one float column per requested key, named by it:
            the position's value of that metric (size-linear measures
            position-sized in the native currency, ratios and levels per
            unit), null where the position has none (inapplicable, failed or
            not computed). Rows follow position order.

        Raises
        ------
        ValueError
            If a key is not a canonical metric key or repeats.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.portfolio import PortfolioMetrics
        >>> metrics = PortfolioMetrics.from_json(
        ...     json.dumps({
        ...         "aggregated": {},
        ...         "by_position": {
        ...             "BOND": {"currency": "USD", "metrics": {"dv01": -8.0, "cs01": -3.0}},
        ...             "SWAP": {"currency": "EUR", "metrics": {"dv01": 5.0}},
        ...         },
        ...     })
        ... )
        >>> metrics.position_metrics_table(["dv01", "cs01"]).to_records()
        [{'position_id': 'BOND', 'currency': 'USD', 'dv01': -8.0, 'cs01': -3.0}, {'position_id': 'SWAP', 'currency': 'EUR', 'dv01': 5.0, 'cs01': None}]
        """
        ...

    def to_position_table(self) -> ArrowTable:
        """
        Export the raw per-position metric values in long format as an
        :class:`~finstack_quant.core.table.ArrowTable`.

        One row per ``(position, metric)`` pair — the row count is the total
        number of metric values across positions, not the number of positions.
        Built from the canonical Rust ``metrics_to_table`` envelope so the
        table cannot drift from the Rust table export.

        Each row records the metric and holding IDs, optional monetary
        currency, value, unit and, when declared, the basis as
        ``aggregation`` and ``shock`` labels (null otherwise).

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

    Money measures use the reporting FX stamped by the valuation. Named
    factor quantities stay in factor units. Only compatible, complete sums
    enter ``aggregated``. Distinct bases and partial sums are available through
    ``subtotals`` with their coverage.

    Parameters
    ----------
    valuation : PortfolioValuation
        Valuation to aggregate; its base currency is the aggregation currency.

    Returns
    -------
    PortfolioMetrics
        Typed totals, subtotals, per-position measures and coverage. Use
        ``to_json()`` to serialize the complete result.

    Raises
    ------
    TypeError
        If ``valuation`` is not a ``PortfolioValuation``.
    KeyError
        If a monetary response requires a missing or invalid FX rate.
    ValueError
        If a theta horizon is invalid or the total is outside numeric range.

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
