"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/attribution.rs``."""

from __future__ import annotations

import datetime
from collections.abc import Sequence
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.core import FinstackConfig
from finstack_quant.attribution import PnlAttribution
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.portfolio._container import Portfolio
from finstack_quant.reporting.accessors import PortfolioAttributionPlots

class ReconciliationReport(_FactoryOnly):
    """
    Reconciliation of an attribution's effect buckets against its total.

    Returned by :meth:`PortfolioAttribution.reconciliation_check` (factor
    buckets plus FX translation against ``total_pnl``, in the portfolio base
    currency) and by :meth:`FiAttributionResult.reconciliation_check` (the five
    Campisi effect totals against ``active_return``, in return units).

    Examples
    --------
    >>> from finstack_quant.portfolio import ReconciliationReport
    >>> doc = '{"closure_error": 0.0, "is_reconciled": true, "tolerance": 0.01}'
    >>> ReconciliationReport.from_json(doc).is_reconciled
    True
    """

    @property
    def closure_error(self) -> float:
        """
        Closure error: the total minus the sum of every bucket.

        The sum includes the attribution's own ``residual`` bucket (the P&L no
        factor explains), so this is not that residual: it checks that the
        buckets, residual included, add back to ``total_pnl`` (or the active
        return for Campisi), and is zero up to rounding for a consistent
        attribution even when ``residual`` is large.

        Returns
        -------
        float
            Closure error in the portfolio base currency (P&L attribution) or
            in return units (Campisi attribution).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_reconciled(self) -> bool:
        """
        Whether ``abs(closure_error) <= tolerance`` and attribution is valid.

        Returns
        -------
        bool
            ``False`` when a P&L attribution was flagged invalid, regardless
            of residual.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tolerance(self) -> float:
        """
        Absolute tolerance used for the check.

        Returns
        -------
        float
            Tolerance in the units of ``closure_error``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Single-row :class:`~finstack_quant.core.table.ArrowTable` view of the report.

        Columns: ``closure_error``, ``is_reconciled``, ``tolerance``.

        Returns
        -------
        ArrowTable
            One row with the pinned column schema.

        Raises
        ------
        ValueError
            If the report cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Single-row pandas ``DataFrame`` view of the report.

        Returns
        -------
        pd.DataFrame
            One row with the pinned column schema.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Single-row Polars ``DataFrame`` view of the report.

        Returns
        -------
        pl.DataFrame
            One row with the pinned column schema.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Single-row ``pyarrow.Table`` view of the report.

        Returns
        -------
        pyarrow.Table
            One row with the pinned column schema.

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
        Serialize to a compact JSON string.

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

    @staticmethod
    def from_json(json: str) -> ReconciliationReport:
        """
        Deserialize from JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json`.

        Returns
        -------
        ReconciliationReport
            Reconstructed report.

        Examples
        --------
        >>> from finstack_quant.portfolio import ReconciliationReport
        >>> doc = '{"closure_error": 0.0, "is_reconciled": true, "tolerance": 0.01}'
        >>> ReconciliationReport.from_json(doc).is_reconciled
        True

        Raises
        ------
        ValueError
            If the payload is not valid ``ReconciliationReport`` JSON.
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

class PortfolioAttribution(_FactoryOnly):
    """
    Rust-computed portfolio P&L attribution in portfolio base currency.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, attribute_portfolio_pnl
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> result = attribute_portfolio_pnl(
    ...     Portfolio.from_json(spec), MarketContext(), MarketContext(), "2025-01-01", "2025-01-02", "parallel"
    ... )
    >>> result.total_pnl.amount == 0
    True
    """

    def to_json(self) -> str:
        """
        Serialize the complete canonical attribution payload.

        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioAttribution`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PortfolioAttribution:
        """
        Deserialize a `PortfolioAttribution` from JSON produced by :meth:`to_json`.

        Completes the wire round-trip, which is also what makes this type
        picklable.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        PortfolioAttribution
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the serialized schema.

        Examples
        --------
        >>> from finstack_quant.portfolio import PortfolioAttribution
        >>> try:
        ...     PortfolioAttribution.from_json("{}")
        ... except ValueError as exc:
        ...     "missing field" in str(exc)
        True
        """
        ...

    def reconciliation_check(self, tolerance: float) -> ReconciliationReport:
        """
        Check that the factor buckets plus FX translation reconcile to ``total_pnl``.

        Parameters
        ----------
        tolerance : float
            Absolute tolerance in base-currency units (``0.01`` for one cent).

        Returns
        -------
        ReconciliationReport
            Typed report with ``closure_error``, ``is_reconciled`` and
            ``tolerance``; ``is_reconciled`` is forced ``False`` when
            ``result_invalid`` is set.

        Notes
        -----
        This method does not raise; it returns the computed report.
        """
        ...

    @property
    def plot(self) -> PortfolioAttributionPlots:
        """
        Charts of this attribution.

        ``attribution.plot()`` bridges the book's P&L factor by factor to the total.
        See :class:`~finstack_quant.reporting.accessors.PortfolioAttributionPlots`.

        Returns
        -------
        PortfolioAttributionPlots
            Chart helper bound to this attribution.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def by_position(self) -> dict[str, PnlAttribution]:
        """
        Per-position attributions in each instrument's native currency.

        Returns
        -------
        dict[str, PnlAttribution]
            Typed attributions keyed by position id in canonical order. They
            exclude FX translation, so they do not sum to the base-currency
            aggregates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def compare(attributions: Sequence[PortfolioAttribution]) -> ArrowTable:
        """
        Collect several portfolio attributions side by side, one row each.

        Use it to read different methods or factor orderings of the same move
        (parallel against waterfall) bucket by bucket.

        Parameters
        ----------
        attributions : Sequence[PortfolioAttribution]
            Results in the intended row order, each in its own portfolio base
            currency.

        Returns
        -------
        ArrowTable
            The columns of :meth:`to_arrow` (``currency``, ``total_pnl``, the
            factor buckets, ``residual`` and ``result_invalid``), one row per
            input. An empty sequence gives the same columns with zero rows.

        Raises
        ------
        TypeError
            If an item is not a :class:`PortfolioAttribution`.
        ValueError
            If the table cannot be built.

        Examples
        --------
        >>> from finstack_quant.portfolio import PortfolioAttribution
        >>> PortfolioAttribution.compare([]).num_rows
        0
        """
        ...

    def to_position_table(self) -> ArrowTable:
        """
        Export per-position native-currency attributions, one row per position.

        Each row is ``position_id`` followed by the canonical Rust wide row of
        that position's attribution, the same columns as
        :meth:`finstack_quant.attribution.PnlAttribution.to_arrow`.

        Returns
        -------
        ArrowTable
            Columns ``position_id``, ``instrument_id``, ``method``, ``t0``,
            ``t1``, ``currency`` (native), ``total_pnl``,
            ``mark_to_market_pnl``, ``pv_t0``, ``pv_t1``, ``carry``,
            ``rates_curves_pnl``, ``credit_curves_pnl``,
            ``inflation_curves_pnl``, ``correlations_pnl``, ``fx_pnl``,
            ``fx_translation_pnl``, ``vol_pnl``, ``cross_factor_pnl``,
            ``model_params_pnl``, ``market_scalars_pnl``, ``residual``,
            ``residual_pct``, ``num_repricings`` (int64) and
            ``result_invalid`` (bool). Amounts are float64; optional
            amounts are null when the method did not record them.

        Raises
        ------
        ValueError
            If a position attribution mixes currencies across its factors.
        """
        ...

    def pct_of_total(self, amount: float) -> float | None:
        """
        Signed share of ``total_pnl`` represented by ``amount``, in percentage points.

        Parameters
        ----------
        amount : float
            Signed P&L amount in the base currency of ``total_pnl``.

        Returns
        -------
        float or None
            ``amount / total_pnl * 100.0`` in signed percentage points, or
            ``None`` when ``total_pnl`` is effectively zero (within half a unit
            of the base currency's default output scale).

        Notes
        -----
        This method does not raise.
        """
        ...

    def explained_pct_of_total(self) -> float | None:
        """
        Share of ``total_pnl`` accounted for by the sum of all twelve buckets, in percentage points.

        Sums the eleven factor buckets (including ``fx_translation_pnl``) and
        ``residual`` with Neumaier summation in Rust.

        Returns
        -------
        float or None
            Signed percentage of ``total_pnl`` explained by the twelve buckets,
            or ``None`` when ``result_invalid`` is ``True``, ``total_pnl`` is
            effectively zero, or any bucket amount is non-finite.

        Notes
        -----
        This method does not raise.
        """
        ...

    def pct_of_total_by_bucket(self) -> list[dict[str, Any]]:
        """
        Every base-currency money bucket with its share of total P&L, in field order.

        Lists the eleven factor buckets (``fx_translation_pnl`` included) and
        ``residual``, the amounts :meth:`reconciliation_check` adds up, so a
        report reads the buckets from Rust instead of naming them.
        ``total_pnl`` is the headline value, not a bucket, and the
        native-currency :attr:`by_position` detail is not listed.

        Returns
        -------
        list[dict[str, Any]]
            One record per bucket: ``field`` (the attribute's wire name),
            ``amount`` (``{"amount": str, "currency": str}`` in the base
            currency) and ``pct_of_total`` (signed percentage points, or
            ``None`` when ``total_pnl`` is effectively zero, within half a unit
            of the base currency's default output scale).

        Notes
        -----
        This method does not raise.
        """
        ...

    def explain(self) -> str:
        """
        Human-readable explanation tree of the portfolio-level buckets.

        Returns
        -------
        str
            Multi-line tree listing each bucket and its share of ``total_pnl``.

        Notes
        -----
        This method does not raise; it formats stored values.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the portfolio-level factor totals as a single-row
        :class:`~finstack_quant.core.table.ArrowTable`.

        Every ``Money`` aggregate is flattened to a float column plus one
        shared ``currency`` column; the per-position nested breakdown stays on
        :attr:`by_position`.

        Columns: ``currency``, ``total_pnl``, ``carry``, ``rates_curves_pnl``,
        ``credit_curves_pnl``, ``inflation_curves_pnl``, ``correlations_pnl``,
        ``fx_pnl``, ``fx_translation_pnl``, ``cross_factor_pnl``, ``vol_pnl``,
        ``model_params_pnl``, ``market_scalars_pnl``, ``residual``,
        ``result_invalid``.

        Returns
        -------
        ArrowTable
            Exactly one row.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the portfolio-level factor totals as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Exactly one row; concatenate rows across attribution runs to build
            a P&L time series.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the portfolio-level factor totals as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            Exactly one row of portfolio-level attribution totals.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the portfolio-level factor totals as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Exactly one row of portfolio-level attribution totals.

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
    def total_pnl(self) -> Money:
        """
        Total portfolio P&L between the two market snapshots.

        Returns
        -------
        Money
            Base-currency total; the factor components below decompose it.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def carry(self) -> Money:
        """
        Carry (time decay plus coupon/dividend income) component of total P&L.

        Returns
        -------
        Money
            Base-currency carry. Positive when the passage of time earns income.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rates_curves_pnl(self) -> Money:
        """
        P&L attributed to interest-rate (discount and forward) curve moves.

        Returns
        -------
        Money
            Base-currency rates component. Excludes credit and inflation curves, which are reported separately.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def credit_curves_pnl(self) -> Money:
        """
        P&L attributed to credit-spread / hazard-rate curve moves.

        Returns
        -------
        Money
            Base-currency credit component, from spread and hazard-rate moves only.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def inflation_curves_pnl(self) -> Money:
        """
        P&L attributed to inflation curve moves.

        Returns
        -------
        Money
            Base-currency inflation component, from index-curve moves only.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlations_pnl(self) -> Money:
        """
        P&L attributed to correlation-input moves.

        Returns
        -------
        Money
            Base-currency correlation component, from correlation inputs only.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_pnl(self) -> Money:
        """
        P&L attributed to FX spot/forward moves on FX-sensitive instruments.

        Returns
        -------
        Money
            Distinct from :attr:`fx_translation_pnl`, which covers restating
            unchanged foreign-currency values into the base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_translation_pnl(self) -> Money:
        """
        P&L from translating non-base-currency values at the new FX rates.

        Returns
        -------
        Money
            Base-currency translation effect only; economic FX exposure is reported in ``fx_pnl``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cross_factor_pnl(self) -> Money:
        """
        Second-order P&L from joint moves of two or more factors.

        Returns
        -------
        Money
            Base-currency interaction term. Non-zero only when factors move jointly, and not attributable to any single factor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def vol_pnl(self) -> Money:
        """
        P&L attributed to implied-volatility surface moves.

        Returns
        -------
        Money
            Base-currency volatility component, from implied-vol surface moves only.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def model_params_pnl(self) -> Money:
        """
        P&L attributed to changes in calibrated model parameters.

        Returns
        -------
        Money
            Base-currency model component, from recalibration rather than market moves.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def market_scalars_pnl(self) -> Money:
        """
        P&L attributed to scalar market inputs (spots, dividends, recoveries).

        Returns
        -------
        Money
            Base-currency scalar component, covering inputs that are not curves or surfaces.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def residual(self) -> Money:
        """
        Unexplained P&L left after every factor has been attributed.

        Returns
        -------
        Money
            ``total_pnl`` less the sum of all factor components. Check it
            against a tolerance with :meth:`reconciliation_check`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def result_invalid(self) -> bool:
        """
        Whether Rust flagged the attribution as unusable.

        Returns
        -------
        bool
            ``True`` when at least one position produced non-finite
            sensitivities or failed residual computation. Aggregating an
            invalid result across instruments is not meaningful.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_policy(self) -> dict[str, object] | None:
        """
        FX policy applied translating positions into the base currency.

        Returns
        -------
        dict[str, object] | None
            ``{"strategy": str, "target_currency": str | None, "notes": str}``
            (factors at T1 FX, the opening principal's FX move in
            ``fx_translation_pnl``); ``None`` when every position is already in
            the base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def notes(self) -> list[str]:
        """
        Diagnostic notes merged from the position attributions.

        Returns
        -------
        list[str]
            Notes in position order; empty when no position recorded one.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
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

def attribute_portfolio_pnl(
    portfolio: Portfolio,
    market_t0: MarketContext,
    market_t1: MarketContext,
    as_of_t0: datetime.date | str,
    as_of_t1: datetime.date | str,
    method: str | dict[str, Any],
    config: FinstackConfig | None = None,
) -> PortfolioAttribution:
    """
    Attribute portfolio P&L with Rust-owned aggregation and FX translation.

    Parameters
    ----------
    portfolio : Portfolio
        Built portfolio being attributed.
    market_t0 : MarketContext
        Opening market context at the start of the P&L interval.
    market_t1 : MarketContext
        Closing market context at the end of the P&L interval.
    as_of_t0 : datetime.date | str
        ISO-8601 opening valuation date associated with ``market_t0``.
    as_of_t1 : datetime.date | str
        ISO-8601 closing valuation date associated with ``market_t1``.
    method : str or dict[str, Any]
        Attribution-method label (``"parallel"`` or ``"metrics_based"``) or a
        method configuration dict understood by Rust. A string is a label; it
        is not read as JSON text.
    config : FinstackConfig or None
        Numeric configuration: a ``finstack_quant.core.config.FinstackConfig`` object or its serde
        ``dict`` (``rounding`` with its two scale policies is required; ``tolerances`` and
        ``extensions`` are optional). ``None`` uses the default configuration.

    Returns
    -------
    PortfolioAttribution
        Base-currency P&L decomposition by position, market move, and residual.

    Raises
    ------
    TypeError
        If a portfolio, market, method, or configuration input has an unsupported type.
    ValueError
        If either ISO date, or the attribution method or configuration is
        invalid.
    KeyError
        If a curve or other market datum a position prices from is missing
        at either date, or an FX rate needed for the base currency is
        unavailable.
    RuntimeError
        If valuation or attribution fails in computation.
    PortfolioError
        A ``ValueError`` subclass raised when the attribution fails
        validation.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, attribute_portfolio_pnl
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> result = attribute_portfolio_pnl(
    ...     Portfolio.from_json(spec), MarketContext(), MarketContext(), "2025-01-01", "2025-01-02", "parallel"
    ... )
    >>> result.total_pnl.amount == 0
    True
    """
    ...

class ReportingBasis:
    """Common valuation and realized-return conventions for an attribution period.

    Examples
    --------
    >>> from finstack_quant.portfolio import ReportingBasis
    >>> basis = ReportingBasis("portfolio", "benchmark", "reinvested", "dirty-settlement", "USD-close", "net-of-fees")
    """

    def __init__(
        self, portfolio_series_id: str, benchmark_series_id: str, return_policy: str, valuation: str, fx: str, fees: str
    ) -> None:
        """Identify the same reporting conventions for both sides.

        Parameters
        ----------
        portfolio_series_id : str
            Nonempty identifier of the portfolio realized return series.
        benchmark_series_id : str
            Nonempty identifier of the benchmark realized return series.
        return_policy : str
            Named total-return convention, including reinvestment.
        valuation : str
            Named valuation cut, settlement and observed price convention.
        fx : str
            Named FX translation policy and basis.
        fees : str
            Named fee inclusion and treatment policy.

        Raises
        ------
        TypeError
            If any convention is not supplied as text.
        """
        ...

    @property
    def portfolio_series_id(self) -> str:
        """Identifier of the portfolio realized return series.

        Returns
        -------
        str
            Nonempty series label identifying the portfolio return history.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def benchmark_series_id(self) -> str:
        """Identifier of the benchmark realized return series.

        Returns
        -------
        str
            Nonempty series label identifying the benchmark return history.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def return_policy(self) -> str:
        """Total-return calculation and cashflow reinvestment convention.

        Returns
        -------
        str
            Policy label describing how realized total returns are constructed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def valuation(self) -> str:
        """Valuation cut, settlement convention, and observed price basis.

        Returns
        -------
        str
            Policy label identifying how holdings are priced at period boundaries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx(self) -> str:
        """Foreign-exchange translation policy shared by both sides.

        Returns
        -------
        str
            FX translation convention label for multi-currency conversion.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fees(self) -> str:
        """Fee inclusion and treatment convention for reported returns.

        Returns
        -------
        str
            Policy label indicating gross-of-fees or net-of-fees reporting.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_json(self) -> str:
        """Serialize this ReportingBasis to canonical JSON.

        Returns
        -------
        str
            Compact JSON recording the portfolio and benchmark series identifiers and their reporting conventions.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ReportingBasis:
        """Restore a ReportingBasis from its canonical JSON.

        Parameters
        ----------
        json : str
            JSON produced by the corresponding `to_json()` method.

        Returns
        -------
        ReportingBasis
            Reconstructed value retaining the portfolio and benchmark series identifiers and their reporting conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or its fields do not match the wire types.

        Examples
        --------
        >>> from finstack_quant.portfolio import ReportingBasis
        >>> basis = ReportingBasis("P", "B", "reinvested", "dirty", "USD", "net")
        >>> ReportingBasis.from_json(basis.to_json()).to_json() == basis.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Pickle this value using its canonical ReportingBasis JSON."""
        ...
