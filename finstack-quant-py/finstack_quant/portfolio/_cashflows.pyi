"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/cashflows.rs``."""

from __future__ import annotations

import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio._container import Portfolio
from finstack_quant.reporting.accessors import PortfolioCashflowsPlots

class PortfolioCashflowPositionSummary(_FactoryOnly):
    """Describe the schedule contributed by one position to a cashflow ladder.

    Examples
    --------
    >>> from finstack_quant.portfolio import PortfolioCashflows
    >>> ladder = PortfolioCashflows.from_json(
    ...     '{"events":[],"by_position":{},"by_date":{},"position_summaries":{"p":{"position_id":"p",'
    ...     '"instrument_id":"bond","instrument_type":"bond","representation":"no_residual","event_count":0}},'
    ...     '"issues":[],"fx_collapse_policy":"cip_forward"}'
    ... )
    >>> ladder.position_summaries["p"].event_count
    0
    """

    @property
    def position_id(self) -> str:
        """Position identifier in the evaluated portfolio.

        Returns
        -------
        str
            Position identifier in the evaluated portfolio.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def instrument_id(self) -> str:
        """Identifier of the instrument producing the schedule.

        Returns
        -------
        str
            Identifier of the instrument producing the schedule.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def instrument_type(self) -> str:
        """Canonical instrument type label.

        Returns
        -------
        str
            Canonical instrument type label.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def representation(self) -> str:
        """Schedule kind: contractual, projected, placeholder or no_residual.

        Returns
        -------
        str
            Schedule kind: contractual, projected, placeholder or no_residual.

        Raises
        ------
        ValueError
            If the schedule representation cannot be encoded.
        """
        ...

    @property
    def event_count(self) -> int:
        """Count of cash settlement events contributed by the position.

        Returns
        -------
        int
            Count of cash settlement events contributed by the position.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize the position cashflow summary to its Rust wire representation.

        Returns
        -------
        str
            Compact JSON that ``PortfolioCashflowPositionSummary.from_json`` accepts.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PortfolioCashflowPositionSummary:
        """Restore the position cashflow summary from its Rust wire representation.

        Parameters
        ----------
        json : str
            JSON object with the fields and units written by ``to_json``.

        Returns
        -------
        PortfolioCashflowPositionSummary
            Reconstructed value with the stored fields.

        Raises
        ------
        ValueError
            If the JSON cannot be decoded as this wire type.

        Examples
        --------
        >>> from finstack_quant.portfolio import PortfolioCashflowPositionSummary
        >>> summary = PortfolioCashflowPositionSummary.from_json(
        ...     '{"position_id":"p","instrument_id":"bond","instrument_type":"bond",'
        ...     '"representation":"no_residual","event_count":0}'
        ... )
        >>> summary.event_count
        0
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and canonical JSON for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``from_json`` and a one-element tuple with its payload.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

class PortfolioCashflows(_FactoryOnly):
    """
    Typed wrapper around a ``PortfolioCashflows`` ladder.

    Returned by :func:`aggregate_full_cashflows`; survives multiple drill-in
    calls (:attr:`events`, :attr:`by_date`, :attr:`issues`,
    :meth:`collapse_to_base_by_date_kind`) without re-parsing.

    Examples
    --------
    >>> from finstack_quant.portfolio import PortfolioCashflows
    >>> cashflows = PortfolioCashflows.from_json(
    ...     '{"events":[],"by_position":{},"by_date":{},"position_summaries":{},"issues":[],"fx_collapse_policy":"cip_forward"}'
    ... )
    >>> (len(cashflows.by_position), len(cashflows.issues))
    (0, 0)
    """

    @staticmethod
    def from_json(json: str) -> PortfolioCashflows:
        """
        Deserialize a cashflow ladder from JSON.

        Parameters
        ----------
        json : str
            Canonical classified-cashflow payload returned by the aggregation
            API or an equivalent serialized ladder.

        Returns
        -------
        PortfolioCashflows
            Validated `PortfolioCashflows` instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or cannot be deserialized into the documented portfolio type.

        Examples
        --------
        >>> from finstack_quant.portfolio import PortfolioCashflows
        >>> cashflows = PortfolioCashflows.from_json(
        ...     '{"events":[],"by_position":{},"by_date":{},"position_summaries":{},"issues":[],"fx_collapse_policy":"cip_forward"}'
        ... )
        >>> (len(cashflows.by_position), len(cashflows.issues))
        (0, 0)
        """
        ...

    @property
    def plot(self) -> PortfolioCashflowsPlots:
        """
        Charts of this ladder.

        ``cashflows.plot(currency)`` shows net receipts and payments by date.
        See :class:`~finstack_quant.reporting.accessors.PortfolioCashflowsPlots`.

        Returns
        -------
        PortfolioCashflowsPlots
            Chart helper bound to this ladder.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def position_summaries(self) -> dict[str, PortfolioCashflowPositionSummary]:
        """Return the stored schedule summary for each position with a schedule.

        Returns
        -------
        dict[str, PortfolioCashflowPositionSummary]
            Summaries keyed by position id, including positions with no residual
            flows and intentionally empty placeholder schedules.

        Notes
        -----
        This accessor does not raise for a valid ladder.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the full cashflow ladder to canonical JSON.
        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioCashflows`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the flat ``events`` ladder as an :class:`~finstack_quant.core.table.ArrowTable`.

        One row per dated cashflow event, in the ladder's canonical
        payment-date order. ``amount`` is flattened to a float column plus a
        ``currency`` column rather than a nested dict, so a multi-currency
        ladder stays currency-safe: group by ``currency`` before summing.

        Columns: ``position_id``, ``instrument_id``, ``instrument_type``,
        ``date`` (Arrow ``date32`` / ``datetime.date``), ``amount``
        (position-scaled), ``currency``,
        ``kind`` (``"fixed"``, ``"floating"``, ``"notional"``, ...),
        ``reset_date`` (nullable Arrow ``date32`` / ``datetime.date``, ``None``
        outside floating coupons),
        ``accrual_factor``, ``rate`` (``None`` when the event carries no rate).

        Returns
        -------
        ArrowTable
            One row per event; ``len(table)`` equals ``len(cashflows)``.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the flat ``events`` ladder as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per event; ``len(df)`` equals ``len(cashflows)``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the flat ``events`` ladder as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per event.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the flat ``events`` ladder as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per event.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @property
    def events(self) -> list[dict[str, Any]]:
        """
        Flat position-scaled events in payment-date order.

        Returns
        -------
        list[dict[str, Any]]
            JSON-shaped events with ``position_id``, ``instrument_id``,
            ``instrument_type``, ``date``, ``amount`` (``{"amount",
            "currency"}``), ``kind``, ``reset_date``, ``accrual_factor``,
            ``rate``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_position(self) -> dict[str, list[dict[str, Any]]]:
        """
        Per-position event drill-down.

        Returns
        -------
        dict[str, list[dict[str, Any]]]
            Events keyed by position id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def by_date(self) -> dict[str, dict[str, dict[str, dict[str, str]]]]:
        """
        Totals by payment date, then ISO currency, then cashflow kind.

        Returns
        -------
        dict[str, dict[str, dict[str, dict[str, str]]]]
            ``{date_iso: {currency: {kind: {"amount", "currency"}}}}``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def issues(self) -> list[dict[str, Any]]:
        """
        Extraction issues recorded during aggregation.

        Returns
        -------
        list[dict[str, Any]]
            Entries with ``position_id``, ``instrument_id``,
            ``instrument_type`` and ``message``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_collapse_policy(self) -> str:
        """
        FX policy stamped for :meth:`collapse_to_base_by_date_kind`.

        Returns
        -------
        str
            Serde name of the applied ``CashflowFxPolicy``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_position_table(self) -> ArrowTable:
        """
        Export the per-position schedule summaries as an :class:`~finstack_quant.core.table.ArrowTable`.

        One row per position, in portfolio order.

        Returns
        -------
        ArrowTable
            Columns ``position_id``, ``instrument_id``, ``instrument_type``,
            ``representation`` (the schedule kind: ``"contractual"``,
            ``"projected"``, ``"placeholder"`` or ``"no_residual"``) and
            ``event_count`` (cash-settlement events the position contributed).

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def to_issues_table(self) -> ArrowTable:
        """
        Export the extraction issues as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``position_id``, ``instrument_id``, ``instrument_type``,
            ``message``; zero rows when there are no issues.

        Raises
        ------
        ValueError
            If the table cannot be built.
        """
        ...

    def net_in_currency_by_date(self, currency: Currency | str) -> list[tuple[str, float]]:
        """
        Net same-currency amounts across kinds for each payment date.

        Parameters
        ----------
        currency : Currency | str
            ISO-4217 currency whose per-date kind buckets are summed.

        Returns
        -------
        list[tuple[str, float]]
            ``(ISO date, net amount)`` pairs in ladder order; dates with no
            flows in ``currency`` are omitted.

        Raises
        ------
        TypeError
            If ``currency`` is not a ``Currency`` or an ISO-4217 code string.
        ValueError
            If ``currency`` is not a valid ISO-4217 code, or summing the per-kind
            cashflows overflows the exact decimal money range.
        PortfolioError
            If a cashflow amount's currency differs from its ladder bucket.
        """
        ...

    def collapse_to_base_by_date_kind(
        self,
        market: MarketContext,
        base_currency: Currency | str,
        as_of: datetime.date | str,
        discount_curves: dict[str, str],
    ) -> ArrowTable:
        """
        Collapse the ladder to a base-currency ``(date, kind)``
        :class:`~finstack_quant.core.table.ArrowTable`.

        Payments on or before ``as_of`` use spot FX at ``as_of``. Later
        payments use the CIP forward ``F(T) = S × DF_from(T) / DF_base(T)``.

        Parameters
        ----------
        market : MarketContext
            Market context providing the FX matrix and
            discount curves used for spot and CIP-forward conversion.
        base_currency : Currency | str
            Currency into which each classified cashflow is converted.
        as_of : datetime.date | str
            Spot/forward split date, either a date-like object or an ISO
            8601 string.
        discount_curves : dict[str, str]
            Map of ISO currency code to the id of that currency's discount
            curve in ``market``, e.g. ``{"EUR": "EUR-OIS", "USD": "USD-OIS"}``.
            Every foreign currency with a flow after ``as_of``, and
            ``base_currency`` alongside it, needs an entry; a currency code is
            never taken as a curve id. ``{}`` suffices when every foreign flow
            is on or before ``as_of``.

        Returns
        -------
        ArrowTable
            Columns ``date`` (Arrow ``date32`` / ``datetime.date``), ``kind``,
            ``amount`` (float in ``base_currency``), ``currency``; one row per
            ``(date, kind)``.

        Raises
        ------
        TypeError
            If ``market`` is not a ``MarketContext``, ``discount_curves`` is
            not a ``dict`` or one of its curve ids is not a ``str``.
        ValueError
            If the currency, date, or a ``discount_curves`` key is invalid.
        KeyError
            If an FX rate, a ``discount_curves`` entry, the mapped discount
            curve, or a discount factor required for base-currency conversion
            is unavailable; the message names the currency.
        """
        ...

    def __len__(self) -> int:
        """Number of cashflow events.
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

def aggregate_full_cashflows(
    portfolio: Portfolio,
    market: MarketContext,
    cutoff: datetime.date | str,
    include_cutoff: bool,
    allow_partial: bool | None = None,
) -> PortfolioCashflows:
    """
    Build the full classified cashflow ladder for the portfolio.

    The ladder is a cash view: only cash-settlement rows become events, so PIK
    capitalization and default write-downs (noncash balance events) are not
    exported as amounts.

    Returns a typed :class:`PortfolioCashflows` wrapper; call ``to_json()``
    to get the raw ladder or use the typed accessors to drill in.

    Parameters
    ----------
    portfolio : Portfolio
        Built portfolio to expand.
    market : MarketContext
        Market context needed for instrument cashflow generation.
    cutoff : datetime.date or str
        Earliest payment date, supplied as a date or ISO YYYY-MM-DD string.
        The portfolio valuation date still controls market observations.
    include_cutoff : bool
        Include payments on the cutoff date when true. False selects only later payments.
    allow_partial : bool or None, default None
        ``None`` uses the Rust ``CashflowAggregationOptions`` default,
        ``False``: any schedule-construction issue aborts the call. When
        ``True``, remaining positions still contribute to the ladder and
        issues are returned on :class:`PortfolioCashflows`.

    Returns
    -------
    PortfolioCashflows
        Typed event ladder with per-position, per-date, and issue drill-downs.

    Raises
    ------
    TypeError
        If the portfolio, market, date or inclusion flag has an unsupported type.
    ValueError
        If the cutoff is invalid or aggregation cannot represent a monetary result.
    PortfolioError
        If any position fails schedule construction while ``allow_partial``
        is ``False``.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, aggregate_full_cashflows
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> cashflows = aggregate_full_cashflows(Portfolio.from_json(spec), MarketContext(), "2025-01-01", True)
    >>> (len(cashflows.by_position), len(cashflows.issues))
    (0, 0)
    """
    ...
