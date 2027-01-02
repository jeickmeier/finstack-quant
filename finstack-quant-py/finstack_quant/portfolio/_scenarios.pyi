"""Stub declarations mirroring ``finstack-quant-py/src/bindings/portfolio/scenarios.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable, LabeledSeries
from finstack_quant.scenarios import ApplicationReport, ScenarioSpec
from finstack_quant.portfolio._container import Portfolio
from finstack_quant.portfolio._valuation import PortfolioValuation

from finstack_quant.core.money import Money
from finstack_quant.portfolio._attribution import PortfolioAttribution
from finstack_quant.models.factor.risk import PositionRiskSource
from finstack_quant.reporting.accessors import ScenarioPnlPlots
from finstack_quant._wire.portfolio import PortfolioValuationOptions

class ScenarioAttributionView(_FactoryOnly):
    """Market, carry, and contract attribution for one applied scenario.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, ScenarioAttributionView, attribute_scenario_pnl
    >>> from finstack_quant.scenarios import ScenarioSpec
    >>> book = Portfolio.builder("book", "USD", "2025-01-02").build()
    >>> isinstance(attribute_scenario_pnl(book, ScenarioSpec("base", []), MarketContext()), ScenarioAttributionView)
    True
    """

    @property
    def revaluation(self) -> ScenarioRevalueView:
        """Read the stressed book and application report.

        Returns
        -------
        ScenarioRevalueView
            Final valuation on the stressed market and effective date with its provenance.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def market_attribution(self) -> PortfolioAttribution:
        """Read the market and carry attribution.

        Returns
        -------
        PortfolioAttribution
            Factor attribution holding the original contracts fixed through the scenario date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def contract_pnl(self) -> ScenarioPnl:
        """Read the increment from changes to contracts.

        Returns
        -------
        ScenarioPnl
            Marked PV change from applying the contract changes on the stressed market.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def mark_pnl(self) -> ScenarioPnl:
        """Read the total change in marked portfolio value.

        Returns
        -------
        ScenarioPnl
            Opening-to-stressed PV difference in the portfolio base currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def total_pnl(self) -> Money:
        """Read economic P&L under the selected attribution method.

        Returns
        -------
        Money
            Market attribution including carry plus the contract increment.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize the scenario attribution view to its Rust wire representation.

        Returns
        -------
        str
            Compact JSON that ``ScenarioAttributionView.from_json`` accepts.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ScenarioAttributionView:
        """Restore the scenario attribution view from its Rust wire representation.

        Parameters
        ----------
        json : str
            JSON object with the fields and units written by ``to_json``.

        Returns
        -------
        ScenarioAttributionView
            Reconstructed value with the stored fields.

        Raises
        ------
        ValueError
            If the JSON cannot be decoded as this wire type.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.portfolio import Portfolio, ScenarioAttributionView, attribute_scenario_pnl
        >>> from finstack_quant.scenarios import ScenarioSpec
        >>> book = Portfolio.builder("book", "USD", "2025-01-02").build()
        >>> view = attribute_scenario_pnl(book, ScenarioSpec("base", []), MarketContext())
        >>> isinstance(ScenarioAttributionView.from_json(view.to_json()), ScenarioAttributionView)
        True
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

def attribute_scenario_pnl(
    portfolio: Portfolio,
    scenario: ScenarioSpec,
    market: MarketContext,
    *,
    method: str | dict[str, object] | None = None,
) -> ScenarioAttributionView:
    """Attribute a stressed portfolio under a market-then-contract sequence.

    Parameters
    ----------
    portfolio : Portfolio
        Opening holdings and valuation date.
    scenario : ScenarioSpec
        Ordered shocks, including any explicit date or instrument changes.
    market : MarketContext
        Unshocked inputs.
    method : str or dict or None
        Native factor method, defaulting to parallel attribution: a label
        (``"parallel"`` or ``"metrics_based"``) or a method dict. A string is
        a label; it is not read as JSON text.

    Returns
    -------
    ScenarioAttributionView
        Marked revaluation with provenance, market and carry attribution,
        and a separate contract leg measured on the stressed market.

    Raises
    ------
    ValueError
        If an input is invalid or the scenario, valuation or reconciliation fails.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, attribute_scenario_pnl
    >>> from finstack_quant.scenarios import ScenarioSpec
    >>> book = Portfolio.builder("book", "USD", "2025-01-02").build()
    >>> attribute_scenario_pnl(book, ScenarioSpec("base", []), MarketContext()).mark_pnl.total
    0.0
    """
    ...

class ScenarioPnl(_FactoryOnly):
    """
    Scenario-attributable profit and loss, in the portfolio base currency.

    Held as ``pnl`` by the :class:`ScenarioPnlBatchItem` that
    :func:`scenario_pnl` returns per scenario, beside the
    scenario :class:`~finstack_quant.scenarios.ApplicationReport`. A standalone
    ladder can carry only the headline with no positions. The batch item's
    :attr:`ScenarioPnlBatchItem.reconciliation` records the evidence needed
    to check the headline against the position amounts.

    Examples
    --------
    The built-in holding has 100 shares. A 2.5% fall from USD 10 per
    share costs USD 25 on USD 1,000 of opening value.

    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, Position, ScenarioPnl, scenario_pnl
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec
    >>> from finstack_quant.valuations.instruments import Equity
    >>> market = MarketContext().insert_price("AAPL-SPOT", 10.0, "USD")
    >>> holding = Position("holding", Equity.example(), 1.0)
    >>> book = Portfolio.builder("book", "USD", "2025-01-15").position(holding).build()
    >>> case = ScenarioSpec("down", [OperationSpec.equity_price_pct(["AAPL-SPOT"], -2.5)])
    >>> [item] = scenario_pnl(book, [case], market)
    >>> pnl = ScenarioPnl.from_json(item.pnl.to_json())
    >>> (pnl.total, pnl.currency, pnl.base_value, pnl.total_return())
    (-25.0, 'USD', 1000.0, -0.025)
    """

    @property
    def plot(self) -> ScenarioPnlPlots:
        """
        Charts of this scenario.

        ``pnl.plot()`` splits the scenario's P&L by position.
        See :class:`~finstack_quant.reporting.accessors.ScenarioPnlPlots`.

        Returns
        -------
        ScenarioPnlPlots
            Chart helper bound to this scenario.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def total(self) -> float:
        """
        Total scenario P&L in the portfolio base currency.

        Returns
        -------
        float
            Stressed less opening portfolio value, quoted in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def currency(self) -> str:
        """
        Base currency the P&L is denominated in.

        Returns
        -------
        str
            ISO 4217 code of the portfolio base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def base_value(self) -> float:
        """
        Unstressed portfolio value in the base currency.

        Returns
        -------
        float
            The portfolio's total value on the base market, quoted in
            :attr:`currency`: the denominator of :meth:`total_return`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def total_return(self) -> float:
        """
        Scenario P&L as a decimal share of the unstressed portfolio value.

        Returns
        -------
        float
            ``total / base_value``; ``-0.0172`` is a loss of 1.72% of the
            book's value.

        Raises
        ------
        PortfolioError
            A ``ValueError`` subclass raised when the unstressed portfolio
            value is zero, where no return is defined.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.portfolio import Portfolio, Position, ScenarioPnl, scenario_pnl
        >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec
        >>> from finstack_quant.valuations.instruments import Equity
        >>> market = MarketContext().insert_price("AAPL-SPOT", 20.0, "USD")
        >>> holding = Position("holding", Equity.example(), 1.0)
        >>> book = Portfolio.builder("book", "USD", "2025-01-15").position(holding).build()
        >>> case = ScenarioSpec("up", [OperationSpec.equity_price_pct(["AAPL-SPOT"], 2.5)])
        >>> [item] = scenario_pnl(book, [case], market)
        >>> pnl = ScenarioPnl.from_json(item.pnl.to_json())
        >>> (pnl.total, pnl.base_value)
        (50.0, 2000.0)
        >>> pnl.total_return()
        0.025
        """
        ...

    @property
    def by_position(self) -> dict[str, float]:
        """
        Per-position scenario P&L, keyed by position id.

        Returns
        -------
        dict[str, float]
            Base-currency amounts in the canonical Rust ``IndexMap``
            iteration order (stressed positions first, then base-only
            positions), matching :meth:`to_arrow`, :meth:`to_series`,
            and :meth:`to_json`. An empty map can carry a headline-only result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Per-position P&L ladder as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``position_id``, ``pnl``. The schema is pinned, so an empty
        ladder keeps the same dtypes as a populated one.

        Returns
        -------
        ArrowTable
            One row per position, with float ``pnl`` in :attr:`currency`.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Per-position P&L ladder as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per position, with float ``pnl`` in :attr:`currency`.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Per-position P&L ladder as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per position, with float ``pnl`` in :attr:`currency`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Per-position P&L ladder as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per position, with float ``pnl`` in :attr:`currency`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_series(self) -> LabeledSeries:
        """
        Per-position P&L as a :class:`~finstack_quant.core.table.LabeledSeries`
        indexed by position id.

        Returns
        -------
        LabeledSeries
            Float base-currency amounts named ``pnl``.

        Raises
        ------
        ValueError
            If the series cannot be constructed.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this P&L ladder to canonical JSON.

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
    def from_json(json: str) -> ScenarioPnl:
        """
        Deserialize a ``ScenarioPnl`` from JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json`, or the ``pnl``
            member of a :func:`scenario_pnl` entry.

        Returns
        -------
        ScenarioPnl
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``ScenarioPnl`` schema or its amounts have inconsistent currencies.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.portfolio import Portfolio, ScenarioPnl, scenario_pnl
        >>> from finstack_quant.scenarios import ScenarioSpec
        >>> book = Portfolio.builder("empty", "USD", "2025-01-15").build()
        >>> [item] = scenario_pnl(book, [ScenarioSpec("base", [])], MarketContext())
        >>> ScenarioPnl.from_json(item.pnl.to_json()).total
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

class ScenarioPnlBatchItem(_FactoryOnly):
    """
    One ordered result from :func:`scenario_pnl`.

    Carries the scenario identifier, its typed :class:`ScenarioPnl` ladder,
    the scenario :class:`~finstack_quant.scenarios.ApplicationReport` and
    the opening and stressed marks that reconcile the result.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, ScenarioPnlBatchItem, scenario_pnl
    >>> from finstack_quant.scenarios import ScenarioSpec
    >>> book = Portfolio.builder("empty", "USD", "2025-01-15").build()
    >>> [item] = scenario_pnl(book, [ScenarioSpec("up_10bp", [])], MarketContext())
    >>> (item.pnl.total, item.pnl.base_value, item.pnl.by_position, item.report.operations_applied)
    (0.0, 0.0, {}, 0)
    >>> ScenarioPnlBatchItem.from_json(item.to_json()).scenario_id
    'up_10bp'
    """

    @property
    def scenario_id(self) -> str:
        """
        Identifier copied from the input scenario.

        Returns
        -------
        str
            The stored label from the canonical Rust result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def scenario_name(self) -> str | None:
        """
        Display name copied from the input scenario.

        Returns
        -------
        str or None
            The scenario's ``name``, or ``None`` when the scenario has none.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def pnl(self) -> ScenarioPnl:
        """
        Scenario-attributable portfolio P&L ladder.

        Returns
        -------
        ScenarioPnl
            Typed P&L ladder in the portfolio base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def reconciliation(self) -> dict[str, Any]:
        """
        Inspect the opening and stressed holding marks that support the P&L.

        Returns
        -------
        dict[str, Any]
            A copy with ISO ``opening_date`` and ``stressed_date``, plus
            ``holdings`` in portfolio order. Each holding names the position
            and instrument, decimal scale and the unit, native and base values
            on both dates, with any FX rate used. Base-currency money objects
            give the stressed value, holding subtotal and headline less
            subtotal (``difference``). Money amounts are decimal strings.

        Raises
        ------
        ValueError
            If the stored holding evidence cannot be serialized.
        """
        ...

    @property
    def report(self) -> ApplicationReport:
        """
        Application provenance and warnings for this scenario.

        Returns
        -------
        ApplicationReport
            Scenario application report with counts and warnings.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @staticmethod
    def concat(items: list[ScenarioPnlBatchItem]) -> ArrowTable:
        """
        One row per scenario of a :func:`scenario_pnl` batch, as an :class:`~finstack_quant.core.table.ArrowTable`.

        Parameters
        ----------
        items : list[ScenarioPnlBatchItem]
            Results of :func:`scenario_pnl`, in the order the rows should
            appear.

        Returns
        -------
        ArrowTable
            Columns ``scenario_id``, ``scenario_name`` (the scenario's
            display name, ``None`` when it has none), ``total`` (the book's
            scenario P&L in base currency), ``warning_count`` (nonfatal warnings in the
            scenario's report), then one P&L column per position, named by
            position id, in order of first appearance across the batch; a
            position absent from a scenario is null in that row.

        Raises
        ------
        ValueError
            If a position id repeats a leading column name or the table
            cannot be built.

        Examples
        --------
        One quoted bond fund share, held under position ID ``BOND``, opens
        at USD 100. A rate shock alone leaves its spot quote unchanged.
        The named stress also marks the fund down 5%, causing the USD 5 loss.

        >>> from datetime import date
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.portfolio import Portfolio, Position, ScenarioPnlBatchItem, scenario_pnl
        >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec
        >>> from finstack_quant.valuations.instruments import Equity
        >>> day = date(2025, 1, 15)
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
        >>> market = market.insert_price("BOND-SPOT", 100.0, "USD")
        >>> fund = (
        ...     Equity
        ...     .builder()
        ...     .id("BOND")
        ...     .ticker("BOND")
        ...     .currency("USD")
        ...     .quantity(1.0)
        ...     .spot_id("BOND-SPOT")
        ...     .discount_curve_id("USD-OIS")
        ...     .build()
        ... )
        >>> book = Portfolio.builder("book", "USD", day).position(Position("BOND", fund, 1.0)).build()
        >>> rate = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 10.0)
        >>> [rates_only] = scenario_pnl(book, [ScenarioSpec("up_10bp", [rate])], market)
        >>> (rates_only.report.operations_applied, rates_only.pnl.by_position)
        (1, {'BOND': 0.0})
        >>> spot = OperationSpec.equity_price_pct(["BOND-SPOT"], -5.0)
        >>> scenario = ScenarioSpec("up_10bp", [rate, spot], name="Rates +10 bp")
        >>> [priced] = scenario_pnl(book, [scenario], market)
        >>> item = ScenarioPnlBatchItem.from_json(priced.to_json())
        >>> (item.report.operations_applied, item.pnl.base_value, item.pnl.by_position)
        (2, 100.0, {'BOND': -5.0})
        >>> ScenarioPnlBatchItem.concat([item]).to_pandas().values.tolist()
        [['up_10bp', 'Rates +10 bp', -5.0, 0, -5.0]]
        """
        ...

    @staticmethod
    def concat_warnings(items: list[ScenarioPnlBatchItem]) -> ArrowTable:
        """
        The nonfatal warnings of a :func:`scenario_pnl` batch, one row per warning, as an :class:`~finstack_quant.core.table.ArrowTable`.

        Parameters
        ----------
        items : list[ScenarioPnlBatchItem]
            Results of :func:`scenario_pnl`, in the order the scenarios should
            appear.

        Returns
        -------
        ArrowTable
            Columns ``scenario_id``, then those of
            :meth:`~finstack_quant.scenarios.ApplicationReport.to_warnings_table`:
            ``kind``, ``target`` (null when the warning names no single
            object) and ``message``. Empty when every scenario applied cleanly.

        Raises
        ------
        ValueError
            If the table cannot be built.

        Examples
        --------
        >>> from datetime import date
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
        >>> from finstack_quant.portfolio import Portfolio, Position, ScenarioPnlBatchItem, scenario_pnl
        >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec
        >>> from finstack_quant.valuations.instruments import Equity
        >>> day = date(2025, 1, 15)
        >>> surface = VolSurface(
        ...     "RTY",
        ...     [0.5, 1.0],
        ...     [100.0],
        ...     [[0.2], [0.2]],
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... )
        >>> market = (
        ...     MarketContext()
        ...     .insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
        ...     .insert_price("ACME-SPOT", 100.0, "USD")
        ...     .insert(surface)
        ... )
        >>> stock = (
        ...     Equity
        ...     .builder()
        ...     .id("ACME")
        ...     .ticker("ACME")
        ...     .currency("USD")
        ...     .quantity(1.0)
        ...     .spot_id("ACME-SPOT")
        ...     .discount_curve_id("USD-OIS")
        ...     .build()
        ... )
        >>> book = Portfolio.builder("book", "USD", day).position(Position("acme", stock, 10)).build()
        >>> scenario = ScenarioSpec("gfc", [OperationSpec.vol_surface_bucket_pct("RTY", -10.0, [])])
        >>> batch = scenario_pnl(book, [scenario], market)
        >>> ScenarioPnlBatchItem.concat_warnings(batch).to_pandas()[["scenario_id", "kind", "target"]].values.tolist()
        [['gfc', 'vol_surface_bucket_empty_selection', 'RTY']]
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Per-position P&L ladder as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``scenario_id``, ``position_id``, ``pnl``. The schema is pinned, so an empty result keeps the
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
        Per-position P&L ladder as a pandas ``DataFrame``.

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
        Per-position P&L ladder as a Polars ``DataFrame``.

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
        Per-position P&L ladder as a ``pyarrow.Table``.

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
    def from_json(json: str) -> ScenarioPnlBatchItem:
        """
        Deserialize a ``ScenarioPnlBatchItem`` from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json` or the paired
            ``*_json`` wire function.

        Returns
        -------
        ScenarioPnlBatchItem
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``ScenarioPnlBatchItem`` schema, if the report carries another scenario
            ID, or if the marks, amounts or currencies fail reconciliation.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.portfolio import Portfolio, ScenarioPnlBatchItem, scenario_pnl
        >>> from finstack_quant.scenarios import ScenarioSpec
        >>> book = Portfolio.builder("empty", "USD", "2025-01-15").build()
        >>> [item] = scenario_pnl(book, [ScenarioSpec("up", [])], MarketContext())
        >>> restored = ScenarioPnlBatchItem.from_json(item.to_json())
        >>> (restored.pnl.total, restored.pnl.base_value, restored.pnl.by_position)
        (0.0, 0.0, {})
        >>> restored.scenario_id
        'up'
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

class ScenarioRevalueView(_FactoryOnly):
    """Valuation of a shocked portfolio with its scenario application report.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, apply_scenario_and_revalue
    >>> book = Portfolio.builder("empty", "USD", "2025-01-01").build()
    >>> from finstack_quant.scenarios import ScenarioSpec
    >>> result = apply_scenario_and_revalue(book, ScenarioSpec("zero", []), MarketContext())
    >>> result.report.operations_applied
    0
    """

    @property
    def valuation(self) -> PortfolioValuation:
        """Return the stressed valuation in the portfolio base currency.

        Returns
        -------
        PortfolioValuation
            Valuation with holdings and any requested position metrics.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def report(self) -> ApplicationReport:
        """Return the recorded operations, diagnostics, and market changes.

        Returns
        -------
        ApplicationReport
            Report of the executed effects and their target changes.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize the scenario revaluation view to its Rust wire representation.

        Returns
        -------
        str
            Compact JSON that ``ScenarioRevalueView.from_json`` accepts.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ScenarioRevalueView:
        """Restore the scenario revaluation view from its Rust wire representation.

        Parameters
        ----------
        json : str
            JSON object with the fields and units written by ``to_json``.

        Returns
        -------
        ScenarioRevalueView
            Reconstructed value with the stored fields.

        Raises
        ------
        ValueError
            If the JSON cannot be decoded as this wire type.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.portfolio import Portfolio, ScenarioRevalueView, apply_scenario_and_revalue
        >>> from finstack_quant.scenarios import ScenarioSpec
        >>> book = Portfolio.builder("empty", "USD", "2025-01-01").build()
        >>> view = apply_scenario_and_revalue(book, ScenarioSpec("zero", []), MarketContext())
        >>> ScenarioRevalueView.from_json(view.to_json()).report.operations_applied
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

def apply_scenario_and_revalue(
    portfolio: Portfolio,
    scenario: ScenarioSpec,
    market: MarketContext,
    *,
    options: PortfolioValuationOptions | None = None,
) -> ScenarioRevalueView:
    """
    Apply a scenario and revalue the portfolio.

    Parameters
    ----------
    portfolio : Portfolio
        Built portfolio to revalue.
    scenario : ScenarioSpec
        :class:`~finstack_quant.scenarios.ScenarioSpec` describing market-data
        shocks. Load JSON text with ``ScenarioSpec.from_json``.
    market : MarketContext
        Base market context to shock before revaluation.
    options : PortfolioValuationOptions | None
        Portfolio valuation options as a mapping. Omit for
        standard metrics and strict risk. Use ``{"metrics": {"mode": "only", "metrics": []}}`` for PV
        only, or ``{"strict_risk": False}`` to retain admitted PV after an isolated risk error.

    Returns
    -------
    ScenarioRevalueView
        The stressed valuation and the application report.

    Raises
    ------
    TypeError
        If ``portfolio``, ``scenario`` or ``market`` is not its typed class.
    ValueError
        If an option is malformed.
    KeyError
        If a curve or other market datum a position prices from is missing,
        or an FX rate needed for the base currency is unavailable.
    RuntimeError
        If valuation fails in computation.
    PortfolioError
        A ``ValueError`` subclass raised when portfolio construction or
        scenario application fails validation.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, apply_scenario_and_revalue
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> from finstack_quant.scenarios import ScenarioSpec
    >>> scenario = ScenarioSpec("s", [], name="S")
    >>> result = apply_scenario_and_revalue(Portfolio.from_json(spec), scenario, MarketContext())
    >>> (result.valuation.total_value, result.report.operations_applied)
    (0.0, 0)
    """
    ...

def historical_risk_source(batch: list[ScenarioPnlBatchItem], position_ids: list[str]) -> PositionRiskSource:
    """
    Historical position-risk source from a batch of scenario P&L.

    Arranges :func:`scenario_pnl` results the way
    :meth:`~finstack_quant.models.factor.risk.PositionRiskSource.historical`
    takes them: one row per position in ``position_ids`` order, one column per
    scenario in batch order, each the position's base-currency P&L (losses
    negative). Use it to read historical VaR, ES and component VaR from
    repriced days with ``position_risk_report``.

    Parameters
    ----------
    batch : list[ScenarioPnlBatchItem]
        Ordered results of :func:`scenario_pnl`, one per historical scenario
        (for example one per day). Results must have the same opening
        holdings and values and the same valuation horizon.
    position_ids : list[str]
        Distinct positions in risk-request order. Each must appear in every
        scenario's ``by_position``.

    Returns
    -------
    PositionRiskSource
        A ``historical`` source over the batch's P&L.

    Raises
    ------
    PortfolioError
        A ``ValueError`` subclass raised for an empty batch, inconsistent
        openings or horizons, repeated position IDs, missing position P&L
        or nonfinite P&L. Missing positions are never zero-filled.

    Examples
    --------
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.portfolio import Portfolio, Position, historical_risk_source, scenario_pnl
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec
    >>> from finstack_quant.valuations.instruments import Equity
    >>> market = (
    ...     MarketContext()
    ...     .insert(DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f"))
    ...     .insert_price("ACME-SPOT", 100.0, "USD")
    ... )
    >>> stock = (
    ...     Equity
    ...     .builder()
    ...     .id("ACME")
    ...     .ticker("ACME")
    ...     .currency("USD")
    ...     .quantity(1.0)
    ...     .spot_id("ACME-SPOT")
    ...     .discount_curve_id("USD-OIS")
    ...     .build()
    ... )
    >>> book = Portfolio.builder("book", "USD", "2025-01-15").position(Position("acme", stock, 10)).build()
    >>> days = [
    ...     ScenarioSpec(f"day-{n}", [OperationSpec.equity_price_pct(["ACME-SPOT"], move)])
    ...     for n, move in enumerate([-2.0, 1.0])
    ... ]
    >>> source = historical_risk_source(scenario_pnl(book, days, market), ["acme"])
    >>> source.kind
    'historical'
    """
    ...

def scenario_pnl(
    portfolio: Portfolio,
    scenarios: list[ScenarioSpec],
    market: MarketContext,
) -> list[ScenarioPnlBatchItem]:
    """
    Compute the profit and loss attributable to each scenario.

    The Rust portfolio engine values the unshocked portfolio once, applies
    each scenario to its own copy of the market, and reports the base-currency
    difference per position and in total, in the order of the input list.
    The reconciliation includes opening and stressed holding marks and
    the difference between headline P&L and the position subtotal.

    Parameters
    ----------
    portfolio : Portfolio
        Built portfolio valued on the shared unshocked leg and on every
        shocked leg.
    scenarios : list[ScenarioSpec]
        One or more ``ScenarioSpec`` objects, in a list; a single scenario
        goes in a list of one. Order is preserved exactly, and an empty list
        returns an empty list without valuation. Load JSON text with
        ``ScenarioSpec.from_json``.
    market : MarketContext
        Unshocked market context used for the shared base valuation and as
        the source each scenario's operations are applied to.

    Returns
    -------
    list[ScenarioPnlBatchItem]
        One ordered item per input scenario, each carrying ``scenario_id``,
        a typed ``pnl`` (:class:`ScenarioPnl`, base-currency ``total`` and
        ``by_position`` amounts) and the application ``report``
        (:class:`~finstack_quant.scenarios.ApplicationReport`) saying which
        operations were applied. The ``reconciliation`` property gives the
        underlying marks and totals. ``to_json()`` gives an item's wire form.

    Raises
    ------
    TypeError
        If ``portfolio`` or ``market`` is not its typed class, or
        ``scenarios`` is not a list of ``ScenarioSpec`` objects (a bare
        ``ScenarioSpec`` or JSON text included).
    KeyError
        If a curve or other market datum a position prices from is missing,
        or an FX rate needed for the base currency is unavailable.
    RuntimeError
        If a valuation fails in computation.
    PortfolioError
        A ``ValueError`` subclass raised when scenario application fails
        validation, including mismatched base and shocked currencies.

    Notes
    -----
    The reported error is for the earliest failing input scenario.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, scenario_pnl
    >>> from finstack_quant.scenarios import ScenarioSpec
    >>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    >>> portfolio = Portfolio.from_json(spec)
    >>> [item] = scenario_pnl(portfolio, [ScenarioSpec("s", [], name="S")], MarketContext())
    >>> (item.scenario_id, item.pnl.total, item.pnl.currency, item.pnl.by_position)
    ('s', 0.0, 'USD', {})
    >>> scenario_pnl(portfolio, [], MarketContext())
    []
    """
    ...
