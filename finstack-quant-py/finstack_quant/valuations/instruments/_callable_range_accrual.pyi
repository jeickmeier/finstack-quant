"""Typed callable range accrual and its builder."""

from __future__ import annotations

import datetime
from typing import Any

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    BermudanCallProvision,
    InstrumentPricingOverrides,
    IssuerCallState,
    RangeAccrualTerms,
    ScenarioPricingOverrides,
)

class CallableRangeAccrual(_FactoryOnly):
    """Range accrual with contractual coupon observations and call dates.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CallableRangeAccrual
    >>> isinstance(CallableRangeAccrual.example(), CallableRangeAccrual)
    True
    """

    @staticmethod
    def builder() -> CallableRangeAccrualBuilder:
        """Start authoring a callable range accrual.

        Returns
        -------
        CallableRangeAccrualBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CallableRangeAccrual
        >>> _ = CallableRangeAccrual.builder().id("example-callable-range-accrual")
        """
        ...

    def to_builder(self) -> CallableRangeAccrualBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        CallableRangeAccrualBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> CallableRangeAccrual:
        """Construct the built-in callable range accrual example.

        Returns
        -------
        CallableRangeAccrual
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CallableRangeAccrual
        >>> CallableRangeAccrual.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> CallableRangeAccrual:
        """
        Deserialize a validated CallableRangeAccrual from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"callable_range_accrual"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        CallableRangeAccrual
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CallableRangeAccrual
        >>> future = CallableRangeAccrual.example()
        >>> CallableRangeAccrual.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`CallableRangeAccrual.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this callable range accrual as a plain Python ``dict``.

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
    def range_accrual(self) -> dict[str, object] | str:
        """Read the contract's range accrual.

        Returns
        -------
        dict[str, object] | str
            Range accrual contract terms (no identity, attributes or overrides of their own).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def call_provision(self) -> dict[str, object] | str:
        """Read the contract's call provision.

        Returns
        -------
        dict[str, object] | str
            Bermudan call provision.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def call_state(self) -> dict[str, Any] | None:
        """Read the recorded issuer call exercise state, if any.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``IssuerCallState`` dictionary, or ``None`` when uncalled.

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
    def payment_status(self) -> str | None:
        """Read the recorded settlement disposition once final or called cash is due.

        Returns
        -------
        str | None
            ``"pending"`` or ``"discharged"`` once payment is due, or ``None``
            before the payment date.

        Raises
        ------
        ValueError
            If the stored disposition cannot be rendered as a wire label.
        """
        ...

class CallableRangeAccrualBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CallableRangeAccrual
    >>> builder = CallableRangeAccrual.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> CallableRangeAccrual:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        CallableRangeAccrual
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> CallableRangeAccrualBuilder:
        """Set the callable range accrual identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        CallableRangeAccrualBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def range_accrual(self, value: RangeAccrualTerms) -> CallableRangeAccrualBuilder:
        """Set the contract's range accrual.

        Parameters
        ----------
        value : RangeAccrualTerms
            Range accrual contract terms (no identity, attributes or overrides of their own).

        Returns
        -------
        CallableRangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def call_provision(self, value: BermudanCallProvision) -> CallableRangeAccrualBuilder:
        """Set the contract's call provision.

        Parameters
        ----------
        value : BermudanCallProvision
            Bermudan call provision.

        Returns
        -------
        CallableRangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def call_state(self, value: IssuerCallState | None) -> CallableRangeAccrualBuilder:
        """Set the recorded issuer call exercise state.

        Parameters
        ----------
        value : dict[str, Any] | None
            Serialized ``IssuerCallState`` dictionary, or ``None`` to clear.

        Returns
        -------
        CallableRangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If ``value`` is malformed or the builder has been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> CallableRangeAccrualBuilder:
        """Set the callable range accrual grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        CallableRangeAccrualBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> CallableRangeAccrualBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        CallableRangeAccrualBuilder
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
    ) -> CallableRangeAccrualBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        CallableRangeAccrualBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> CallableRangeAccrualBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        CallableRangeAccrualBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def position(self, value: str) -> CallableRangeAccrualBuilder:
        """Set the contract's holder position direction.

        Parameters
        ----------
        value : str
            Holder side (``"long"`` or ``"short"``).

        Returns
        -------
        CallableRangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be parsed or the builder has been consumed.
        """
        ...

    def payment_status(self, value: str | None) -> CallableRangeAccrualBuilder:
        """Set the recorded settlement disposition once final or called cash is due.

        Parameters
        ----------
        value : str | None
            ``"pending"`` for an unsettled due claim, ``"discharged"`` for a
            settled claim, or ``None`` before the payment date.

        Returns
        -------
        CallableRangeAccrualBuilder
            The same builder for chaining.

        Raises
        ------
        ValueError
            If the status label is unrecognized or the builder has been consumed.
        """
        ...
