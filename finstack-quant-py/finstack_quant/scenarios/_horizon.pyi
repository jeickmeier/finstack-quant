"""Stub declarations mirroring ``finstack-quant-py/src/bindings/scenarios/horizon.rs``."""

from __future__ import annotations

import datetime
import pandas as pd
import polars as pl
from collections.abc import Mapping, Sequence
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput
from finstack_quant.attribution import PnlAttribution
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import HorizonResultPlots
from finstack_quant.scenarios._engine import ApplicationReport
from finstack_quant.scenarios._spec import ScenarioSpec
from finstack_quant.scenarios._operation_spec.spec import OperationSpec

class HorizonResult(_FactoryOnly):
    """
    Horizon total return result with full P&L attribution.

    Produced by :func:`compute_horizon_return`. Access factor-level
    contributions via :meth:`factor_contribution` and the full breakdown
    via :attr:`attribution`.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.scenarios import compose_scenarios, compute_horizon_return
    >>> try:
    ...     compute_horizon_return({}, MarketContext(), "2025-01-15", compose_scenarios([]))
    ... except ValueError as exc:
    ...     print(str(exc).split(":")[0])
    Validation error
    """

    @property
    def plot(self) -> HorizonResultPlots:
        """
        Charts of this result.

        ``result.plot()`` splits the holding-period return by attribution bucket.
        See :class:`~finstack_quant.reporting.accessors.HorizonResultPlots`.

        Returns
        -------
        HorizonResultPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def attribution(self) -> PnlAttribution:
        """
        Full P&L attribution breakdown.

        Returns
        -------
        PnlAttribution
            Carry, rate, credit, inflation, FX, volatility, and model-parameter
            contributions.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def initial_value(self) -> float:
        """
        Initial instrument value.

        Returns
        -------
        float
            Present value at the original valuation date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def terminal_value(self) -> float:
        """
        Final instrument value after the scenario is applied.

        Returns
        -------
        float
            Present value after scenario shocks and time roll, as a bare
            amount in ``currency``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def currency(self) -> str:
        """
        ISO-4217 currency of ``initial_value`` and ``terminal_value``.

        Returns
        -------
        str
            Currency code, e.g. ``"USD"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def horizon_days(self) -> int | None:
        """
        Horizon in calendar days (``None`` if no time-roll).

        Returns
        -------
        int or None
            Number of days rolled forward, or ``None`` when the scenario
            contains no ``time_roll_forward`` operation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_return(self) -> float:
        """
        Total return as a decimal fraction (``0.05`` = +5%).

        Returns
        -------
        float
            ``total_pnl / initial_value``; ``nan`` when the initial value and
            total P&L are in different currencies (no implicit FX) or the
            initial value is zero or negative (no positive capital base).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def annualized_return(self) -> float | None:
        """
        Annualized return (``None`` if no time-roll).

        Returns
        -------
        float or None
            ``(1 + total_return) ** (365 / horizon_days) - 1`` as a decimal
            fraction; ``None`` when the horizon is absent or nonpositive,
            total return is nonfinite or below -100%, or the compounded value
            is nonfinite. Exactly -100% remains a total loss.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def scenario_report(self) -> ApplicationReport:
        """
        Report from applying the scenario to the market copy.

        Returns
        -------
        ApplicationReport
            Operation counters, change manifest, structured warnings and the
            time-roll report (``horizon_days`` comes from it).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def warnings(self) -> list[dict[str, Any]]:
        """
        Structured warnings emitted during scenario application.

        Returns
        -------
        list[dict[str, Any]]
            Same as ``scenario_report.warnings``: dicts with a ``kind``
            discriminator plus variant-specific fields.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def factor_contribution(self, factor: str) -> float:
        """
        Factor contribution as decimal fraction of initial value.

        Parameters
        ----------
        factor : str
            Canonical ``AttributionFactor`` serde name: one of ``"carry"``,
            ``"rates_curves"``, ``"credit_curves"``, ``"inflation_curves"``,
            ``"correlations"``, ``"fx"``, ``"volatility"``,
            ``"market_scalars"``, or ``"model_parameters"``. Historical
            Python-only aliases (``"rates"``, ``"credit"``, ``"vol"``, ...)
            are no longer accepted.

        Returns
        -------
        float
            Contribution of the given factor as a decimal fraction. Returns ``nan``
            for a zero or negative initial value, or mismatched currencies.

        Raises
        ------
        ValueError
            If ``factor`` is not a canonical factor name.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the canonical horizon result and Rust-computed returns to JSON.

        Returns
        -------
        str
            JSON-serialized ``HorizonResult`` with currency-tagged values,
            attribution, scenario report and a ``summary`` containing decimal
            ``total_return``, ``annualized_return`` and ``factor_contributions`` keyed
            by canonical attribution factor names. Undefined derived values are
            JSON ``null``, matching the WASM result shape.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> HorizonResult:
        """
        Deserialize canonical horizon JSON and recompute derived return fields.

        Parameters
        ----------
        json : str
            JSON-serialized ``HorizonResult`` produced by :meth:`to_json` or the
            WASM horizon API. Serialized derived returns and contributions are
            not trusted as inputs; Rust recomputes them from the underlying values.

        Returns
        -------
        HorizonResult
            The deserialized result.

        Raises
        ------
        ValueError
            If *json* does not match the ``HorizonResult`` schema.

        Examples
        --------
        >>> from finstack_quant.scenarios import HorizonResult
        >>> try:
        ...     HorizonResult.from_json("{}")
        ... except ValueError as exc:
        ...     print(type(exc).__name__)
        ValueError
        """
        ...

    @staticmethod
    def compare(results: Sequence[HorizonResult]) -> ArrowTable:
        """
        Collect several horizon results side by side, one row each.

        Parameters
        ----------
        results : Sequence[HorizonResult]
            Results in the intended row order, for example one per scenario.

        Returns
        -------
        ArrowTable
            The columns of :meth:`to_arrow`, including the per-factor
            ``<factor>_contribution`` returns, one row per result. An empty
            sequence gives the same columns with zero rows.

        Raises
        ------
        TypeError
            If an item is not a :class:`HorizonResult`.
        ValueError
            If the table cannot be built.

        Examples
        --------
        >>> from finstack_quant.scenarios import HorizonResult
        >>> list(HorizonResult.compare([]).to_pandas().columns[7:9])
        ['carry_contribution', 'rates_curves_contribution']
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the horizon summary as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``initial_value``, ``terminal_value``, ``currency``,
        ``total_pnl``, ``total_return``, ``annualized_return``,
        ``horizon_days``, one ``<factor>_contribution`` per attribution
        factor (``carry``, ``rates_curves``, ``credit_curves``,
        ``inflation_curves``, ``correlations``, ``fx``, ``volatility``,
        ``model_parameters``, ``market_scalars``), then
        ``user_operations``, ``expanded_operations``, ``operations_applied``,
        ``warning_count``.

        Returns and contributions are decimal fractions of the initial value
        (``0.05`` = +5%); an undefined contribution is null. For the factor
        P&L amounts use ``result.attribution.to_arrow()``.

        Returns
        -------
        ArrowTable
            One-row summary table.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the horizon summary as a single-row pandas ``DataFrame``.

        Columns: ``initial_value``, ``terminal_value``, ``currency``,
        ``total_pnl``, ``total_return``, ``annualized_return``,
        ``horizon_days``, one ``<factor>_contribution`` per attribution
        factor (``carry``, ``rates_curves``, ``credit_curves``,
        ``inflation_curves``, ``correlations``, ``fx``, ``volatility``,
        ``model_parameters``, ``market_scalars``), then
        ``user_operations``, ``expanded_operations``, ``operations_applied``,
        ``warning_count``.

        Returns and contributions are decimal fractions of the initial value
        (``0.05`` = +5%); an undefined contribution is null. For the factor
        P&L amounts use ``result.attribution.to_pandas()``.

        Returns
        -------
        pandas.DataFrame
            One-row summary frame.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the horizon summary as a single-row ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            One-row Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the horizon summary as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def explain(self) -> str:
        """
        Human-readable summary of horizon return and attribution.

        Returns
        -------
        str
            Multi-line text rendered by the Rust ``Display`` implementation:
            total and annualized return, horizon, values, then the
            attribution tree of every bucket that is not zero at the
            currency's output precision (factors, FX translation,
            cross-factor and residual), whose lines add up to the total P&L.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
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

class HorizonBreakeven(_FactoryOnly):
    """
    The parallel curve move at which a horizon return breaks even.

    Returned by :func:`horizon_breakeven`.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, horizon_breakeven
    >>> from finstack_quant.valuations.instruments import Bond
    >>> as_of = datetime.date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("NOTE")
    ...     .issue_date(as_of)
    ...     .maturity(datetime.date(2030, 1, 15))
    ...     .discount_curve_id("USD-OIS")
    ...     .build()
    ... )
    >>> hold = ScenarioSpec("hold", [OperationSpec.time_roll_forward("3M")])
    >>> rise = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 200.0)
    >>> breakeven = horizon_breakeven(bond, market, as_of, hold, rise)
    >>> 0.0 < breakeven.shift_bp < 200.0
    True
    """

    @property
    def shift_bp(self) -> float:
        """
        Size of the move, in basis points, at which the horizon P&L is zero.

        Returns
        -------
        float
            Basis points, between 0 and the ``bp`` of the searched shift: the
            spread widening (or rate rise) that the carry over the horizon
            just pays for.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def result(self) -> HorizonResult:
        """
        The horizon result at the breakeven move.

        Returns
        -------
        HorizonResult
            Its ``attribution.total_pnl`` is zero within the solver tolerance;
            carry and the move's P&L offset each other.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the horizon breakeven as a single-row Arrow table.

        Prepends ``shift_bp`` (basis points at which horizon P&L is zero)
        before the columns of :meth:`HorizonResult.to_arrow`.

        Returns
        -------
        ArrowTable
            One-row breakeven summary table.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the horizon breakeven as a single-row pandas ``DataFrame``.

        Prepends ``shift_bp`` (basis points at which horizon P&L is zero)
        before the columns of :meth:`HorizonResult.to_pandas`.

        Returns
        -------
        pandas.DataFrame
            One-row breakeven summary frame.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the horizon breakeven as a single-row ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            One-row Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the horizon breakeven as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize the horizon breakeven to its canonical JSON wire document.

        Returns
        -------
        str
            JSON object with ``shift_bp`` and the canonical ``HorizonResult`` at the breakeven move under ``result``.

        Raises
        ------
        ValueError
            If JSON serialization fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> HorizonBreakeven:
        """Deserialize a horizon breakeven produced by :meth:`to_json` or the WASM API.

        Parameters
        ----------
        json : str
            JSON wire document of a ``HorizonBreakeven``.

        Returns
        -------
        HorizonBreakeven
            The reconstructed horizon breakeven.

        Raises
        ------
        ValueError
            If *json* does not match the ``HorizonBreakeven`` schema.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.scenarios import HorizonBreakeven, OperationSpec, ScenarioSpec, horizon_breakeven
        >>> from finstack_quant.valuations.instruments import Bond
        >>> as_of = datetime.date(2025, 1, 15)
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
        >>> bond = (
        ...     Bond
        ...     .example()
        ...     .to_builder()
        ...     .id("NOTE")
        ...     .issue_date(as_of)
        ...     .maturity(datetime.date(2030, 1, 15))
        ...     .discount_curve_id("USD-OIS")
        ...     .build()
        ... )
        >>> hold = ScenarioSpec("hold", [OperationSpec.time_roll_forward("3M")])
        >>> rise = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 200.0)
        >>> breakeven = horizon_breakeven(bond, market, as_of, hold, rise)
        >>> HorizonBreakeven.from_json(breakeven.to_json()).shift_bp == breakeven.shift_bp
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the value.
        """
        ...

    def __repr__(self) -> str: ...

def horizon_breakeven(
    instrument: _InstrumentInput,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    scenario: ScenarioSpec,
    shift: OperationSpec,
    config: FinstackConfig | None = None,
    calendar_id: str | None = None,
) -> HorizonBreakeven:
    """
    Find the parallel curve move that makes an instrument's horizon P&L zero.

    Adds ``shift``, with its size replaced by the trial size, to the
    operations of ``scenario`` and solves (Brent, to 1e-6 bp) for the size at
    which the horizon P&L of :func:`compute_horizon_return` is zero. A
    ``"par_cds"`` shift moves the CDS quotes and recalibrates the hazard
    curve, so the breakeven is a spread widening on the quote basis; a
    ``"discount"`` shift gives a rate breakeven. The P&L, not the return, is
    solved, so a negative mark works too.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed instrument or a canonical v1 instrument envelope dict.
    market : MarketContext
        Opening market; never mutated.
    as_of : datetime.date | datetime.datetime | pandas.Timestamp | str
        Opening valuation date (ISO 8601 accepted).
    scenario : ScenarioSpec
        The horizon without the move: usually a ``time_roll_forward``
        holding period plus any fixed moves. It must not already contain a
        ``curve_parallel_bp`` of the curve ``shift`` names, directly or through
        the hierarchy, and its roll must apply shocks.
    shift : OperationSpec
        A :meth:`OperationSpec.curve_parallel_bp` naming the curve to move. Its
        ``bp`` is the far end of the search: the breakeven is sought between
        0 bp and ``bp`` (for example ``200.0`` for a widening of up to 200 bp,
        ``-200.0`` for a tightening).
    config : FinstackConfig | None, default None
        Library configuration; ``None`` uses the default.
    calendar_id : str, optional
        Holiday calendar for business-day roll adjustment; defaults to
        weekends only.

    Returns
    -------
    HorizonBreakeven
        The breakeven size in basis points and the horizon result there.

    Raises
    ------
    ValueError
        If an input fails to parse, ``shift`` is not a nonzero
        ``curve_parallel_bp``, or ``scenario`` already moves the same curve in
        parallel or rolls with ``apply_shocks=False``.
    KeyError
        If ``calendar_id`` is unknown or the scenario names missing market data.
    RuntimeError
        If the horizon P&L does not change sign between 0 bp and ``bp`` (no
        breakeven in the range), or pricing or attribution fails.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.scenarios import OperationSpec, compose_scenarios, horizon_breakeven
    >>> shift = OperationSpec.curve_parallel_bp("par_cds", "ACME-HZD", 200.0, "USD-OIS")
    >>> try:
    ...     horizon_breakeven({}, MarketContext(), "2025-01-15", compose_scenarios([]), shift)
    ... except ValueError as exc:
    ...     print(str(exc).split(":")[0])
    Validation error
    """
    ...

def compute_horizon_return(
    instrument: _InstrumentInput,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    scenario: ScenarioSpec,
    method: str | Mapping[str, Any] | None = None,
    config: FinstackConfig | None = None,
    calendar_id: str | None = None,
) -> HorizonResult:
    """
    Compute horizon total return under a scenario.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed instrument (``Bond``, ``CreditDefaultSwap``,
        ``InterestRateSwap``, ...) or a canonical v1 instrument envelope
        dict.
    market : MarketContext
        ``MarketContext``; never mutated.
    as_of : datetime.date | datetime.datetime | pandas.Timestamp | str
        Valuation date (ISO 8601 accepted).
    scenario : ScenarioSpec
        Scenario to apply. Load JSON text with ``ScenarioSpec.from_json``.
    method : str | dict | None, default None
        ``AttributionMethod`` wire value: ``"parallel"``,
        ``"metrics_based"``, ``{"waterfall": [...factors]}`` (for example
        ``{"waterfall": default_waterfall_order()}``) or
        ``{"taylor": {...config}}`` (``{"taylor": {}}`` for the defaults). A
        string is one of the two labels; it is not read as JSON text. ``None``
        selects the Rust default
        (``AttributionMethod::default()``, currently ``"parallel"``).
        ``"metrics_based"`` calculates the instrument's applicable subset of
        the default attribution metrics (DV01, CS01, vega, ...) at the opening
        snapshot, using the same configuration and recalibration provider as
        the scenario engine. The canonical Rust registry omits metrics
        unsupported by that instrument type. When a hazard curve of the
        instrument has no calibration recipe and that menu fails, the
        quote-space credit metrics are dropped with a note and credit-curve
        P&L flows to the residual. Other selected metric failures raise
        ``ValueError`` for invalid inputs, ``KeyError`` for missing data, or
        ``RuntimeError`` for computation failures.
    config : FinstackConfig | None, default None
        Library configuration threaded into both the scenario engine and the
        attribution pricing; ``None`` uses the default.
    calendar_id : str, optional
        Holiday calendar used to business-day adjust ``time_roll_forward``
        targets under ``TimeRollMode.BUSINESS_DAYS`` (e.g. ``"nyse"``,
        ``"target"``). Defaults to a weekends-only calendar, so business-day
        rolls always avoid weekends but not market holidays. Raises
        ``KeyError`` if the identifier is not a built-in calendar.

    Returns
    -------
    HorizonResult
        Decomposed total return and factor attribution, with the scenario
        ``ApplicationReport`` as ``scenario_report``.

    Raises
    ------
    ValueError
        If an input fails to parse or validate, ``method`` is unknown,
        or the scenario contains an instrument-scoped operation (horizon
        analysis prices one instrument instance at both dates).
    KeyError
        If ``calendar_id`` is not a built-in calendar, or the scenario references
        market data or tenors that do not exist.
    RuntimeError
        If pricing or attribution fails.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.scenarios import compose_scenarios, compute_horizon_return
    >>> try:
    ...     compute_horizon_return({}, MarketContext(), "2025-01-15", compose_scenarios([]))
    ... except ValueError as exc:
    ...     print(str(exc).split(":")[0])
    Validation error
    """
    ...
