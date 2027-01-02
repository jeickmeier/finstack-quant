"""Stub declarations mirroring ``finstack-quant-py/src/bindings/scenarios/horizon.rs``."""

from __future__ import annotations

import datetime
import pandas as pd
import polars as pl
from collections.abc import Sequence
from finstack_quant._wire.scenarios import (
    HorizonControls as _HorizonControls,
    HorizonResultDict as _HorizonResultDict,
    HorizonReturns as _HorizonReturns,
    Money as _Money,
)
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput
from finstack_quant.attribution import PnlAttribution
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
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
    ...     compute_horizon_return(
    ...         {},
    ...         MarketContext(),
    ...         "2025-01-15",
    ...         compose_scenarios("base", []),
    ...         {
    ...             "method": "parallel",
    ...             "execution_policy": "parallel",
    ...             "full_cross_attribution": False,
    ...             "residual_abs": 1,
    ...             "residual_fraction": 0.001,
    ...         },
    ...     )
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
    def controls(self) -> _HorizonControls:
        """
        Attribution elections that qualified this result.

        Returns
        -------
        HorizonControls
            Pricing model election, method, execution policy, absolute native
            and fractional residual limits, cross-factor setting and any calendar identifier.

        Notes
        -----
        This accessor does not raise. It returns a copy.
        """
        ...

    @property
    def settlement_cash(self) -> _Money:
        """
        Signed period cash the instrument recognizes over the scenario window.

        Returns
        -------
        Money
            Exact decimal amount in the opening mark currency, including
            eligible principal and coupons. The instrument may recognize
            an entitlement before payment. Use settlement records to
            confirm actual payments.

        Notes
        -----
        This accessor does not raise. It returns a copy.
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
        Final instrument mark at the closing cut, with period cash reported separately.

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
    def total_return(self) -> float | None:
        """
        Total return as a decimal fraction (``0.05`` = +5%).

        Returns
        -------
        float or None
            Signed holder P&L including period cash divided by the
            positive opening mark, or ``None`` for zero or negative opening
            capital. Losses beyond 100% retain their full magnitude.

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
            ACT/365F compound annual equivalent as a decimal fraction.
            Returns ``None`` without positive opening capital and elapsed days
            or for losses beyond 100%. Exact wipeout over positive days gives -1.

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

    def factor_contribution(self, factor: str) -> float | None:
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
        float or None
            Signed factor P&L as a fraction of opening capital, or ``None``
            for a zero or negative opening mark.

        Raises
        ------
        ValueError
            If ``factor`` is not a canonical factor name.
        """
        ...

    def to_dict(self) -> _HorizonResultDict:
        """
        Return the canonical horizon fields used when nesting this result in a wire input.

        Returns
        -------
        HorizonResultDict
            A detached dictionary of currency-tagged marks and cash, attribution,
            controls, horizon days and the scenario report. The wire schema excludes
            derived returns. Use :meth:`to_json` for the report with its return summary.

        Raises
        ------
        ValueError
            If the result cannot be serialized to its wire representation.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the checked horizon report and its Rust-computed return summary.

        Returns
        -------
        str
            JSON object with the fields of :meth:`to_dict` and a ``summary`` containing decimal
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
            If the JSON is malformed, dates or attribution elections
            conflict, endpoint marks, currencies, cash or attribution do not
            reconcile, or normalization cannot be represented.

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
        ``warning_count``, ``cross_factor_contribution``, ``residual_contribution``,
        ``fx_translation_contribution`` and ``fx_translation_active``.

        Returns and contributions are decimal fractions of the opening mark
        (``0.05`` = +5%). Undefined values are null. Reporting FX translation
        is inactive on this native currency basis. For the factor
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
        ``warning_count``, ``cross_factor_contribution``, ``residual_contribution``,
        ``fx_translation_contribution`` and ``fx_translation_active``.

        Returns and contributions are decimal fractions of the opening mark
        (``0.05`` = +5%). Undefined values are null. Reporting FX translation
        is inactive on this native currency basis. For the factor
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
    >>> hold = ScenarioSpec(
    ...     "hold",
    ...     [
    ...         OperationSpec.time_roll_forward(
    ...             "3M",
    ...             True,
    ...             "weekends_only_modified_following",
    ...             {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
    ...         )
    ...     ],
    ... )
    >>> rise = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 200.0)
    >>> breakeven = horizon_breakeven(
    ...     bond,
    ...     market,
    ...     as_of,
    ...     hold,
    ...     rise,
    ...     {
    ...         "method": "parallel",
    ...         "execution_policy": "parallel",
    ...         "full_cross_attribution": False,
    ...         "residual_abs": 1,
    ...         "residual_fraction": 0.001,
    ...     },
    ... )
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
            If the JSON is malformed, the horizon result fails its consistency
            checks, or shift_bp differs from the final direct parallel curve
            action. Restoring the evidence does not rerun the root search.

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
        >>> hold = ScenarioSpec(
        ...     "hold",
        ...     [
        ...         OperationSpec.time_roll_forward(
        ...             "3M",
        ...             True,
        ...             "weekends_only_modified_following",
        ...             {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
        ...         )
        ...     ],
        ... )
        >>> rise = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 200.0)
        >>> breakeven = horizon_breakeven(
        ...     bond,
        ...     market,
        ...     as_of,
        ...     hold,
        ...     rise,
        ...     {
        ...         "method": "parallel",
        ...         "execution_policy": "parallel",
        ...         "full_cross_attribution": False,
        ...         "residual_abs": 1,
        ...         "residual_fraction": 0.001,
        ...     },
        ... )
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
    controls: _HorizonControls,
    config: FinstackConfig | None = None,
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
        the hierarchy, and its roll must apply shocks. For a catalogue template
        or component use ``compose_scenarios("trial_id", [component])`` first.
        The trial and result share this distinct ID and record the source blocks.
    shift : OperationSpec
        A :meth:`OperationSpec.curve_parallel_bp` naming the curve to move. Its
        ``bp`` is the far end of the search: the breakeven is sought between
        0 bp and ``bp`` (for example ``200.0`` for a widening of up to 200 bp,
        ``-200.0`` for a tightening).
    controls : HorizonControls
        Supply all five elections. The method is "parallel", "metrics_based",
        an ordered waterfall or a Taylor configuration. Select execution_policy
        ("parallel" or "serial") independently. Set full_cross_attribution to
        false unless requesting pairwise effects under Parallel. Supply
        nonnegative residual_abs in native currency units and residual_fraction
        of absolute P&L (0.01 = 1%). Exceeding both budgets raises ValueError.
        Optionally set model to a registered pricing model such as
        "discounting". Omission selects the instrument's own model.
        Set calendar_id for a named calendar adjustment. Metrics-based
        uses the applicable standard metrics at the opening valuation.
    config : FinstackConfig | None, default None
        Library configuration; ``None`` uses the default.

    Returns
    -------
    HorizonBreakeven
        The breakeven size in basis points and the horizon result there.

    Raises
    ------
    TypeError
        If controls is omitted or is not a dictionary.
    ValueError
        If a required election is absent or None, an input fails to parse,
        ``shift`` is not a nonzero
        ``curve_parallel_bp``, or ``scenario`` already moves the same curve in
        parallel, uses a registered template or component ID, or rolls with
        ``apply_shocks=False``.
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
    ...     horizon_breakeven(
    ...         {},
    ...         MarketContext(),
    ...         "2025-01-15",
    ...         compose_scenarios("base", []),
    ...         shift,
    ...         {
    ...             "method": "parallel",
    ...             "execution_policy": "parallel",
    ...             "full_cross_attribution": False,
    ...             "residual_abs": 1,
    ...             "residual_fraction": 0.001,
    ...         },
    ...     )
    ... except ValueError as exc:
    ...     print(str(exc).split(":")[0])
    Validation error
    """
    ...

def normalize_horizon_return(
    initial_value: Money,
    total_pnl: Money,
    start: datetime.date | datetime.datetime | pd.Timestamp | str,
    end: datetime.date | datetime.datetime | pd.Timestamp | str,
) -> _HorizonReturns:
    """
    Normalize cash-inclusive holder P&L on an ACT/365F horizon.

    Parameters
    ----------
    initial_value : Money
        Exact opening holder mark in major currency units. A zero or negative
        mark makes both returns unavailable.
    total_pnl : Money
        Signed holding-period profit or loss including eligible settlements,
        in the same currency and units as the opening mark.
    start : datetime.date | datetime.datetime | pandas.Timestamp | str
        Opening civil date. ISO date strings use YYYY-MM-DD.
    end : datetime.date | datetime.datetime | pandas.Timestamp | str
        Closing civil date on or after the opening date. Time of day is ignored.

    Returns
    -------
    HorizonReturns
        Dictionary of decimal fractions. ``total_return`` is P&L divided by
        the positive opening mark. ``annualized_return`` compounds over actual
        days on a 365-day year. Same-day results and losses exceeding the
        opening mark have no annual equivalent. Exact wipeout over positive
        days annualizes to -1. Unavailable values are ``None``.

    Raises
    ------
    TypeError
        If either amount is not Money or an endpoint is not date-like.
    ValueError
        If the currencies differ, an endpoint is invalid or the dates are reversed.
    RuntimeError
        If the annual equivalent cannot be represented without overflow or
        reporting a positive monetary remainder as a complete loss.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.scenarios import normalize_horizon_return
    >>> result = normalize_horizon_return(Money(100, "USD"), Money(5, "USD"), "2025-01-01", "2026-01-01")
    >>> result["total_return"]
    0.05
    """
    ...

def compute_horizon_return(
    instrument: _InstrumentInput,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    scenario: ScenarioSpec,
    controls: _HorizonControls,
    config: FinstackConfig | None = None,
) -> HorizonResult:
    """
    Compute horizon total return under a scenario.

    ``settlement_cash`` follows the instrument's period cash convention in
    the opening mark currency. Entitlement can precede payment.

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
    controls : HorizonControls
        Supply all five elections. The method is "parallel", "metrics_based",
        an ordered waterfall or a Taylor configuration. Select execution_policy
        ("parallel" or "serial") independently. Set full_cross_attribution to
        false unless requesting pairwise effects under Parallel. Supply
        nonnegative residual_abs in native currency units and residual_fraction
        of absolute P&L (0.01 = 1%). Exceeding both budgets raises ValueError.
        Optionally set model to a registered pricing model such as
        "discounting". Omission selects the instrument's own model.
        Set calendar_id for a named calendar adjustment. Metrics-based
        uses the applicable standard metrics at the opening valuation.
    config : FinstackConfig | None, default None
        Library configuration threaded into both the scenario engine and the
        attribution pricing; ``None`` uses the default.

    Returns
    -------
    HorizonResult
        Decomposed total return and factor attribution, with the scenario
        ``ApplicationReport`` as ``scenario_report``.

    Raises
    ------
    TypeError
        If controls is omitted or is not a dictionary.
    ValueError
        If a required election is absent or None, an input fails to parse
        or validate, ``method`` is unknown,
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
    ...     compute_horizon_return(
    ...         {},
    ...         MarketContext(),
    ...         "2025-01-15",
    ...         compose_scenarios("base", []),
    ...         {
    ...             "method": "parallel",
    ...             "execution_policy": "parallel",
    ...             "full_cross_attribution": False,
    ...             "residual_abs": 1,
    ...             "residual_fraction": 0.001,
    ...         },
    ...     )
    ... except ValueError as exc:
    ...     print(str(exc).split(":")[0])
    Validation error
    """
    ...
