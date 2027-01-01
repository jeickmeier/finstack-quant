"""Typed commodity swaption and its builder."""

from __future__ import annotations

from datetime import date
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates import DayCount, StubKind, Tenor
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    CommoditySwaptionExercise,
    CommodityUnderlyingParams,
    InstrumentPricingOverrides,
    PaymentDisposition,
    ScenarioPricingOverrides,
)

class CommoditySwaption(_FactoryOnly):
    """Option on a fixed-for-floating commodity swap.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CommoditySwaption
    >>> isinstance(CommoditySwaption.example(), CommoditySwaption)
    True
    """

    @staticmethod
    def builder() -> CommoditySwaptionBuilder:
        """Start authoring a commodity swaption.

        Returns
        -------
        CommoditySwaptionBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CommoditySwaption
        >>> _ = CommoditySwaption.builder().id("example-commodity-swaption")
        """
        ...

    def to_builder(self) -> CommoditySwaptionBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        CommoditySwaptionBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> CommoditySwaption:
        """Construct the built-in commodity swaption example.

        Returns
        -------
        CommoditySwaption
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CommoditySwaption
        >>> CommoditySwaption.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> CommoditySwaption:
        """
        Deserialize a validated CommoditySwaption from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"commodity_swaption"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        CommoditySwaption
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CommoditySwaption
        >>> future = CommoditySwaption.example()
        >>> CommoditySwaption.from_json(future.to_json()).id == future.id != ""
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`CommoditySwaption.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this commodity swaption as a plain Python ``dict``.

        Returns
        -------
        dict[str, object]
            The ``spec`` object of the instrument envelope (JSON-compatible
            values: ``str``, ``float``, ``dict``, ``list``, ``None``).

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def market_dependencies(self) -> dict[str, object]:
        """
        Market-data dependencies declared by the Rust ``Instrument`` trait.

        Returns
        -------
        dict[str, object]
            Serde form of ``MarketDependencies`` (``curves`` grouped by role,
            ``credit_index_ids``, ``market_scalar_ids``,
            ``volatility_dependencies``, ``fx_pairs``, ``series_ids``).

        Raises
        ------
        ValueError
            If the instrument cannot enumerate its dependencies.
        """
        ...

    @property
    def id(self) -> str:
        """
        Stable instrument identifier used in market lookup and results.

        Returns
        -------
        str
            The unique instrument identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def default_model(self) -> str:
        """
        Canonical model key used when ``model="default"`` is passed to ``price_instrument``.

        Returns
        -------
        str
            The registered pricing model key selected for these contract terms.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def instrument_pricing_overrides(self) -> dict[str, object]:
        """
        Instrument-owned pricing inputs (``InstrumentPricingOverrides``) in serde form.

        Returns
        -------
        dict[str, object]
            ``market_quotes`` (quoted clean price, yield, spreads, implied
            volatility, premium) and ``model_config`` (tree model and steps, Monte
            Carlo and Hull-White parameters). Empty sections are omitted; ``{}``
            when none is set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def metric_pricing_overrides(self) -> dict[str, object]:
        """
        Metric-time pricing configuration (``MetricPricingOverrides``) in serde form.

        Returns
        -------
        dict[str, object]
            Bump sizes, theta period and the other metric settings stored on
            the instrument; unset fields are ``None`` or omitted. A
            ``price(..., extras={"metric_pricing_overrides": ...})`` patch is
            merged over it per call.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def scenario_pricing_overrides(self) -> dict[str, object]:
        """
        Scenario-only pricing adjustments (``ScenarioPricingOverrides``) in serde form.

        Returns
        -------
        dict[str, object]
            ``scenario_price_shock_decimal`` and ``scenario_spread_shock_bp``;
            ``{}`` when none is set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def attributes(self) -> Attributes:
        """
        Instrument attributes (tags and metadata) used for scenario selection.

        Returns
        -------
        Attributes
            The attribute bag; empty when none were set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct the exact contract through its canonical instrument JSON.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and the serialized contract argument.

        Raises
        ------
        ValueError
            If serialization of the contract fails.
        """
        ...

    @property
    def underlying(self) -> dict[str, object] | str:
        """Read the contract's underlying.

        Returns
        -------
        dict[str, object] | str
            Commodity underlying parameters (commodity_type, underlying_ticker, unit, currency).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def option_type(self) -> dict[str, object] | str:
        """Read the contract's option type.

        Returns
        -------
        dict[str, object] | str
            Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def expiry(self) -> date:
        """Read the contract's expiry.

        Returns
        -------
        date
            Option expiry date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def underlying_start_date(self) -> date:
        """Read the contract's underlying start date.

        Returns
        -------
        date
            Underlying swap start date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def underlying_maturity(self) -> date:
        """Read the contract's underlying maturity.

        Returns
        -------
        date
            Underlying swap end date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def swap_frequency(self) -> Tenor:
        """Read the contract's swap frequency.

        Returns
        -------
        Tenor
            Underlying swap payment frequency.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def fixed_price(self) -> float:
        """Read the contract's fixed price.

        Returns
        -------
        float
            Fixed price (strike) of the underlying swap.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def quantity(self) -> float:
        """Read the contract's quantity.

        Returns
        -------
        float
            Notional quantity per period.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def forward_curve_id(self) -> str:
        """Read the contract's forward curve id.

        Returns
        -------
        str
            Forward/futures curve ID for commodity price interpolation.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def discount_curve_id(self) -> str:
        """Read the contract's discount curve id.

        Returns
        -------
        str
            Discount curve ID for present value.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def vol_surface_id(self) -> str:
        """Read the contract's vol surface id.

        Returns
        -------
        str
            Volatility surface ID for implied vol.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def calendar_id(self) -> str | None:
        """Read the contract's calendar id.

        Returns
        -------
        str | None
            Optional calendar ID for date adjustments.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def business_day_convention(self) -> str:
        """Read the contract's business day convention.

        Returns
        -------
        str
            Business day convention for date adjustments.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """Read the contract's day count.

        Returns
        -------
        DayCount
            Day count convention for time to expiry.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def settlement(self) -> str:
        """Read the swaption settlement convention (physical swap entry versus cash).

        Returns
        -------
        str
            Canonical serde label of ``CommoditySwaptionSettlement``.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def position(self) -> str:
        """Read the contract's holder position direction.

        Returns
        -------
        str
            Holder side (``"long"`` or ``"short"``).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payment_date(self) -> date | None:
        """Read the optional settlement payment date override.

        Returns
        -------
        date | None
            Explicit cash settlement date override, or ``None`` when settlement
            occurs on ``expiry``.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def observed_exercise(self) -> dict[str, Any] | None:
        """Read the recorded exercise, assignment, or lapse outcome.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``CommoditySwaptionExercise`` record when an exercise
            decision has been booked, or ``None`` before expiry resolution.

        Raises
        ------
        ValueError
            If the stored exercise record cannot be serialized.
        """
        ...

    @property
    def payment_status(self) -> str | None:
        """Read the post-payment settlement disposition of a cash-settled swaption.

        Returns
        -------
        str | None
            ``"pending"`` when payment is due and unpaid, ``"discharged"`` once
            settled, or ``None`` before payment date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def stub(self) -> StubKind:
        """Read the underlying commodity swap schedule stub convention.

        Returns
        -------
        StubKind
            Schedule stub rule applied when building the underlying swap periods.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def period_quantities(self) -> list[float] | None:
        """Read the optional per-period commodity quantities for the underlying swap.

        Returns
        -------
        list[float] | None
            Explicit positive quantity per underlying swap period in contract
            units, or ``None`` when uniform ``quantity`` applies to every period.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def observation_calendar_id(self) -> str | None:
        """Read the optional holiday calendar used for daily pricing observations.

        Returns
        -------
        str | None
            Holiday calendar identifier governing daily averaging fixings, or
            ``None`` when unadjusted business days apply.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payment_lag_days(self) -> int:
        """Read the payment lag in business days after each underlying period end.

        Returns
        -------
        int
            Non-negative number of business days between each underlying swap
            period end and its payment date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def index_lag_days(self) -> int | None:
        """Read the optional index lag in calendar days for floating fixings.

        Returns
        -------
        int | None
            Signed calendar-day offset applied to underlying floating index
            observations, or ``None`` when no index lag is configured.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def include_end(self) -> bool:
        """Read whether each period end date is included in the daily averaging window.

        Returns
        -------
        bool
            ``True`` when the period end date is included in daily averaging
            observations, ``False`` otherwise.

        Notes
        -----
        This property does not raise.
        """
        ...

class CommoditySwaptionBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CommoditySwaption
    >>> builder = CommoditySwaption.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> CommoditySwaption:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        CommoditySwaption
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> CommoditySwaptionBuilder:
        """Set the commodity swaption identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def underlying(self, value: CommodityUnderlyingParams) -> CommoditySwaptionBuilder:
        """Set the contract's underlying.

        Parameters
        ----------
        value : CommodityUnderlyingParams
            Rust ``CommodityUnderlyingParams`` in serde form (a ``dict``): ``commodity_type``,
            ``underlying_ticker``, ``unit`` and ``currency``, all required, e.g.
            ``{"commodity_type": "Energy", "underlying_ticker": "CL", "unit": "BBL", "currency": "USD"}``.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def option_type(self, value: dict[str, object] | str) -> CommoditySwaptionBuilder:
        """Set the contract's option type.

        Parameters
        ----------
        value : dict[str, object] | str
            Option type (call = right to enter pay-fixed swap, put = right to enter receive-fixed swap).

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def expiry(self, value: date | str) -> CommoditySwaptionBuilder:
        """Set the contract's expiry.

        Parameters
        ----------
        value : date | str
            Option expiry date.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def underlying_start_date(self, value: date | str) -> CommoditySwaptionBuilder:
        """Set the contract's underlying start date.

        Parameters
        ----------
        value : date | str
            Underlying swap start date.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def underlying_maturity(self, value: date | str) -> CommoditySwaptionBuilder:
        """Set the contract's underlying maturity.

        Parameters
        ----------
        value : date | str
            Underlying swap end date.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def swap_frequency(self, value: Tenor | str) -> CommoditySwaptionBuilder:
        """Set the contract's swap frequency.

        Parameters
        ----------
        value : Tenor | str
            Underlying swap payment frequency.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def fixed_price(self, value: float) -> CommoditySwaptionBuilder:
        """Set the contract's fixed price.

        Parameters
        ----------
        value : float
            Fixed price (strike) of the underlying swap.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def quantity(self, value: float) -> CommoditySwaptionBuilder:
        """Set the contract's quantity.

        Parameters
        ----------
        value : float
            Notional quantity per period.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def forward_curve_id(self, value: str) -> CommoditySwaptionBuilder:
        """Set the contract's forward curve id.

        Parameters
        ----------
        value : str
            Forward/futures curve ID for commodity price interpolation.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def discount_curve_id(self, value: str) -> CommoditySwaptionBuilder:
        """Set the contract's discount curve id.

        Parameters
        ----------
        value : str
            Discount curve ID for present value.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def vol_surface_id(self, value: str) -> CommoditySwaptionBuilder:
        """Set the contract's vol surface id.

        Parameters
        ----------
        value : str
            Volatility surface ID for implied vol.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def calendar_id(self, value: str | None) -> CommoditySwaptionBuilder:
        """Set the contract's calendar id.

        Parameters
        ----------
        value : str | None
            Optional calendar ID for date adjustments.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def business_day_convention(self, value: str) -> CommoditySwaptionBuilder:
        """Set the contract's business day convention.

        Parameters
        ----------
        value : str
            Business day convention for date adjustments.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def day_count(self, value: DayCount | str) -> CommoditySwaptionBuilder:
        """Set the contract's day count.

        Parameters
        ----------
        value : DayCount | str
            Day count convention for time to expiry.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def settlement(self, value: str) -> CommoditySwaptionBuilder:
        """Set the swaption settlement convention.

        Parameters
        ----------
        value : str
            Canonical serde label of ``CommoditySwaptionSettlement``.

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized settlement label or the builder has been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> CommoditySwaptionBuilder:
        """Set the commodity swaption grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> CommoditySwaptionBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        CommoditySwaptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> CommoditySwaptionBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        CommoditySwaptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> CommoditySwaptionBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        CommoditySwaptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def position(self, value: str) -> CommoditySwaptionBuilder:
        """Set the contract's holder position direction.

        Parameters
        ----------
        value : str
            Holder side (``"long"`` or ``"short"``).

        Returns
        -------
        CommoditySwaptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be parsed or the builder has been consumed.
        """
        ...

    def payment_date(self, value: date | str | None) -> CommoditySwaptionBuilder:
        """Set the optional settlement payment date override.

        Parameters
        ----------
        value : date | str | None
            Explicit cash settlement date (``datetime.date`` or ISO-8601
            ``"YYYY-MM-DD"`` string), or ``None`` to settle on ``expiry``.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated payment date override.

        Raises
        ------
        ValueError
            If ``value`` is not a valid date or the builder has been consumed.
        TypeError
            If ``value`` is not a date-like object, string, or ``None``.
        """
        ...

    def observed_exercise(self, value: CommoditySwaptionExercise | None) -> CommoditySwaptionBuilder:
        """Set the recorded exercise, assignment, or lapse outcome.

        Parameters
        ----------
        value : CommoditySwaptionExercise | None
            Serialized ``CommoditySwaptionExercise`` mapping recording the
            exercise outcome, or ``None`` to clear it.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated exercise record.

        Raises
        ------
        ValueError
            If ``value`` cannot be decoded as ``CommoditySwaptionExercise`` or
            the builder has been consumed.
        """
        ...

    def payment_status(self, value: PaymentDisposition | None) -> CommoditySwaptionBuilder:
        """Set the post-payment settlement disposition for a cash-settled swaption.

        Parameters
        ----------
        value : PaymentDisposition | None
            ``"pending"`` when payment is due and unpaid, ``"discharged"`` once
            settled, or ``None`` before payment date.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated payment disposition.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized disposition label or the builder
            has been consumed.
        """
        ...

    def stub(self, value: StubKind | str) -> CommoditySwaptionBuilder:
        """Set the underlying commodity swap schedule stub convention.

        Parameters
        ----------
        value : StubKind | str
            Schedule stub rule (``StubKind`` instance or canonical wire label
            such as ``"short_front"`` or ``"none"``).

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated stub rule.

        Raises
        ------
        ValueError
            If ``value`` is not a valid stub convention or the builder has been
            consumed.
        """
        ...

    def period_quantities(self, value: list[float] | None) -> CommoditySwaptionBuilder:
        """Set the optional per-period commodity quantities for the underlying swap.

        Parameters
        ----------
        value : list[float] | None
            Per-period positive quantities in contract units matching the
            underlying swap schedule length, or ``None`` to use uniform
            ``quantity``.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated per-period quantities.

        Raises
        ------
        ValueError
            If the builder has already been consumed.
        TypeError
            If ``value`` is neither a sequence of numbers nor ``None``.
        """
        ...

    def observation_calendar_id(self, value: str | None) -> CommoditySwaptionBuilder:
        """Set the optional holiday calendar used for daily pricing observations.

        Parameters
        ----------
        value : str | None
            Holiday calendar identifier for daily averaging fixings (for
            example ``"nyse"``), or ``None`` to omit.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated observation calendar id.

        Raises
        ------
        ValueError
            If the builder has already been consumed.
        """
        ...

    def payment_lag_days(self, value: int) -> CommoditySwaptionBuilder:
        """Set the payment lag in business days after each underlying period end.

        Parameters
        ----------
        value : int
            Non-negative integer number of business days between each underlying
            period end and its cash settlement date.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated payment lag.

        Raises
        ------
        ValueError
            If ``value`` is negative or the builder has already been consumed.
        OverflowError
            If ``value`` is negative or exceeds the unsigned 32-bit range.
        """
        ...

    def index_lag_days(self, value: int | None) -> CommoditySwaptionBuilder:
        """Set the optional index lag in calendar days for floating fixings.

        Parameters
        ----------
        value : int | None
            Signed calendar-day offset for underlying floating index
            observations, or ``None`` to clear the lag.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated index lag.

        Raises
        ------
        ValueError
            If the builder has already been consumed.
        """
        ...

    def include_end(self, value: bool) -> CommoditySwaptionBuilder:
        """Set whether each period end date is included in the daily averaging window.

        Parameters
        ----------
        value : bool
            ``True`` to include the period end date in daily averaging
            observations, ``False`` to exclude it.

        Returns
        -------
        CommoditySwaptionBuilder
            The same builder carrying the updated averaging boundary flag.

        Raises
        ------
        ValueError
            If the builder has already been consumed.
        """
        ...
