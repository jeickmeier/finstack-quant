"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/valuation.rs``."""

from __future__ import annotations

import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from collections.abc import Sequence
from finstack_quant._wire.portfolio import MarketFactorKey, MetricBasis
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio._container import Portfolio
from finstack_quant.reporting.accessors import PortfolioValuationPlots
from finstack_quant.valuations import ValuationResult

class PositionValue(_FactoryOnly):
    """
    Valuation of a single position inside a ``PortfolioValuation``.

    Examples
    --------
    >>> from finstack_quant.portfolio import PositionValue
    >>> doc = '{"position_id":"p1","entity_id":"e1","value_native":{"amount":"1","currency":"USD"},"value_base":{"amount":"1","currency":"USD"},"metric_scale":1.0,"risk_metrics_complete":true}'
    >>> PositionValue.from_json(doc).position_id
    'p1'
    """

    @staticmethod
    def from_json(json: str) -> PositionValue:
        """
        Parse a position value from canonical JSON.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json`.

        Returns
        -------
        PositionValue
            Reconstructed value.

        Examples
        --------
        >>> from finstack_quant.portfolio import PositionValue
        >>> doc = '{"position_id":"p1","entity_id":"e1","value_native":{"amount":"1","currency":"USD"},"value_base":{"amount":"1","currency":"USD"},"metric_scale":1.0,"risk_metrics_complete":true}'
        >>> PositionValue.from_json(doc).position_id
        'p1'

        Raises
        ------
        ValueError
            If the payload is not valid ``PositionValue`` JSON.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            Compact JSON document.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Position identifier.

        Returns
        -------
        str
            Position identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def entity_id(self) -> str:
        """
        Owning entity identifier.

        Returns
        -------
        str
            Owning entity identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def value_native(self) -> Money:
        """
        Value in the instrument's native currency.

        Returns
        -------
        Money
            Native-currency present value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def value_base(self) -> Money:
        """
        Value converted to the portfolio base currency.

        Returns
        -------
        Money
            Base-currency present value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_rate(self) -> float | None:
        """
        Spot FX rate applied to convert ``value_native`` into ``value_base``.

        Returns
        -------
        float or None
            Units of the portfolio base currency per one unit of the native
            currency, observed at the valuation date, so
            ``value_native.amount * fx_rate == value_base.amount`` up to the
            base currency's rounding. ``None`` when the native currency is the
            base currency (no FX lookup is made) and on values loaded from
            JSON written before the field existed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_triangulated(self) -> bool | None:
        """
        Whether ``fx_rate`` was triangulated through the FX pivot currency.

        Returns
        -------
        bool or None
            ``True`` when the rate was built through the FX matrix's pivot
            currency, ``False`` when it came from a direct or inverse quote,
            and ``None`` exactly when ``fx_rate`` is ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def metric_scale(self) -> float:
        """
        Linear scale applied to summable risk metrics.

        Returns
        -------
        float
            Position size and sign used to scale summable metrics.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def risk_metrics_complete(self) -> bool:
        """
        Whether every risk metric requested of this position was computed.

        A portfolio metric list is a menu offered to a heterogeneous book, so
        metrics this position's instrument type has no calculator for are
        never requested of it and do not clear this flag; they are listed on
        :attr:`inapplicable_metrics` instead.

        Returns
        -------
        bool
            ``True`` when all applicable requests completed, including PV-only requests.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def risk_error(self) -> str | None:
        """
        Original failure message for a withheld metric batch.

        Returns
        -------
        str or None
            Failure message, or ``None`` when risk metrics completed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def inapplicable_metrics(self) -> list[str]:
        """
        Requested metrics this position's instrument type cannot produce.

        :func:`value_portfolio` offers one metric list to a book of mixed
        instrument types, so each position is asked only for the entries it
        has a calculator for. This reports the remainder, making that
        narrowing visible. It is not a failure list: nothing here could have
        been computed and was not, so unlike
        :attr:`PortfolioValuation.degraded_positions` it does not mean a
        portfolio total is understated.

        Returns
        -------
        list[str]
            Metric identifiers, in request order. Empty when the position
            supports every requested metric.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.portfolio import PositionValue
        >>> doc = '{"position_id":"p1","entity_id":"e1","value_native":{"amount":"1","currency":"USD"},"value_base":{"amount":"1","currency":"USD"},"metric_scale":1.0,"risk_metrics_complete":true,"inapplicable_metrics":["delta"]}'
        >>> PositionValue.from_json(doc).inapplicable_metrics
        ['delta']
        """
        ...

    @property
    def metric_bases(self) -> dict[str, MetricBasis]:
        """Read the financial basis the owner stamped on each measure.

        Returns
        -------
        dict[str, MetricBasis]
            Full identifiers mapped to ``aggregation`` (money, factor quantity
            or position only) and ``shock`` (for example direct rates or workout
            yield). Undeclared measures have no entry.

        Raises
        ------
        ValueError
            If the metric metadata cannot be converted to a dictionary.
        """
        ...

    @property
    def valuation_result(self) -> ValuationResult | None:
        """Return the instrument valuation retained for this position.

        Returns
        -------
        ValuationResult or None
            Typed valuation with computed metrics, or None if storage was disabled.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def __repr__(self) -> str:
        """
        Return a concise debug representation.

        Returns
        -------
        str
            ``PositionValue(position_id=..., value_base=..., ...)``.

        Notes
        -----
        This method does not raise.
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

class PortfolioValuation(_FactoryOnly):
    """
    Typed wrapper around a ``PortfolioValuation`` result.

    Wrap the JSON returned by :func:`value_portfolio` once and pass the typed
    object to :func:`aggregate_metrics` to skip re-parsing.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.portfolio import PortfolioValuation
    >>> doc = {
    ...     "as_of": "2025-01-01",
    ...     "position_values": {},
    ...     "total_base_currency": {"amount": "0", "currency": "USD"},
    ...     "by_entity": {},
    ...     "fx_collapse_policy": "cashflow_date",
    ... }
    >>> PortfolioValuation.from_json(json.dumps(doc)).total_value
    0.0
    """

    @staticmethod
    def from_json(json: str) -> PortfolioValuation:
        """
        Deserialize a ``PortfolioValuation`` from JSON.

        Parameters
        ----------
        json : str
            Canonical valuation payload returned by ``value_portfolio`` or an
            equivalent serialized portfolio valuation.

        Returns
        -------
        PortfolioValuation
            Validated `PortfolioValuation` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.portfolio import PortfolioValuation
        >>> doc = {
        ...     "as_of": "2025-01-01",
        ...     "position_values": {},
        ...     "total_base_currency": {"amount": "0", "currency": "USD"},
        ...     "by_entity": {},
        ...     "fx_collapse_policy": "cashflow_date",
        ... }
        >>> valuation = PortfolioValuation.from_json(json.dumps(doc))
        >>> (valuation.total_value, valuation.base_currency)
        (0.0, 'USD')
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this valuation to canonical JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioValuation`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> PortfolioValuationPlots:
        """
        Charts of this valuation.

        ``valuation.plot()`` ranks positions by market value, and
        ``valuation.plot(by="entity")`` entities.
        See :class:`~finstack_quant.reporting.accessors.PortfolioValuationPlots`.

        Returns
        -------
        PortfolioValuationPlots
            Chart helper bound to this valuation.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def total_value(self) -> float:
        """
        Total portfolio value in ``base_currency``.

        Returns
        -------
        float
            Total portfolio value in ``base_currency``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_base_currency(self) -> Money:
        """Return the total valuation as an exact monetary amount.

        Returns
        -------
        Money
            Portfolio total in the reporting currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def base_currency(self) -> str:
        """
        Base currency code for this valuation.

        Returns
        -------
        str
            Base currency code for this valuation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def as_of(self) -> datetime.date:
        """
        Pricing date at which every position in this valuation was marked.

        Returns
        -------
        datetime.date
            Calendar date carried through from the valued portfolio; all
            discounting, accruals and FX conversions in the result are as of
            this date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_values(self) -> dict[str, PositionValue]:
        """
        Per-position valuations keyed by position id, in valuation order.

        Returns
        -------
        dict[str, PositionValue]
            Typed per-position values.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_entity(self) -> dict[str, Money]:
        """
        Base-currency totals by entity id.

        Returns
        -------
        dict[str, Money]
            Entity rollups in valuation order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def degraded_positions(self) -> list[str]:
        """
        Positions retaining their admitted PV after an isolated risk failure.

        Returns
        -------
        list[str]
            Position ids whose requested risk metrics could not be computed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_collapse_policy(self) -> str:
        """
        FX conversion policy stamped on the base-currency rollups.

        Returns
        -------
        str
            Serde name of the applied ``FxConversionPolicy`` (for example
            ``"cashflow_date"``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def get_position_value(self, position_id: str) -> PositionValue | None:
        """
        Look up one position's valuation.

        Parameters
        ----------
        position_id : str
            Position identifier.

        Returns
        -------
        PositionValue or None
            Typed valuation for the position, or ``None`` when
            ``position_id`` was not valued (as ``PortfolioMetrics.get_metric``
            returns ``None`` for an unknown metric).

        Notes
        -----
        This lookup does not raise.
        """
        ...

    def to_entity_table(self) -> ArrowTable:
        """
        Export the base-currency value of each entity as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``entity_id``, ``value`` (the entity's value in the
            portfolio base currency) and ``currency`` (that base currency),
            one row per entity in valuation order. The values add up to
            :attr:`total_value`.

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def get_entity_value(self, entity_id: str) -> Money | None:
        """
        Look up one entity's base-currency total.

        Parameters
        ----------
        entity_id : str
            Entity identifier.

        Returns
        -------
        Money or None
            Base-currency rollup for the entity, or ``None`` when
            ``entity_id`` has no valued positions.

        Notes
        -----
        This lookup does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export per-position values as an :class:`~finstack_quant.core.table.ArrowTable`.

        One row per entry of ``position_values``.

        Columns: ``position_id``, ``entity_id``, ``value_native``,
        ``value_base``, ``currency_native``, ``currency_base``, ``fx_rate``
        (float64: base-currency units per native unit applied to the row, null
        when the native currency is the base currency), ``fx_triangulated``
        (bool or null), ``risk_metrics_complete`` (bool), ``risk_error``,
        ``risk_error_kind`` and ``failed_metric`` (nullable diagnostic strings),
        and ``withheld_metrics`` and ``inapplicable_metrics`` (JSON arrays
        of metric identifiers).

        Returns
        -------
        ArrowTable
            Arrow table with one row per valued position.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export per-position values as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per valued position; values are floats and currency codes
            are strings.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export per-position values as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per valued position.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export per-position values as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per valued position.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __len__(self) -> int:
        """Number of valued positions.
        Returns
        -------
        int
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug representation.
        Returns
        -------
        str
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

def value_portfolio(
    portfolio: Portfolio,
    market: MarketContext,
    strict_risk: bool | None = None,
    metrics: list[str] | None = None,
) -> PortfolioValuation:
    """
    Value a portfolio and return its typed result.

    The result can be passed directly to :func:`aggregate_metrics`.

    Parameters
    ----------
    portfolio : Portfolio
        Built portfolio to value.
    market : MarketContext
        Market context supplying curves, quotes, and FX data.
    strict_risk : bool or None, default None
        Defaults to ``True``, which aborts on a required risk failure.
        With ``False``, an isolated metric error retains the admitted PV and
        withholds the failed batch. Inspect ``valuation_result.metric_failure``
        for the cause and withheld keys. Base validation, pricing and
        required FX errors always abort the valuation.
    metrics : list[str] or None, default None
        Metric identifiers to offer every position. ``None`` requests the
        standard portfolio risk set; an empty list performs PV-only
        valuation. Names resolve exactly as in
        :func:`finstack_quant.valuations.instruments.price_instrument`: every
        id :func:`~finstack_quant.valuations.instruments.list_standard_metrics`
        returns is accepted, and an unknown name raises ``ValueError`` listing
        the closest standard metrics.

        The list is a *menu*, not a per-position request: one list is chosen
        for a book of mixed instrument types, so each position is asked for
        exactly the entries its own instrument can compute (a composite
        position: the additive entries at least one of its legs supports),
        and the rest are reported on
        :attr:`PositionValue.inapplicable_metrics`. Narrowing covers
        structural inapplicability only — a metric an instrument does
        support but fails to compute is still governed by ``strict_risk``.
        Pricing one instrument directly with
        :func:`finstack_quant.valuations.instruments.price_instrument` keeps
        the opposite contract and rejects a metric that instrument cannot
        produce.

    Returns
    -------
    PortfolioValuation
        Typed valuation result backed directly by the Rust calculation.

    Raises
    ------
    ValueError
        If a requested metric name is neither a standard metric identifier
        nor registered in the standard metric registry.
    KeyError
        If a curve or other market datum a position prices from is missing,
        or an FX rate needed to convert a position into the base currency is
        unavailable.
    RuntimeError
        If pricing or strict risk evaluation fails in computation.
    PortfolioError
        A ``ValueError`` subclass raised when a position or the portfolio
        fails validation.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, value_portfolio
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> value_portfolio(Portfolio.from_json(spec), MarketContext()).total_value
    0.0
    """
    ...

def revalue_affected(
    portfolio: Portfolio,
    market: MarketContext,
    prior: PortfolioValuation,
    changed: Sequence[MarketFactorKey],
    strict_risk: bool | None = None,
    metrics: list[str] | None = None,
) -> PortfolioValuation:
    """
    Revalue only the positions affected by changed market inputs.

    Consults the portfolio's dependency index, reprices the positions that
    depend on ``changed`` (or on any declared input that differs between the
    market ``prior`` was valued against and ``market``) and reuses ``prior``
    for every other position. Totals and entity rollups are recomputed, so
    the result equals a full :func:`value_portfolio` on ``market``.

    Reuse requires ``prior`` to be the in-memory result of
    :func:`value_portfolio` or :func:`revalue_affected` on this same
    ``portfolio`` with the same ``strict_risk`` and ``metrics``, and an
    unchanged input to be the same object in both markets: derive ``market``
    from the prior market (for example with ``MarketContext.insert``) rather
    than rebuilding it, since an equal but reconstructed curve counts as
    changed. A valuation rebuilt with :meth:`PortfolioValuation.from_json`,
    a different portfolio or different options, or a position whose
    dependencies could not be resolved, is priced afresh with the same
    result.

    Parameters
    ----------
    portfolio : Portfolio
        Portfolio whose positions are selectively repriced.
    market : MarketContext
        Market context after the factor change has been applied.
    prior : PortfolioValuation
        Previous valuation whose unaffected positions are reused.
    changed : Sequence[MarketFactorKey]
        Market factors known to have moved, in wire form, e.g.
        ``{"curve": {"id": "USD-OIS", "kind": "discount"}}``,
        ``{"spot": "AAPL"}``, ``{"vol_surface": "SPX"}`` or
        ``{"fx": {"base": "EUR", "quote": "USD"}}``. An FX key also refreshes
        every base-currency conversion. May be empty: declared dependencies
        are still verified against the prior market.
    strict_risk : bool or None, default None
        As in :func:`value_portfolio`; defaults to ``True``.
    metrics : list[str] or None, default None
        Metric menu, as in :func:`value_portfolio`.

    Returns
    -------
    PortfolioValuation
        The patched valuation, identical to a full revaluation on ``market``.

    Raises
    ------
    ValueError
        If ``changed`` is not a sequence of market factor keys, or a metric
        name is unknown.
    KeyError
        If a curve, other market datum or FX rate a repriced position needs
        is missing.
    RuntimeError
        If pricing or strict risk evaluation fails in computation.
    PortfolioError
        A ``ValueError`` subclass raised when a position or the portfolio
        fails validation.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, revalue_affected, value_portfolio
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> portfolio = Portfolio.from_json(spec)
    >>> prior = value_portfolio(portfolio, MarketContext())
    >>> changed = [{"curve": {"id": "USD-OIS", "kind": "discount"}}]
    >>> revalue_affected(portfolio, MarketContext(), prior, changed).total_value
    0.0
    """
    ...

def aggregate_by_book(valuation: PortfolioValuation, portfolio: Portfolio) -> dict[str, Money]:
    """
    Roll position values up the portfolio's book hierarchy.

    Each book's total is the sum of its own positions' base-currency values
    plus the totals of every book in its ``child_book_ids``, recursively, so
    a parent such as ``Americas`` includes ``Credit`` and ``Credit > IG``.
    Traversal follows ``child_book_ids`` only, not ``parent_id``.

    Parameters
    ----------
    valuation : PortfolioValuation
        Valuation of ``portfolio`` supplying each position's ``value_base``.
    portfolio : Portfolio
        Portfolio supplying the book tree and the base currency of the sums.

    Returns
    -------
    dict[str, Money]
        Book ID to its rolled-up total in the portfolio base currency, for
        every book, in book order.

    Raises
    ------
    PortfolioError
        A ``ValueError`` subclass raised when ``valuation`` lacks a position
        that a book holds, a book references an unknown child, the child
        links form a cycle or nest too deeply.
    ValueError
        If a monetary addition mixes currencies or overflows.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, aggregate_by_book, value_portfolio
    >>> spec = (
    ...     '{"id":"books","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[],'
    ...     '"books":{"ROOT":{"id":"ROOT","child_book_ids":[],"position_ids":[]}}}'
    ... )
    >>> portfolio = Portfolio.from_json(spec)
    >>> totals = aggregate_by_book(value_portfolio(portfolio, MarketContext()), portfolio)
    >>> totals["ROOT"].amount
    0.0
    """
    ...
