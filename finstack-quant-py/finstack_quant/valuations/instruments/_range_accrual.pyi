"""Typed range accrual and its builder."""

from __future__ import annotations

import datetime
from typing import Any

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    InstrumentPricingOverrides,
    RangeAccrualTerms,
    ScenarioPricingOverrides,
    SeriesAuthority,
)

class RangeAccrual(_FactoryOnly):
    """Coupon accrual based on how often the observed reference falls inside a specified range.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import RangeAccrual
    >>> isinstance(RangeAccrual.example(), RangeAccrual)
    True
    """

    @staticmethod
    def builder() -> RangeAccrualBuilder:
        """Start authoring a range accrual.

        Returns
        -------
        RangeAccrualBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RangeAccrual
        >>> _ = RangeAccrual.builder().id("example-range-accrual")
        """
        ...

    def to_builder(self) -> RangeAccrualBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        RangeAccrualBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> RangeAccrual:
        """Construct the built-in range accrual example.

        Returns
        -------
        RangeAccrual
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RangeAccrual
        >>> RangeAccrual.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> RangeAccrual:
        """
        Deserialize a validated RangeAccrual from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"range_accrual"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        RangeAccrual
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RangeAccrual
        >>> future = RangeAccrual.example()
        >>> RangeAccrual.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`RangeAccrual.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this range accrual as a plain Python ``dict``.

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
    def position(self) -> str:
        """Read the holder position direction.

        Returns
        -------
        str
            ``"long"`` (receives the conditional coupon) or ``"short"`` (pays it).

        Raises
        ------
        ValueError
            If the position label cannot be serialized.
        """
        ...

    @property
    def terms(self) -> dict[str, object] | str:
        """Read the contract's terms.

        Returns
        -------
        dict[str, object] | str
            Contract terms of the range accrual, serialized flat at this level.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def static_replication_bandwidth(self) -> float | None:
        """Read the relative outer call-spread bandwidth for static replication.

        Returns
        -------
        float | None
            Explicit bandwidth ``0 < b < 1`` for static replication, or ``None``.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def observation_authority(self) -> dict[str, Any] | None:
        """Read the publication authority for certified historical observation tallies.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``SeriesAuthority`` mapping, or ``None`` when unset.

        Raises
        ------
        ValueError
            If the authority cannot be serialized.
        """
        ...

    @property
    def payment_status(self) -> str | None:
        """Read settlement evidence for the range coupon.

        Returns
        -------
        str | None
            Use pending for money owed today or discharged for a settled claim. Omit only before the due date.

        Raises
        ------
        ValueError
            If serialization of the recorded evidence fails.
        """
        ...

class RangeAccrualBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import RangeAccrual
    >>> builder = RangeAccrual.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> RangeAccrual:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        RangeAccrual
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> RangeAccrualBuilder:
        """Set the range accrual identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        RangeAccrualBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def position(self, value: str) -> RangeAccrualBuilder:
        """Set the holder position direction.

        Parameters
        ----------
        value : str
            ``"long"`` (receives the conditional coupon) or ``"short"`` (pays it).

        Returns
        -------
        RangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized position label or the builder has been consumed.
        """
        ...

    def terms(self, value: RangeAccrualTerms) -> RangeAccrualBuilder:
        """Set the contract's terms.

        Parameters
        ----------
        value : RangeAccrualTerms
            Contract terms of the range accrual, serialized flat at this level.

        Returns
        -------
        RangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def static_replication_bandwidth(self, value: float | None) -> RangeAccrualBuilder:
        """Set the relative outer call-spread bandwidth for static replication.

        Parameters
        ----------
        value : float | None
            Relative bandwidth ``0 < b < 1``, or ``None`` to clear it.

        Returns
        -------
        RangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def observation_authority(self, value: SeriesAuthority | None) -> RangeAccrualBuilder:
        """Set the publication authority for certified historical observation tallies.

        Parameters
        ----------
        value : dict[str, Any] | None
            Serialized ``SeriesAuthority`` mapping, or ``None`` to clear it.

        Returns
        -------
        RangeAccrualBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        """
        ...

    def payment_status(self, value: str | None) -> RangeAccrualBuilder:
        """Set settlement evidence for the range coupon.

        Parameters
        ----------
        value : str | None
            Use pending for money owed today or discharged for a settled claim. Omit only before the due date.

        Returns
        -------
        RangeAccrualBuilder
            Active builder carrying the settlement evidence.

        Raises
        ------
        ValueError
            If a status is unknown or the builder has already been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> RangeAccrualBuilder:
        """Set the range accrual grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        RangeAccrualBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> RangeAccrualBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        RangeAccrualBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> RangeAccrualBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        RangeAccrualBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> RangeAccrualBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        RangeAccrualBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
