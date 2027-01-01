"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/pricing.rs``."""

from __future__ import annotations

from finstack_quant._wire.models import CaptureRequest, IvControls

from collections.abc import Callable, Sequence
import datetime
from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.config import FinstackConfig
from finstack_quant.cashflows.aggregation import PeriodAggregation
from finstack_quant.core.cashflow import CFKind
from finstack_quant.core.dates import PeriodPlan, Tenor
from finstack_quant.core.money import Money
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import InstrumentCashflowEnvelopePlots, RiskLadderPlots
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput
from finstack_quant.valuations.instruments._market_history import MarketScenario
from finstack_quant._wire.valuations import (
    BreakevenConfig,
    BumpConfig,
    InstrumentPricingOverrides,
    MetricPricingOverridesPatch,
    PriceExtras as PriceExtrasWire,
    VarConfig,
)

class PriceExtras:
    """Call-time pricing patches, historical scenarios and trace controls.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import PriceExtras
    >>> PriceExtras(explain=True).explain
    True
    """

    def __init__(
        self,
        *,
        metric_pricing_overrides: MetricPricingOverridesPatch | None = None,
        instrument_pricing_overrides: InstrumentPricingOverrides | None = None,
        market_history: MarketHistory | None = None,
        explain: bool = False,
        config: FinstackConfig | None = None,
        capture: CaptureRequest | None = None,
    ) -> None:
        """Build transient pricing inputs for the instrument pricing entry points.

        Parameters
        ----------
        metric_pricing_overrides : MetricPricingOverridesPatch, optional
            Metric controls such as the theta horizon, risk basis and bump sizes.
            A dictionary describes a patch in which absent fields retain their
            stored values and explicit null leaves clear optional controls.
        instrument_pricing_overrides : InstrumentPricingOverrides | None, optional
            Instrument-specific mark and model control patch. Supply values in
            the same units as the instrument specification. Omitted fields
            retain stored values and explicit nulls clear nullable controls.
        market_history : MarketHistory, optional
            Historical market scenarios required by historical VaR and
            expected shortfall. Omitting it supplies no history.
        explain : bool, default False
            Attach the native valuation trace to the result when true.
        config : FinstackConfig, optional
            Per-request metric and monetary configuration. Omit to use defaults.
        capture : CaptureRequest, optional
            Optional ``paths`` and/or ``tree`` observation requests. Omit for no capture.
            For example, ``{"tree": {"start_step": 0, "levels": 5}}`` keeps the first
            five complete pricing levels within the node budget.

        Raises
        ------
        TypeError
            If an argument has an incompatible Python type.
        ValueError
            If a supplied patch is not a finite JSON-compatible object.
            The merged controls are validated at pricing time.
        """
        ...

    @property
    def capture(self) -> dict[str, Any] | None:
        """Read the requested paths and lattice window.

        Returns
        -------
        dict[str, Any] | None
            Decoded selection and field switches, or None when capture is disabled.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def config(self) -> FinstackConfig | None:
        """Read the pricing configuration supplied for this request.

        Returns
        -------
        FinstackConfig or None
            A copy of the configuration, or None when defaults apply.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def explain(self) -> bool:
        """Read whether the valuation trace was requested.

        Returns
        -------
        bool
            True when pricing should attach the trace.

        Notes
        -----
        This property does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize the pricing request options to canonical JSON.

        Returns
        -------
        str
            Compact JSON accepted by ``PriceExtras.from_json``.

        Raises
        ------
        ValueError
            If the stored value cannot be encoded as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PriceExtras:
        """Read the pricing request options from canonical JSON.

        Parameters
        ----------
        json : str
            An options object carrying any override patches, market history, configuration and explanation flag. Instrument-specific patches are interpreted at pricing time.

        Returns
        -------
        PriceExtras
            The reconstructed value with its native field values preserved.

        Raises
        ------
        ValueError
            If the text is malformed or contains unknown options or invalid native value shapes.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PriceExtras
        >>> PriceExtras.from_json('{"explain":true}').explain
        True
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the canonical JSON decoder and arguments for pickle."""
        ...

def price_instrument(
    instrument: _InstrumentInput,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    model: str = "default",
    metrics: list[str] | None = None,
    extras: PriceExtras | PriceExtrasWire | None = None,
) -> ValuationResult:
    """
    Price one instrument and compute explicit risk metric requests.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed instrument instance or canonical ``finstack_quant.instrument/1`` envelope dict.
        Load envelope text with ``json.loads`` to pass it as a dict.
    market : MarketContext
        ``MarketContext``.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date, either a date-like object or an ISO 8601 string.
    model : str, default "default"
        Model key: ``"default"`` (the instrument's registered default),
        ``"discounting"``, ``"black76"``, ``"hazard_rate"``,
        ``"hull_white_1f"``, ``"tree"``, ``"rates_credit"``, ``"normal"``,
        ... — see :func:`list_models_grouped`. For bonds, ``"discounting"`` is
        non-callable rates-only PV, ``"hazard_rate"`` is non-callable
        fractional recovery of par,
        ``"tree"`` values rates-only exercise rights, and ``"rates_credit"``
        values joint rates-credit bonds including call, put, and return floors.
    metrics : list[str] or None, default None
        Metric IDs to compute, such as ``"ytm"``, ``"dv01"``,
        ``"duration_mod"``, ``"z_spread"``, ``"pv01"``, ``"bucketed_dv01"``,
        ``"hvar"`` or ``"expected_shortfall"`` when supported by the
        instrument (see :func:`list_standard_metrics`). ``None`` or ``[]``
        means valuation only. Mortgage OAS and CMO Z-spread take clean prices
        per 100 of current face and add settlement accrued interest. MBS
        ``dv01`` and ``bucketed_dv01`` include the same rate-dependent
        prepayments as ``duration_mod``. FI TRS ``duration_dv01`` requires
        ``duration_id`` and a finite signed duration scalar in years.
        Roll specialness is in basis points against the forward curve
        ``repo_curve_id``, or the discount curve when absent; implied
        financing is an ACT/360 decimal rate.
    extras : PriceExtras or PriceExtrasWire, optional
        Additional pricing inputs as a ``PriceExtras`` or a dict in the shape of
        Rust ``PriceExtras``. Every key is optional and an unknown key raises
        ``ValueError``.
        ``capture`` requests observations of the base valuation. For example,
        ``{"capture": {"paths": {"mode": "sample", "count": 10, "seed": "42"}}}``
        selects ten physical paths by an independent seed.
        ``{"capture": {"tree": {"start_step": 2, "levels": 3}}}`` selects
        complete lattice levels two through four when available.
        See ``finstack_quant.models.capture`` for content switches and streaming.
        ``metric_pricing_overrides`` (a ``MetricPricingOverridesPatch`` dict):
        metric-time overrides merged into
        ``instrument.spec.metric_pricing_overrides`` before pricing:
        ``theta_period`` (a tenor object such as ``{"count": 1, "unit": "weeks"}``;
        a tenor string such as ``"1W"`` is rejected in this dict),
        ``breakeven_config`` (see ``MetricPricingOverrides`` for targets and units),
        ``bump_config``, ``theta_day_basis``, ``var_config``.
        Only the keys present replace stored controls, individual
        ``bump_config`` fields merge into the stored bump configuration, and an
        explicit ``None`` clears an optional control; omitted keeps the
        instrument's overrides.
        ``market_history`` (a ``MarketHistory`` or dict): the historical
        scenarios required by the ``"hvar"`` and ``"expected_shortfall"``
        metrics; omitted prices without history.
        ``explain`` (bool, default ``False``): when ``True``, attach a step
        trace as ``result.explanation``. For the ``"discounting"`` and
        ``"hazard_rate"`` models it holds one ``cashflow_pv`` entry per
        projected cashflow (date, amount, discount factor, curve, survival
        probability, present value). Default recovery contributes separate
        computation steps dated by default interval. Their combined PV sums to
        the price before trace truncation at 1000 entries. If decomposition fails,
        the price survives and the trace reports ``unavailable_reason`` with no rows.
        Use ``instrument_cashflows`` to require a reconciled export.
        ``None`` (the default) means no extras.
        ``instrument_pricing_overrides`` optionally patches stored quote or model
        fields for this call. Absent fields keep stored values, and an explicit
        ``None`` clears a nullable field.

    Returns
    -------
    ValuationResult
        Typed valuation envelope including the requested metric values. A
        stochastic ``"rates_credit"`` bond result also carries Monte Carlo
        convergence and reproducibility diagnostics in ``details``.
        ``result.provenance`` records the model, requested date, declared
        market dependencies, scenario adjustment and, when metrics are
        requested, the finite-difference bump sizes.
        Check ``result.capture.error`` when capture was requested. A valid
        price can still be returned when the model cannot provide observations.

    Raises
    ------
    TypeError
        If ``extras`` is neither a ``PriceExtras`` nor a dict, or if its
        metric-pricing patch is neither a dict nor ``None``.
    KeyError
        If a curve, surface, fixing series or scalar the instrument depends
        on is missing from ``market``.
    ValueError
        If the instrument, market, date or ``extras`` payloads are malformed
        (including an unknown ``extras`` key), a
        metric is unknown or not applicable to the instrument, or the
        instrument fails validation for the requested model (for example a
        seasoned floating leg without a ``FIXING:<index>`` series).
    RuntimeError
        If the model or a metric solver fails numerically, or instrument pricing
        wraps a failure with instrument/model context. This includes missing
        quanto inputs, asset-currency mismatches, and an analytical barrier model
        requested for discrete monitoring; the message retains the cause.
    TypeError
        If ``instrument`` is not a typed instrument or an envelope dict, or
        ``market`` is not a ``MarketContext``.

    Notes
    -----
    When stochastic rate or credit factors are configured for a
    ``"rates_credit"`` bond, ``result.details`` is tagged
    ``{"type": "monte_carlo", "data": ...}``. Its data contains the
    sampling-only standard error, configured independent exercise-policy paths
    (``training_paths``), configured independent make-whole-reference paths
    (``make_whole_training_paths``), the corresponding simulated-path counts
    including antithetic partners, independent estimator paths and their total
    simulated count, random seed, simulation time grid, and variance-reduction
    flags. The standard error measures pricing-path sampling
    uncertainty under the frozen fitted exercise policy and excludes regression
    approximation, time-grid discretization, and model error.

    The wire payload is still one call away: ``result.to_json()`` returns the
    JSON that :meth:`ValuationResult.from_json` accepts, for pipelines that
    serialize results.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import TermLoan
    >>> loan = TermLoan.example()
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", datetime.date(2024, 1, 1), 0.04, "act_365f"))
    >>> from finstack_quant.valuations.instruments import price_instrument
    >>> result = price_instrument(loan, market, "2024-01-01", metrics=["all_in_rate"])
    >>> from math import isclose
    >>> list(result.metrics)
    ['all_in_rate']
    >>> isclose(result.get_metric("all_in_rate"), 0.06, rel_tol=0, abs_tol=1e-14)
    True
    >>> traced = price_instrument(loan, market, "2024-01-01", extras={"explain": True})
    >>> traced.explanation is not None
    True

    """
    ...

class RiskLadder(_FactoryOnly):
    """Position values and sensitivities along a single ordered shock grid.

    Obtain a ladder from ``risk_ladder``. Each series follows ``shock`` in ascending
    order. Reading a series returns a copy. Charts and exports reuse the marks.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.valuations.instruments import Equity, price_instrument, risk_ladder
    >>> holding = Equity.example()
    >>> def reprice(pct):
    ...     market = MarketContext().insert_price("AAPL-SPOT", 200 * (1 + pct / 100), "USD")
    ...     return price_instrument(holding, market, "2025-01-02")
    >>> ladder = risk_ladder(reprice, spot=200, shocks=[-5, 0, 5])
    >>> ladder.shock_unit, ladder.step
    ('percent', 0.1)
    >>> ladder.to_arrow().to_dict()["spot"]
    [190.0, 200.0, 210.0]
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RiskLadder to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RiskLadder:
        """Read a RiskLadder from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        RiskLadder
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the RiskLadder contract.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RiskLadder
        >>> try:
        ...     RiskLadder.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def plot(self) -> RiskLadderPlots:
        """Draw P&L with ``ladder.plot()``, or use ``.plot.delta()`` and ``.plot.gamma()``.

        Returns
        -------
        RiskLadderPlots
            Bound chart helper. Only drawing a chart imports Matplotlib.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def instrument_id(self) -> str:
        """Identify the position repriced across the grid.

        Returns
        -------
        str
            Instrument identifier common to every mark.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def as_of(self) -> datetime.date:
        """Read the date of the unshocked valuation.

        Returns
        -------
        datetime.date
            Valuation date shared by every shocked mark.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def currency(self) -> str:
        """Identify the reporting currency for values and sensitivities.

        Returns
        -------
        str
            ISO currency code of the position.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def shock_unit(self) -> Literal["percent", "bp"]:
        """Identify how to interpret shifts and step size.

        Returns
        -------
        Literal["percent", "bp"]
            Percentage points for spot shocks or basis points for additive shifts.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def shock(self) -> list[float]:
        """Read the requested shifts in ascending order.

        Returns
        -------
        list[float]
            Signed moves in ``shock_unit`` from the original market.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def step(self) -> float:
        """Read the half-width used for central differences.

        Returns
        -------
        float
            Positive distance from each grid point in ``shock_unit``.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def spot(self) -> list[float | None]:
        """Read the underlying level after each shock.

        Returns
        -------
        list[float | None]
            Shifted spot levels, or one None per basis-point shock.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def pv(self) -> list[float]:
        """Read the full position value at each shock.

        Returns
        -------
        list[float]
            Repriced amounts in reporting currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def pnl(self) -> list[float]:
        """Read the gain or loss from each market move.

        Returns
        -------
        list[float]
            Changes in reporting currency relative to the unshocked mark.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def delta(self) -> list[float]:
        """Read the signed local slope at each shock.

        Returns
        -------
        list[float]
            Reporting currency per spot unit or per basis point.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def gamma(self) -> list[float]:
        """Read the full local curvature at each shock.

        Returns
        -------
        list[float]
            Reporting currency per squared spot unit or squared basis point.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export one row per requested shock as an ArrowTable.

        Returns
        -------
        ArrowTable
            Ascending shocks with repeated instrument ID, ISO date, currency,
            shock unit and step, shifted spot (missing for bp), PV, P&L, delta and gamma.

        Raises
        ------
        ValueError
            If the ladder cannot be converted to an Arrow table.
        """
        ...
    def to_pandas(self) -> pd.DataFrame:
        """Export one row per requested shock as a pandas DataFrame.

        Returns
        -------
        pd.DataFrame
            Ascending shocks with repeated instrument ID, ISO date, currency,
            shock unit and step, shifted spot (missing for bp), PV, P&L, delta and gamma.

        Raises
        ------
        ImportError
            If ``pandas`` is unavailable.
        ValueError
            If the ladder cannot be converted to an Arrow table.
        """
        ...
    def to_polars(self) -> pl.DataFrame:
        """Export one row per requested shock as a Polars DataFrame.

        Returns
        -------
        pl.DataFrame
            Ascending shocks with repeated instrument ID, ISO date, currency,
            shock unit and step, shifted spot (missing for bp), PV, P&L, delta and gamma.

        Raises
        ------
        ImportError
            If ``polars`` is unavailable.
        ValueError
            If the ladder cannot be converted to an Arrow table.
        """
        ...
    def to_pyarrow(self) -> Any:
        """Export one row per requested shock as a pyarrow.Table.

        Returns
        -------
        pyarrow.Table
            Ascending shocks with repeated instrument ID, ISO date, currency,
            shock unit and step, shifted spot (missing for bp), PV, P&L, delta and gamma.

        Raises
        ------
        ImportError
            If ``pyarrow`` is unavailable.
        ValueError
            If the ladder cannot be converted to an Arrow table.
        """
        ...
    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

def risk_ladder(
    reprice: Callable[[float], ValuationResult],
    *,
    spot: float | None = None,
    shocks: Sequence[float] | None = None,
    step: float | None = None,
) -> RiskLadder:
    """Reprice one instrument across shocks and measure local delta and gamma.

    Parameters
    ----------
    reprice : Callable[[float], ValuationResult]
        Synchronous function of one signed shock. Apply each shock to the
        original market and return a valuation for the same instrument ID,
        valuation date and currency. The engine also requests the unshocked
        value and the two neighbours of each selected shock. Identical
        shocks reuse the first mark. Exceptions propagate unchanged.
    spot : float or None
        Positive finite base spot. With a spot, the callback receives
        percentage points, so 5 means a 5% increase from that base. Omit
        for an additive shift in basis points, such as a parallel rate move.
    shocks : sequence of float or None
        Nonempty sequence of distinct finite shocks in the callback's units.
        Defaults to
        ``[-50, -25, -10, -5, 0, 5, 10, 25, 50]``.
    step : float or None
        Positive finite distance on either side of each shock for central
        differences. Defaults to 0.1 percentage point or 1 basis point.

    Returns
    -------
    RiskLadder
        Ordered series and shared metadata. Table exports have one row per shock and
        include ``instrument_id``, ISO date ``as_of``, ``currency``,
        ``shock_unit`` ("percent" or "bp"), ``shock``, ``step``, shifted ``spot``
        (null in basis point mode), ``pv`` and ``pnl`` relative to zero shock.
        The signed ``delta`` and ``gamma`` are in valuation currency per unit
        of spot and per squared unit of spot, or per bp and per bp squared.

    Raises
    ------
    TypeError
        If the callback is not callable, returns something other than a
        ValuationResult, or a numeric argument has an incompatible type.
    ValueError
        If the grid, spot or step is invalid, a bumped spot is nonpositive,
        local bumps are indistinguishable, a result is nonfinite, or the
        callback changes instrument ID, valuation date or currency.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.valuations.instruments import Equity, price_instrument, risk_ladder
    >>> holding = Equity.example()
    >>> def reprice(pct):
    ...     market = MarketContext().insert_price("AAPL-SPOT", 200 * (1 + pct / 100), "USD")
    ...     return price_instrument(holding, market, "2025-01-02")
    >>> ladder = risk_ladder(reprice, spot=200, shocks=[-5, 0, 5])
    >>> ladder.pnl
    [-1000.0, 0.0, 1000.0]
    """
    ...

def standard_option_greeks(
    instrument: _InstrumentInput,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    model: str = "default",
    extras: PriceExtras | PriceExtrasWire | None = None,
) -> dict[str, float]:
    """Compute the standard option Greeks available from the selected pricing model.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed option or canonical finstack_quant.instrument/1 envelope dictionary.
    market : MarketContext
        Market snapshot carrying the curves, quotes, volatilities and FX rates
        referenced by the option and its pricing model.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date for resolving market inputs and option state. Strings use
        ISO-8601 calendar dates.
    model : str, default "default"
        Canonical registered pricing model key. The default selects the model
        registered as the instrument's default.
    extras : PriceExtras or PriceExtrasWire, optional
        Pricing patches accepted by price_instrument. This Greeks-only call
        rejects capture requests.
        Omit to use the instrument's stored controls and the default configuration.

    Returns
    -------
    dict[str, float]
        Applicable Greeks in native metric units (for example, delta in trade PV
        per unit of spot and theta in trade PV for the configured date roll).
        Keys follow the canonical Rust order, starting with delta, gamma, vega
        and theta. Greeks the model cannot produce are omitted.

    Raises
    ------
    TypeError
        If the instrument, market, date or extras has an incompatible type.
    ValueError
        If an input or model is invalid, the merged pricing patch fails
        validation, capture is requested on this Greeks-only route, or a returned Greek is non-finite.
    KeyError
        If required market data is missing.
    RuntimeError
        If pricing or a sensitivity calculation fails.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.dates import VolatilityClock
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
    >>> from finstack_quant.valuations.instruments import EquityOption, standard_option_greeks
    >>> market = MarketContext()
    >>> _ = market.insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.04, "act_365f"))
    >>> _ = market.insert_price("EQUITY-SPOT", 4600.0, currency="USD")
    >>> _ = market.insert_price("EQUITY-DIVYIELD", 0.01)
    >>> _ = market.insert(
    ...     VolSurface(
    ...         "EQUITY-VOL",
    ...         [0.25, 1.0, 2.0],
    ...         [4000, 4500, 5000],
    ...         [[0.2] * 3 for _ in range(3)],
    ...         secondary_axis="strike",
    ...         quote_type="black_lognormal",
    ...         interpolation_mode="vol",
    ...         expiry_clock=VolatilityClock(date(2024, 1, 15), "act_365f"),
    ...     )
    ... )
    >>> standard_option_greeks(EquityOption.example(), market, "2024-01-15")["delta"] > 0
    True
    """
    ...

def list_models() -> list[str]:
    """
    Return every pricing model key registered in the standard pricer registry.

    The list is registry-derived rather than enum-derived, so it reflects real
    dispatch coverage: a model with no registered pricer is omitted. The names
    are the canonical keys accepted by the ``model`` argument of
    :func:`price_instrument`.

    Returns
    -------
    list[str]
        Canonical model keys such as ``"discounting"`` or ``"rates_credit"``,
        deduplicated and sorted.

    Notes
    -----
    This method does not raise; it returns the stored or derived value.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import list_models
    >>> models = list_models()
    >>> all(model in models for model in ("discounting", "hazard_rate", "tree", "rates_credit"))
    True
    """
    ...

def list_models_grouped() -> dict[str, list[str]]:
    """
    Return the standard registry's pricing models grouped by instrument type.

    Only instrument types with at least one registered pricer appear as keys,
    and each entry lists only the models that can price that instrument.

    Returns
    -------
    dict[str, list[str]]
        Mapping from canonical instrument-type name to its sorted model keys.

    Notes
    -----
    This method does not raise; it returns the stored or derived value.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import list_models_grouped
    >>> grouped = list_models_grouped()
    >>> set(("discounting", "hazard_rate", "tree", "rates_credit")).issubset(grouped["bond"])
    True
    """
    ...

def list_standard_metrics() -> list[str]:
    """
    Return all standard metric IDs registered by the Rust valuation engine.

    Returns
    -------
    list[str]
        Sorted list of fully qualified metric keys.

    Notes
    -----
    This method does not raise; it returns the stored or derived value.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import list_standard_metrics
    >>> metrics = list_standard_metrics()
    >>> ("dirty_price" in metrics, "dv01" in metrics)
    (True, True)
    """
    ...

def list_standard_metrics_grouped() -> dict[str, list[str]]:
    """
    Return standard metric IDs grouped by human-readable category.

    Returns
    -------
    dict[str, list[str]]
        Mapping from group label to sorted metric ID lists.

    Notes
    -----
    This method does not raise; it returns the stored or derived value.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import list_standard_metrics_grouped
    >>> grouped = list_standard_metrics_grouped()
    >>> ("Credit" in grouped, "Rates" in grouped)
    (True, True)
    """
    ...

def metrics_for_instrument(instrument_type: str) -> dict[str, list[str]]:
    """
    Return every metric ID the standard registry holds for one instrument type, by group.

    The per-instrument counterpart to :func:`list_standard_metrics_grouped`:
    each display group keeps only the metrics the standard registry applies
    to ``instrument_type``, and groups left empty are omitted. Applicable
    metrics outside every display group, such as ``all_in_rate`` or
    ``parity``, are listed under ``"Instrument Specific"``. A listed metric
    is registered for the type; whether it computes under a given pricing
    model or market still depends on that model and market.

    Parameters
    ----------
    instrument_type : str
        Canonical instrument-type tag, matched exactly in snake case (for
        example ``"bond"``, ``"fx_option"`` or ``"structured_credit"``); the
        same tag an instrument envelope carries in its ``type`` field.

    Returns
    -------
    dict[str, list[str]]
        Mapping from group label to that group's sorted applicable metric
        IDs, in ascending group-label order.

    Raises
    ------
    ValueError
        If ``instrument_type`` is not a known instrument type.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import metrics_for_instrument
    >>> def offers_wal(instrument_type):
    ...     grouped = metrics_for_instrument(instrument_type)
    ...     return any("wal" in ids for ids in grouped.values())
    >>> (offers_wal("fx_option"), offers_wal("structured_credit"))
    (False, True)
    """
    ...

def price_driver_fields() -> list[str]:
    """
    Wire names of the mutually exclusive price-driving market quotes.

    Validation rejects more than one of these on a
    ``instrument_pricing_overrides.market_quotes`` object, so a host editor can
    clear the others when one is entered. Other quotes, such as
    ``implied_volatility``, are not in the set.

    Returns
    -------
    list[str]
        Field names as they appear on the wire, in precedence order.

    Notes
    -----
    This function does not raise; the set is fixed.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import price_driver_fields
    >>> price_driver_fields()[0]
    'quoted_clean_price_pct'
    """
    ...

def standard_deal_families() -> list[dict[str, Any]]:
    """
    Deal families :meth:`StructuredCredit.new_standard` accepts, the one place a host reads them from.

    Returns
    -------
    list[dict[str, Any]]
        One record per family in ``abs``, ``clo``, ``cmbs``, ``rmbs`` order:
        ``deal_type``, the ``new_standard`` argument; ``profile_id``, the registry
        profile supplying the family's frequency and credit assumptions; and
        ``example``, complete ``StandardDealParams`` that ``new_standard`` accepts for
        the family, with its id, tranche ids and ``pool.deal_type`` naming the family.

    Raises
    ------
    ValueError
        If an example cannot be constructed, which its fixed inputs do not trigger.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import standard_deal_families
    >>> [(family["deal_type"], family["profile_id"]) for family in standard_deal_families()][0]
    ('abs', 'abs_auto_standard')
    """
    ...

class MetricPricingOverrides:
    """
    Stored metric-time pricing overrides for an instrument.

    Use this value when setting an instrument's stored controls. Every field
    mirrors the Rust ``MetricPricingOverrides`` struct and takes its Rust
    default if omitted. Instances are immutable and compare by value.
    Call-time changes use a ``MetricPricingOverridesPatch`` dictionary.

    Parameters
    ----------
    bump_config : dict[str, Any], optional
        Finite-difference bump sizes: ``spot_bump_decimal`` (``0.01`` = 1%),
        ``vol_bump_decimal`` (absolute vol, ``0.01`` = 1 vol point),
        ``rate_bump_bp``, ``credit_spread_bump_bp``, ``ytm_bump_bp`` (basis
        points), and ``use_rate_quote_replay`` (opt-in boolean for calibrated
        quote-replay DV01). ``None`` keeps the defaults.
    theta_period : Tenor | str, optional
        Theta / carry horizon as a ``Tenor`` or tenor string (``"1D"``,
        ``"1W"``, ``"1M"``, ``"3M"``); day and week tenors roll fixed days,
        month and year tenors roll calendar months. The default horizon is
        one day. The JSON form is ``{"count": 1, "unit": "weeks"}``.
    breakeven_config : dict[str, Any], optional
        Select the move that offsets carry, for example
        ``{"target": "z_spread", "mode": "linear"}``. Linear mode uses the
        signed sensitivity at valuation. Targets ``z_spread``, ``oas``,
        ``ytm``, ``wacc`` and ``discount_rate`` return basis points.
        ``price`` returns underlying quote points and ``vol_index`` index
        points. ``fx``, ``nav`` and ``basket_mark`` return relative percent
        moves in the FX quote, fund proceeds and NAV, or prepared basket
        marks, respectively. ``implied_vol`` and ``base_correlation``
        return absolute percentage points. ``iterative`` requires a
        repricable yield, volatility or supported spread target. A missing
        or negligible sensitivity leaves the breakeven undefined.
    theta_day_basis : {"calendar_365", "trading_252"}, optional
        Day basis for per-day analytic option theta (EquityOption,
        FxOption, FxDigitalOption): annual theta / 365 (default) or / 252.
    var_config : dict[str, Any], optional
        Historical VaR / expected-shortfall configuration override
        (confidence level, horizon, decay).
    carry_funding_amount : Money | None, optional
        Explicit signed opening funding balance ``B`` for funded carry
        decomposition (``F = B * (1 / D_f(open, H) - 1)``). ``None`` treats
        the position as unfunded (zero funding cost).
    iv_controls : IvControls | None, optional
        Explicit implied-volatility inversion controls (``max_vol``,
        ``vol_tol``, ``max_iterations``, ``price_abs_tol``, ``price_rel_tol``)
        required by registered ``implied_vol`` metrics on European equity
        options.

    Raises
    ------
    ValueError
        If a sub-document is malformed, ``theta_day_basis`` is not one of the
        accepted names, or ``theta_period`` is not a valid positive tenor.
    TypeError
        If ``theta_period`` is neither a ``Tenor`` nor a string, or
        ``carry_funding_amount`` is not a ``Money`` or ``None``.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import MetricPricingOverrides
    >>> opts = MetricPricingOverrides(theta_period="1W", theta_day_basis="trading_252")
    >>> (str(opts.theta_period), opts.theta_day_basis)
    ('1W', 'trading_252')
    >>> MetricPricingOverrides.from_json(opts.to_json()) == opts
    True
    """

    def __init__(
        self,
        *,
        bump_config: BumpConfig | None = None,
        theta_period: Tenor | str | None = None,
        breakeven_config: BreakevenConfig | None = None,
        theta_day_basis: Literal["calendar_365", "trading_252"] | None = None,
        var_config: VarConfig | None = None,
        carry_funding_amount: Money | None = None,
        iv_controls: IvControls | None = None,
    ) -> None:
        """
        Build metric-time overrides from keyword fields.

        Parameters
        ----------
        bump_config : BumpConfig | None, optional
            Finite-difference bump sizes: ``spot_bump_decimal`` (``0.01`` = 1%),
            ``vol_bump_decimal`` (absolute vol, ``0.01`` = 1 vol point),
            ``rate_bump_bp``, ``credit_spread_bump_bp``, ``ytm_bump_bp`` (basis
            points), and ``use_rate_quote_replay`` (opt-in boolean for
            quote-replay DV01). ``None`` keeps the defaults.
        theta_period : Tenor | str, optional
            Theta / carry horizon as a ``Tenor`` or tenor string (``"1D"``,
            ``"1W"``, ``"1M"``, ``"3M"``); day and week tenors roll fixed days,
            month and year tenors roll calendar months. The default horizon is
            one day. The JSON form is ``{"count": 1, "unit": "weeks"}``.
        breakeven_config : BreakevenConfig | None, optional
            Select the move that offsets carry, for example
            ``{"target": "z_spread", "mode": "linear"}``. Linear mode uses the
            signed sensitivity at valuation. Targets ``z_spread``, ``oas``,
            ``ytm``, ``wacc`` and ``discount_rate`` return basis points.
            ``price`` returns underlying quote points and ``vol_index`` index
            points. ``fx``, ``nav`` and ``basket_mark`` return relative percent
            moves in the FX quote, fund proceeds and NAV, or prepared basket
            marks, respectively. ``implied_vol`` and ``base_correlation``
            return absolute percentage points. ``iterative`` requires a
            repricable yield, volatility or supported spread target. A missing
            or negligible sensitivity leaves the breakeven undefined.
        theta_day_basis : {"calendar_365", "trading_252"}, optional
            Day basis for per-day analytic option theta (EquityOption,
            FxOption, FxDigitalOption): annual theta / 365 (default) or / 252.
        var_config : VarConfig | None, optional
            Historical VaR / expected-shortfall configuration override
            (confidence level, horizon, decay).
        carry_funding_amount : Money | None, optional
            Explicit signed opening funding balance ``B`` for funded carry
            decomposition. ``None`` treats the position as unfunded.
        iv_controls : IvControls | None, optional
            Explicit implied-volatility inversion controls required by
            registered ``implied_vol`` metrics on European equity options.

        Raises
        ------
        ValueError
            If a sub-document is malformed, ``theta_day_basis`` is not one of
            the accepted names, or ``theta_period`` is not a valid positive tenor.
        TypeError
            If ``theta_period`` is neither a ``Tenor`` nor a string, or
            ``carry_funding_amount`` is not a ``Money`` or ``None``.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MetricPricingOverrides
        >>> str(MetricPricingOverrides(theta_period="1M").theta_period)
        '1M'
        """
        ...

    @property
    def bump_config(self) -> dict[str, Any]:
        """
        Finite-difference bump configuration.

        Returns
        -------
        dict[str, Any]
            Bump-size document; an empty dict when every size is defaulted.

        Raises
        ------
        ValueError
            If the configuration cannot be serialized to a Python object.
        """
        ...

    @property
    def theta_period(self) -> Tenor | None:
        """
        Theta / carry horizon.

        Returns
        -------
        Tenor or None
            Horizon such as ``Tenor("1W")``, or ``None`` for the one-day default.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def breakeven_config(self) -> dict[str, Any] | None:
        """
        Breakeven solve configuration.

        Returns
        -------
        dict[str, Any] or None
            Configuration document, or ``None`` when breakeven is not requested.

        Raises
        ------
        ValueError
            If the configuration cannot be serialized to a Python object.
        """
        ...

    @property
    def theta_day_basis(self) -> Literal["calendar_365", "trading_252"] | None:
        """
        Day basis for per-day analytic option theta.

        Returns
        -------
        {"calendar_365", "trading_252"} or None
            Serde name of the basis, or ``None`` for the calendar-day default.

        Raises
        ------
        ValueError
            If the basis cannot be rendered as its serde name.
        """
        ...

    @property
    def var_config(self) -> dict[str, Any] | None:
        """
        Historical VaR configuration override.

        Returns
        -------
        dict[str, Any] or None
            Configuration document, or ``None`` when defaults apply.

        Raises
        ------
        ValueError
            If the configuration cannot be serialized to a Python object.
        """
        ...

    @property
    def carry_funding_amount(self) -> Money | None:
        """
        Explicit signed opening funding amount for carry decomposition.

        Returns
        -------
        Money or None
            Signed opening funding balance ``B``, or ``None`` when unfunded.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def iv_controls(self) -> dict[str, Any] | None:
        """
        Implied-volatility inversion controls override.

        Returns
        -------
        dict[str, Any] or None
            Control dictionary (``max_vol``, ``vol_tol``, ``max_iterations``,
            ``price_abs_tol``, ``price_rel_tol``), or ``None`` when unset.

        Raises
        ------
        ValueError
            If the controls cannot be serialized to a Python object.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MetricPricingOverrides:
        """
        Deserialize overrides from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`; unknown fields are
            rejected.

        Returns
        -------
        MetricPricingOverrides
            Parsed overrides.

        Raises
        ------
        ValueError
            If ``json`` is malformed or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MetricPricingOverrides
        >>> str(MetricPricingOverrides.from_json('{"theta_period": {"count": 1, "unit": "weeks"}}').theta_period)
        '1W'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize these overrides to compact JSON.

        Returns
        -------
        str
            JSON document accepted by :meth:`from_json` and by the
            ``metric_pricing_overrides`` argument of :func:`price_instrument`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Value equality on every field.

        Parameters
        ----------
        other : object
            Any object; non-``MetricPricingOverrides`` values compare unequal.

        Returns
        -------
        bool
            Whether all fields match.

        Notes
        -----
        This method does not raise.
        """
        ...

    def __repr__(self) -> str:
        """Return a Python-style constructor form of this value.

        Returns
        -------
        str
            ``MetricPricingOverrides(bump_config=None, ..., theta_period='1W', ...)`` text.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

class MarketHistory:
    """
    Historical market shifts for historical VaR / expected shortfall.

    Typed twin of the ``market_history`` JSON accepted by
    :func:`price_instrument`. Each scenario is one historical date carrying a
    list of risk-factor shifts relative to the base market; the ``"hvar"``
    and ``"expected_shortfall"`` metrics revalue the instrument under every
    scenario.

    Supply the entire sample in ``scenarios``. Each scenario has equal weight.
    An empty sequence represents an empty history.

    Parameters
    ----------
    base_date : datetime.date | datetime.datetime | pd.Timestamp | str
        Reference date of the base market the shifts are relative to.
    scenarios : Sequence[MarketScenario | dict[str, Any]]
        Chronological scenarios: typed :class:`MarketScenario` values built
        from :class:`RiskFactorShift` and :class:`RiskFactorType`, or their
        wire form, each ``{"date": "YYYY-MM-DD", "shifts":
        [{"factor": {...}, "shift": float}, ...]}``. ``factor`` is a
        tagged risk factor: ``{"type": "discount_rate" | "forward_rate" |
        "credit_spread", "curve_id": str, "tenor_years": float}``,
        ``{"type": "equity_spot", "ticker": str}``, ``{"type": "fx_spot",
        "base": "EUR", "quote": "USD"}`` or ``{"type": "implied_vol",
        "vol_surface_id": str, "expiry_years": float, "strike": float}``.
        Discount and forward factors also require an ascending ``grid_years`` list containing
        the exact ``tenor_years`` center. Scenarios that shift a calibrated hazard’s
        discount dependency without shifting its credit quotes require
        ``unshifted_hazard_policies`` keyed by hazard ID, with
        ``"frozen_intensity"`` or ``"refit_original_quotes"``. Rate and spread shifts are decimal (``0.0015`` = 15bp); spot
        shifts are relative (``-0.025`` = -2.5%); vol shifts are absolute
        vol points.

    Raises
    ------
    ValueError
        If a scenario document is malformed or carries unknown fields.
    TypeError
        If ``base_date`` is not a date-like value.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import MarketHistory
    >>> from finstack_quant.valuations.instruments import MarketScenario, RiskFactorShift, RiskFactorType
    >>> five_year = RiskFactorType.discount_rate("USD-OIS", 5.0, [3.0, 5.0, 7.0])
    >>> history = MarketHistory(
    ...     "2024-01-01",
    ...     [
    ...         MarketScenario("2023-12-29", [RiskFactorShift(five_year, 0.0010)]),
    ...         MarketScenario("2023-12-28", [RiskFactorShift(five_year, -0.0005)]),
    ...     ],
    ... )
    >>> (len(history), history.to_pandas()["shift"].tolist())
    (2, [0.001, -0.0005])
    """

    def __init__(
        self,
        base_date: datetime.date | datetime.datetime | pd.Timestamp | str,
        scenarios: Sequence[MarketScenario | dict[str, Any]],
    ) -> None:
        """
        Build a market history from typed scenarios or scenario documents.

        Parameters
        ----------
        base_date : datetime.date | datetime.datetime | pd.Timestamp | str
            Reference date of the base market the shifts are relative to.
        scenarios : Sequence[MarketScenario | dict[str, Any]]
            Chronological scenarios: :class:`MarketScenario` values, or their
            wire form, each ``{"date": "YYYY-MM-DD", "shifts":
            [{"factor": {...}, "shift": float}, ...]}``. ``factor`` is a
            tagged risk factor: ``{"type": "discount_rate" | "forward_rate" |
            "credit_spread", "curve_id": str, "tenor_years": float}``,
            ``{"type": "equity_spot", "ticker": str}``, ``{"type": "fx_spot",
            "base": "EUR", "quote": "USD"}`` or ``{"type": "implied_vol",
            "vol_surface_id": str, "expiry_years": float, "strike": float}``.
            Rate and spread shifts are decimal (``0.0015`` = 15bp); spot
            shifts are relative (``-0.025`` = -2.5%); vol shifts are absolute
            vol points.

        Raises
        ------
        ValueError
            If a scenario document is malformed or carries unknown fields.
        TypeError
            If ``base_date`` is not a date-like value.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MarketHistory
        >>> len(MarketHistory("2024-01-01", []))
        0
        """
        ...

    @property
    def base_date(self) -> datetime.date:
        """
        Reference date of the base market.

        Returns
        -------
        datetime.date
            Base date the shifts are relative to.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def scenarios(self) -> list[dict[str, Any]]:
        """
        Scenario documents in chronological order.

        Returns
        -------
        list[dict[str, Any]]
            ``{"date": ..., "shifts": [...]}`` documents.

        Raises
        ------
        ValueError
            If the scenarios cannot be serialized to Python objects.
        """
        ...

    def __len__(self) -> int:
        """
        Number of scenarios.

        Returns
        -------
        int
            Scenario count.

        Notes
        -----
        This method does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        One row per risk-factor shift as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``date`` (ISO 8601 string), ``type`` (risk-factor tag),
            ``curve_id``, ``tenor_years``, ``ticker``, ``base``, ``quote``,
            ``vol_surface_id``, ``expiry_years``, ``strike`` (null where the
            factor type has no such coordinate) and ``shift``.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        One row per risk-factor shift as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``date`` (ISO 8601 string), ``type`` (risk-factor tag),
            ``curve_id``, ``tenor_years``, ``ticker``, ``base``, ``quote``,
            ``vol_surface_id``, ``expiry_years``, ``strike`` (``NaN``/``None``
            where the factor type has no such coordinate) and ``shift``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the rows cannot be serialized into a table.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        One row per risk-factor shift as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            Columns ``date`` (ISO 8601 string), ``type``, ``curve_id``,
            ``tenor_years``, ``ticker``, ``base``, ``quote``,
            ``vol_surface_id``, ``expiry_years``, ``strike``, and ``shift``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the rows cannot be serialized into a table.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        One row per risk-factor shift as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Columns ``date`` (ISO 8601 string), ``type``, ``curve_id``,
            ``tenor_years``, ``ticker``, ``base``, ``quote``,
            ``vol_surface_id``, ``expiry_years``, ``strike``, and ``shift``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the rows cannot be serialized into a table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> MarketHistory:
        """
        Deserialize a market history from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        MarketHistory
            Parsed history.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MarketHistory
        >>> len(MarketHistory.from_json('{"base_date": "2024-01-01", "scenarios": []}'))
        0
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this history to compact JSON.

        Returns
        -------
        str
            JSON document accepted by :meth:`from_json` and by the
            ``market_history`` argument of :func:`price_instrument`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __repr__(self) -> str:
        """Return a Python-style constructor form of this value.

        Returns
        -------
        str
            ``MarketHistory(base_date=2024-01-01, scenarios=<2 items>)`` text.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

def instrument_cashflows(
    instrument: _InstrumentInput,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    model: Literal["discounting", "hazard_rate"],
) -> InstrumentCashflowEnvelope:
    """
    Per-flow cashflow envelope (DF / survival / PV) for a discountable instrument.

    The Rust
    ``instrument_cashflows`` export, returned as an
    :class:`InstrumentCashflowEnvelope`. Hazard-rate export rejects bonds with
    call, put, or return-floor rights because static rows cannot represent
    their exercise-contingent value. For supported static-flow combinations
    ``total_pv`` reconciles with the instrument's ``base_value``.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed instrument supported by :func:`price_instrument` or a canonical
        ``finstack_quant.instrument/1`` envelope as the dict
        :func:`instrument_envelope_from_spec` returns.
    market : MarketContext
        ``MarketContext``.
    as_of : datetime.date | datetime.datetime | pd.Timestamp | str
        Valuation date, either a date-like object or an ISO 8601 string.
    model : str
        Must be ``"discounting"`` or ``"hazard_rate"``. ``"default"`` is not
        accepted on cashflow export.

    Returns
    -------
    InstrumentCashflowEnvelope
        Header fields, one ``flows`` row per source cashflow and dated ``recovery``
        contributions when the model prices a default recovery claim.

    Raises
    ------
    TypeError
        If ``instrument`` is not a typed instrument or an envelope dict.
    KeyError
        If a curve or fixing series the instrument depends on is missing
        from ``market``.
    ValueError
        If ``model`` is unsupported, the instrument/model pair is not
        registered for cashflow export, a bond with embedded exercise rights
        is requested under a static cashflow model, or a payload is malformed.
    RuntimeError
        If the pricer fails numerically.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
    >>> as_of = datetime.date(2024, 1, 1)
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("B")
    ...     .notional(Money(1000.0, Currency("USD")))
    ...     .issue_date(as_of)
    ...     .maturity(datetime.date(2026, 1, 1))
    ...     .discount_curve_id("USD-OIS")
    ...     .build()
    ... )
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    >>> envelope = instrument_cashflows(bond, market, as_of, "discounting")
    >>> (envelope.instrument_id, len(envelope.to_pandas()))
    ('B', 6)
    """
    ...

class InstrumentCashflowEnvelope(_FactoryOnly):
    """
    Cashflow export for one instrument: header fields plus per-flow rows.

    Typed wrapper of the Rust ``InstrumentCashflowEnvelope`` returned by
    :func:`instrument_cashflows`. ``flows`` holds one dict per cashflow;
    :meth:`to_arrow`, :meth:`to_pandas`, and :meth:`to_polars` provide the
    tabular view.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope
    >>> envelope = InstrumentCashflowEnvelope.from_json(
    ...     '{"instrument_id": "B", "currency": "USD", "model": "discounting",'
    ...     ' "as_of": "2025-01-15", "discount_curve_id": "USD-OIS", "flows": [],'
    ...     ' "total_pv": 0.0, "reconciles_with_base_value": true}'
    ... )
    >>> (envelope.instrument_id, envelope.currency, len(envelope.to_pandas()))
    ('B', 'USD', 0)
    """

    @property
    def plot(self) -> InstrumentCashflowEnvelopePlots:
        """
        Charts of this priced schedule.

        ``flows.plot()`` draws each payment by date and kind. Others include
        ``flows.plot.outstanding_balance()`` and ``flows.plot.leg_pv()``.
        See :class:`~finstack_quant.reporting.accessors.InstrumentCashflowEnvelopePlots`.

        Returns
        -------
        InstrumentCashflowEnvelopePlots
            Chart helper bound to this priced schedule.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def instrument_id(self) -> str:
        """
        Instrument identifier.

        Returns
        -------
        str
            The exported instrument's id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def currency(self) -> str:
        """
        Reporting currency of the row PVs and ``total_pv``.

        Returns
        -------
        str
            ISO-4217 currency code.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def model(self) -> str:
        """
        Model key used for the export.

        Returns
        -------
        str
            ``"discounting"`` or ``"hazard_rate"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def as_of(self) -> datetime.date:
        """
        Valuation date of the export.

        Returns
        -------
        datetime.date
            The valuation date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def discount_curve_id(self) -> str | None:
        """
        Primary discount curve on a native leg in the reporting currency.

        Returns
        -------
        str | None
            Curve identifier, or None when all legs pay in other currencies.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def credit_curve_id(self) -> str | None:
        """
        Hazard curve used under ``hazard_rate``.

        Returns
        -------
        str | None
            The curve id, or ``None`` under ``"discounting"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def recovery_rate(self) -> float | None:
        """
        Recovery rate of the hazard curve.

        Returns
        -------
        float | None
            Recovery as a decimal, or ``None`` under ``"discounting"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def scenario_price_shock_decimal(self) -> float | None:
        """
        Scenario price shock applied to every row ``pv`` and to ``total_pv``.

        Returns
        -------
        float | None
            Shock as a decimal (``-0.10`` multiplies by 0.90), or ``None``
            when the rows are unshocked.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def opening(self) -> dict[str, Any] | None:
        """
        Tracked principal immediately before events on the opening date.

        Returns
        -------
        dict[str, Any] or None
            ISO ``opening_date``, exact Money ``balance`` and inclusive ISO
            ``through_date``, or ``None`` for untracked events.

        Notes
        -----
        This accessor does not raise. It returns the stored value.
        """
        ...

    @property
    def flows(self) -> list[dict[str, Any]]:
        """
        Per-flow rows (serde form of ``CashflowRow``).

        Returns
        -------
        list[dict[str, Any]]
            One dict per source row, including historical events. The exact
            signed Money is native_amount, with amount as its numeric display.
            Each principal instruction includes the exact signed Money
            principal_delta and its economic principal_date, even for zero.
            The closing_outstanding Money reports tracked principal at the
            economic date close, or payment date for an event without a
            principal date, when covered. Its native_pv is a currency-
            tagged Money object with an exact decimal amount, or None for an
            excluded source row. In the numeric table these are nullable floating-point values.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def recovery(self) -> list[dict[str, Any]]:
        """Dated model recovery contributions on the funded claim.

        Returns
        -------
        list[dict[str, Any]]
            Each entry holds the interval end date, a native-currency Money PV
            before scenario shocks, and the shocked reporting-currency PV.

        Notes
        -----
        Reading the stored contributions does not raise.
        """
        ...
    @property
    def total_pv(self) -> float:
        """
        Sum of contractual cash and model recovery PVs in the envelope currency.

        Returns
        -------
        float
            Total present value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def reconciles_with_base_value(self) -> bool:
        """
        Whether ``total_pv`` agrees with the instrument's ``base_value``.

        Returns
        -------
        bool
            ``True`` for every successful export.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def native_pv_by_period(self, periods: PeriodPlan) -> PeriodAggregation:
        """Bucket model-priced cash and default recovery by native currency.

        Parameters
        ----------
        periods : PeriodPlan
            One Gregorian or fiscal plan of 1 to 100,000 contiguous half-open periods. Cash uses its payment date and
            recovery uses the end date of its default interval.

        Returns
        -------
        PeriodAggregation
            Sparse native-currency PV totals before FX conversion and scenario
            price shocks. Dates outside the supplied grid are excluded.

        Raises
        ------
        ValueError
            If the periods are invalid or a total is outside the money range.
        """
        ...
    def cash_amount(
        self,
        kinds: Sequence[CFKind | str],
        start: datetime.date | str,
        end: datetime.date | str,
    ) -> Money:
        """
        Total cash of the selected kinds paid after ``start`` and up to and including ``end``.

        Answers questions such as "what fees does the borrower pay in the next
        year": the window ``(start, end]`` holds a period's cash, which is paid
        at the period end. Amounts are the rows' signed ``amount`` from the
        holder's perspective, undiscounted, before FX and scenario price
        shocks; model recovery is not cash and never counts.

        Parameters
        ----------
        kinds : Sequence[CFKind | str]
            Cashflow kinds to add, at least one, as :class:`CFKind` values or
            wire labels such as ``"commitment_fee"`` or ``"facility_fee"``.
        start : datetime.date or str
            Exclusive start of the payment window; a flow paid on this date is
            not counted.
        end : datetime.date or str
            Inclusive end of the payment window, after ``start``.

        Returns
        -------
        Money
            The total in the selected flows' currency, or zero in the
            envelope's currency when no flow is selected.

        Raises
        ------
        ValueError
            If ``kinds`` is empty or holds an unknown label, ``end`` is not
            after ``start``, or the selected flows are in more than one
            currency.
        TypeError
            If a kind is neither a :class:`CFKind` nor a string.
        RuntimeError
            If the total is not finite.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope
        >>> row = (
        ...     '{"date": "%s", "amount": %s, "currency": "USD", "kind": "%s", "accrual_factor": 0.0,'
        ...     ' "native_amount": {"amount": "%s", "currency": "USD"},'
        ...     ' "year_fraction": null, "rate": null, "discount_factor": null, "discount_curve_id": "USD-OIS",'
        ...     ' "native_pv": null, "pv": 0.0}'
        ... )
        >>> flows = ", ".join([
        ...     row % ("2025-04-15", 10.0, "commitment_fee", 10.0),
        ...     row % ("2026-01-15", 5.0, "facility_fee", 5.0),
        ...     row % ("2026-04-15", 3.0, "facility_fee", 3.0),
        ... ])
        >>> envelope = InstrumentCashflowEnvelope.from_json(
        ...     '{"instrument_id": "RC", "currency": "USD", "model": "discounting", "as_of": "2025-01-15",'
        ...     ' "discount_curve_id": "USD-OIS", "flows": [' + flows + '], "total_pv": 0.0,'
        ...     ' "reconciles_with_base_value": true}'
        ... )
        >>> envelope.cash_amount(["commitment_fee", "facility_fee"], "2025-01-15", "2026-01-15").amount
        15.0
        """
        ...
    def totals_by_kind(self) -> ArrowTable:
        """
        Sum the flows' undiscounted amounts and present values by kind.

        One row per cashflow kind and row currency, in order of first
        appearance in ``flows``. ``amount`` adds the rows' signed amounts,
        from the holder's perspective, in the row currency before discounting,
        FX and scenario price shocks. ``pv`` adds the rows' present values in
        the envelope's reporting currency. Model recovery is not a flow and is
        not included; ``total_pv`` still counts it.

        Returns
        -------
        ArrowTable
            Columns ``kind``, ``currency``, ``amount``, ``pv`` and ``count``.

        Raises
        ------
        RuntimeError
            If a total is not finite.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope
        >>> row = (
        ...     '{"date": "%s", "amount": %s, "currency": "USD", "kind": "%s", "accrual_factor": 0.0,'
        ...     ' "native_amount": {"amount": "%s", "currency": "USD"},'
        ...     ' "year_fraction": 1.0, "rate": null, "discount_factor": 1.0, "discount_curve_id": "USD-OIS",'
        ...     ' "native_pv": {"amount": "%s", "currency": "USD"}, "pv": %s}'
        ... )
        >>> flows = ", ".join([
        ...     row % ("2025-04-15", 10.0, "commitment_fee", 10.0, 9.5, 9.5),
        ...     row % ("2025-07-15", 100.0, "notional", 100.0, 98.0, 98.0),
        ...     row % ("2025-10-15", 5.0, "commitment_fee", 5.0, 4.5, 4.5),
        ... ])
        >>> envelope = InstrumentCashflowEnvelope.from_json(
        ...     '{"instrument_id": "TL", "currency": "USD", "model": "discounting", "as_of": "2025-01-15",'
        ...     ' "discount_curve_id": "USD-OIS", "flows": [' + flows + '], "total_pv": 112.0,'
        ...     ' "reconciles_with_base_value": true}'
        ... )
        >>> envelope.totals_by_kind().to_pandas()[["kind", "amount", "pv", "count"]].to_dict("records")
        [{'kind': 'commitment_fee', 'amount': 15.0, 'pv': 14.0, 'count': 2}, {'kind': 'notional', 'amount': 100.0, 'pv': 98.0, 'count': 1}]
        """
        ...
    def calendar_year_ladder_by_currency(self) -> list[dict[str, Any]]:
        """
        Calendar-year ladders of this envelope, one per row currency.

        Currencies never mix. Ladders follow the first appearance of each
        currency in ``flows``, and each reads ``native_pv``, the row-currency PV
        before FX conversion and any scenario price shock. Ladders count cash
        only: PIK capitalization and defaulted-notional write-down rows are
        excluded from every column. Model recovery contributes to PV only.

        Returns
        -------
        list[dict[str, Any]]
            One ``{"currency": str, "rows": list}`` per row currency; each row has
            ``year``, ``non_principal``, ``principal`` and ``pv``, in the units of
            that currency, by ascending year.

        Raises
        ------
        ValueError
            If an amount or native PV is non-finite.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """
        One row per cashflow as an :class:`~finstack_quant.core.table.ArrowTable`.

        Date columns (``date``, ``reset_date``, ``accrual_start``,
        ``accrual_end``, ``principal_date``) are native Arrow calendar dates.

        Returns
        -------
        ArrowTable
            25-column cashflow table matching the documented row fields.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...
    def to_pandas(self) -> pd.DataFrame:
        """
        One row per cashflow as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``date``, ``amount``, ``currency``, ``kind``,
            ``accrual_factor``, ``accrual_start``, ``accrual_end``,
            ``accrual_day_count``, ``accrual_notional`` (opening
            principal at accrual start, not a period average), ``index_rate``
            (floating index before spread, gearing, caps and floors), ``principal_delta`` and
            ``principal_date`` (a principal row's explicit balance change and
            its balance-effective date; null for rows that move no principal),
            ``year_fraction``, ``rate``, ``reset_date``, ``discount_factor``,
            ``discount_curve_id``, ``survival_probability``,
            ``inflation_index_ratio``, ``prepayment_smm``,
            ``beginning_balance`` and ``ending_balance`` (period pool states),
            ``closing_outstanding`` (the whole tracked balance after all
            movements on the principal date, or payment date if absent),
            ``native_pv`` (row currency, before FX and scenario shock),
            ``fx_rate`` (reporting per row currency) and ``pv``. The five date
            columns (``date``, ``reset_date``, ``accrual_start``,
            ``accrual_end``, ``principal_date``) are parsed to ``datetime64``
            and fields the model does not populate are null. A coupon is
            ``accrual_notional * rate * accrual_factor`` when the balance is
            constant over its accrual period. A draw or repayment inside the
            period changes the coupon but not ``accrual_notional``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the rows cannot be serialized into a table.
        """
        ...
    def to_polars(self) -> pl.DataFrame:
        """
        One row per cashflow as a Polars ``DataFrame``.

        Date columns have Polars ``Date`` dtype.

        Returns
        -------
        pl.DataFrame
            25-column cashflow table matching :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the rows cannot be serialized into a table.
        """
        ...
    def to_pyarrow(self) -> Any:
        """
        One row per cashflow as a ``pyarrow.Table``.

        Date columns have Arrow ``date32`` type.

        Returns
        -------
        pyarrow.Table
            25-column cashflow table matching :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the rows cannot be serialized into a table.
        """
        ...
    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> InstrumentCashflowEnvelope:
        """
        Deserialize an envelope from ``to_json`` output.

        Parameters
        ----------
        json : str
            Serialized ``InstrumentCashflowEnvelope``.

        Returns
        -------
        InstrumentCashflowEnvelope
            The parsed envelope.

        Raises
        ------
        ValueError
            If ``json`` is malformed or misses a required field.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope
        >>> text = (
        ...     '{"instrument_id": "B", "currency": "USD", "model": "discounting",'
        ...     ' "as_of": "2025-01-15", "discount_curve_id": "USD-OIS", "flows": [],'
        ...     ' "total_pv": 0.0, "reconciles_with_base_value": true}'
        ... )
        >>> InstrumentCashflowEnvelope.from_json(text).model
        'discounting'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to compact JSON, for storage or transport.

        Returns
        -------
        str
            The envelope JSON.

        Raises
        ------
        ValueError
            If the envelope cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...
