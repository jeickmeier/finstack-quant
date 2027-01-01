"""Typed fixed-income index total-return swap and its builder."""

from __future__ import annotations

import datetime
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    FinancingLegSpec,
    IndexUnderlyingParams,
    InstrumentPricingOverrides,
    OtcMarginSpec,
    ScenarioPricingOverrides,
    TrsScheduleSpec,
)

class FiIndexTotalReturnSwap(_FactoryOnly):
    """Total-return swap on a fixed-income index priced with a carry model.

    Credit indices can supply a separate ``spread_duration_id`` in the
    underlying. Request ``cs01`` to measure first-order index exposure to
    one basis point of credit spread widening, holding benchmark rates and
    carry fixed. The amount in notional currency is negative for a receiver
    with positive spread duration. Results include ``cs01::<index_id>``.
    The independent ``duration_dv01`` uses the rate duration scalar.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import FiIndexTotalReturnSwap
    >>> isinstance(FiIndexTotalReturnSwap.example(), FiIndexTotalReturnSwap)
    True
    """

    @staticmethod
    def builder() -> FiIndexTotalReturnSwapBuilder:
        """Start authoring a fixed-income index total-return swap.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FiIndexTotalReturnSwap
        >>> _ = FiIndexTotalReturnSwap.builder().id("example-fi-index-total-return-swap")
        """
        ...

    def to_builder(self) -> FiIndexTotalReturnSwapBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> FiIndexTotalReturnSwap:
        """Construct the built-in fixed-income index total-return swap example.

        Returns
        -------
        FiIndexTotalReturnSwap
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FiIndexTotalReturnSwap
        >>> FiIndexTotalReturnSwap.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> FiIndexTotalReturnSwap:
        """
        Deserialize a validated FiIndexTotalReturnSwap from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"fi_index_total_return_swap"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        FiIndexTotalReturnSwap
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FiIndexTotalReturnSwap
        >>> future = FiIndexTotalReturnSwap.example()
        >>> FiIndexTotalReturnSwap.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`FiIndexTotalReturnSwap.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this fixed-income index total-return swap as a plain Python ``dict``.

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

    @property
    def expiry(self) -> datetime.date | None:
        """Return the contractual expiry reported by the native instrument.

        Returns
        -------
        datetime.date or None
            Contract expiry where the instrument defines an expiry date.

        Notes
        -----
        This accessor does not raise.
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
    def notional(self) -> Money:
        """Read the contract's notional.

        Returns
        -------
        Money
            Notional amount for the swap.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def underlying(self) -> dict[str, object] | str:
        """Read the contract's underlying.

        Returns
        -------
        dict[str, object] | str
            Index ID, currency and market scalar IDs for annual decimal yield,
            rate duration and optional credit spread duration in years.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def financing_leg(self) -> dict[str, object] | str:
        """Read the contract's financing leg.

        Returns
        -------
        dict[str, object] | str
            Financing leg specification (curves, spread, day count).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def schedule(self) -> dict[str, object] | str:
        """Read the contract's schedule.

        Returns
        -------
        dict[str, object] | str
            Schedule specification (reset and payment dates, and frequency). A reset on a weekend or holiday of the schedule's calendar moves to the next business day, even when adjust_accrual_dates is false.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def side(self) -> dict[str, object] | str:
        """Read the contract's side.

        Returns
        -------
        dict[str, object] | str
            Trade side: receive receives the total-return leg and pays financing; pay pays the total return and receives financing.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def initial_level(self) -> float | None:
        """Read the contract's initial level.

        Returns
        -------
        float | None
            Index level at the first contractual reset, in the index's own units. Used only at inception when no fixing series is supplied; the realized return to date is index_level / initial_level. Subsequent resets require fixing_series_id. Must be positive and finite when set.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def fixing_series_id(self) -> str | None:
        """Read the contract's fixing series id.

        Returns
        -------
        str | None
            Market time-series identifier containing positive total-return index levels on contractual reset dates, including the final one. A reset on a non-business day of the schedule's calendar is read on the next business day. Historical endpoints require exact observations; no yield-based history is inferred.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def vm_mark_id(self) -> str | None:
        """Read the optional variation-margin mark identifier for carry/collateral alignment.

        Returns
        -------
        str | None
            Market scalar identifier for the latest settled VM mark, or ``None`` when unset.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def margin_spec(self) -> dict[str, object] | str | None:
        """Read the contract's margin spec.

        Returns
        -------
        dict[str, object] | str | None
            Optional OTC margin specification for VM/IM. Fixed income index TRS use duration-based margin calculations.

        Notes
        -----
        This property does not raise.
        """
        ...

class FiIndexTotalReturnSwapBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import FiIndexTotalReturnSwap
    >>> builder = FiIndexTotalReturnSwap.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> FiIndexTotalReturnSwap:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        FiIndexTotalReturnSwap
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> FiIndexTotalReturnSwapBuilder:
        """Set the fixed-income index total-return swap identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def notional(self, value: Money) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's notional.

        Parameters
        ----------
        value : Money
            Notional amount for the swap.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def underlying(self, value: IndexUnderlyingParams) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's underlying.

        Parameters
        ----------
        value : IndexUnderlyingParams
            Index ID and currency with optional market scalar IDs. Use
            ``yield_id`` for continuously compounded annual decimal carry,
            ``duration_id`` for rate duration and ``spread_duration_id``
            for credit spread duration. Durations are finite, signed,
            unitless scalars in years. Omit ``spread_duration_id`` for
            non-credit indices. An explicit CS01 request then fails.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def financing_leg(self, value: FinancingLegSpec) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's financing leg.

        Parameters
        ----------
        value : FinancingLegSpec
            Financing leg specification (curves, spread, day count).

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def schedule(self, value: TrsScheduleSpec) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's schedule.

        Parameters
        ----------
        value : TrsScheduleSpec
            Schedule specification (reset and payment dates, and frequency). A reset on a weekend or holiday of the schedule's calendar moves to the next business day, even when adjust_accrual_dates is false.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def side(self, value: dict[str, object] | str) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's side.

        Parameters
        ----------
        value : dict[str, object] | str
            Trade side: receive receives the total-return leg and pays financing; pay pays the total return and receives financing.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def initial_level(self, value: float | None) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's initial level.

        Parameters
        ----------
        value : float | None
            Index level at the first contractual reset, in the index's own units. Used only at inception when no fixing series is supplied; the realized return to date is index_level / initial_level. Subsequent resets require fixing_series_id. Must be positive and finite when set.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def fixing_series_id(self, value: str | None) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's fixing series id.

        Parameters
        ----------
        value : str | None
            Market time-series identifier containing positive total-return index levels on contractual reset dates, including the final one. A reset on a non-business day of the schedule's calendar is read on the next business day. Historical endpoints require exact observations; no yield-based history is inferred.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def vm_mark_id(self, value: str | None) -> FiIndexTotalReturnSwapBuilder:
        """Set the optional variation-margin mark identifier.

        Parameters
        ----------
        value : str | None
            Market scalar identifier supplying the latest settled VM mark, or ``None`` to clear.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def margin_spec(self, value: OtcMarginSpec | None) -> FiIndexTotalReturnSwapBuilder:
        """Set the contract's margin spec.

        Parameters
        ----------
        value : OtcMarginSpec | None
            Optional OTC margin specification for VM/IM. Fixed income index TRS use duration-based margin calculations.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> FiIndexTotalReturnSwapBuilder:
        """Set the fixed-income index total-return swap grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> FiIndexTotalReturnSwapBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(
        self, value: MetricPricingOverrides | dict[str, object]
    ) -> FiIndexTotalReturnSwapBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> FiIndexTotalReturnSwapBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        FiIndexTotalReturnSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
