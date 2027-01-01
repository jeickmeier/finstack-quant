"""Optional positive spot override in quote currency per unit of base currency. Pass null to clear it.."""

from __future__ import annotations

import datetime
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides

from finstack_quant.valuations.instruments._listed import ListedFutureTerms
from finstack_quant._wire.valuations import (
    FxFutureMarkSource,
    FxSpotBasis,
    InstrumentPricingOverrides,
    PaymentDisposition,
    ScenarioPricingOverrides,
    SettlementType,
)

class FxFuture(_FactoryOnly):
    """Optional positive spot override in quote currency per unit of base currency. Pass null to clear it..

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import FxFuture
    >>> isinstance(FxFuture.example(), FxFuture)
    True
    """

    @staticmethod
    def builder() -> FxFutureBuilder:
        """Start authoring an FX future.

        Returns
        -------
        FxFutureBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxFuture
        >>> _ = FxFuture.builder().id("example-fx-future")
        """
        ...

    def to_builder(self) -> FxFutureBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        FxFutureBuilder
            Builder retaining exchange terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> FxFuture:
        """Construct the built-in FX future example.

        Returns
        -------
        FxFuture
            Validated position and exchange lifecycle terms.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxFuture
        >>> FxFuture.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> FxFuture:
        """
        Deserialize a validated FxFuture from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"fx_future"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        FxFuture
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxFuture
        >>> future = FxFuture.example()
        >>> FxFuture.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`FxFuture.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this FX future as a plain Python ``dict``.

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
    def terms(self) -> ListedFutureTerms:
        """Return an independent copy of the listed position and settlement terms.

        Returns
        -------
        ListedFutureTerms
            Position, contract multiplier, trade and official marks, and lifecycle dates.

        Notes
        -----
        This method does not raise.
        """
        ...

    @property
    def base_currency(self) -> str:
        """Read the contract's base currency.

        Returns
        -------
        str
            ISO currency code in the denominator of quote currency per unit of base currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def domestic_discount_curve_id(self) -> str:
        """Read the contract's domestic discount curve identifier.

        Returns
        -------
        str
            Market identifier of the quote-currency discount curve.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def foreign_discount_curve_id(self) -> str:
        """Read the contract's foreign discount curve identifier.

        Returns
        -------
        str
            Market identifier of the base-currency discount curve.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def quoted_spot(self) -> float | None:
        """Read the contract's explicit quoted FX spot override.

        Returns
        -------
        float | None
            Positive spot override in quote currency per unit of base currency, or ``None`` if resolved from market FX data.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def mark_source(self) -> str:
        """Read the explicit live-mark source election for the FX future.

        Returns
        -------
        str
            ``"observed_mark"`` (exchange mark) or ``"cip_proxy"`` (covered
            interest parity forward proxy).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spot_basis(self) -> dict[str, Any]:
        """Read the FX spot value-date basis election.

        Returns
        -------
        dict[str, Any]
            Serialized ``FxSpotBasis`` mapping (``{"type": "cash"}`` or
            ``{"type": "value_date", "date": "YYYY-MM-DD"}``).

        Raises
        ------
        ValueError
            If the stored spot basis cannot be serialized.
        """
        ...

    @property
    def settlement_type(self) -> str:
        """Read the contract's settlement convention.

        Returns
        -------
        str
            ``"cash"`` or ``"physical"`` settlement convention.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def applied_clearing_price(self) -> float | None:
        """Read the applied clearing price for variation margin settlement.

        Returns
        -------
        float | None
            Positive finite clearing price in quote currency per unit of base
            currency, or ``None`` when no clearing mark is booked.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def variation_margin_payment_date(self) -> datetime.date | None:
        """Read the variation-margin payment date override.

        Returns
        -------
        datetime.date | None
            Explicit variation-margin settlement date, or ``None`` when using
            the standard contract schedule.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def variation_margin_status(self) -> str | None:
        """Read the variation-margin settlement disposition.

        Returns
        -------
        str | None
            ``"pending"`` when margin is due and unpaid, ``"discharged"`` once
            settled, or ``None`` prior to settlement.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def delivery_payment_status(self) -> str | None:
        """Read the physical delivery settlement disposition.

        Returns
        -------
        str | None
            ``"pending"`` when delivery settlement is due and unpaid,
            ``"discharged"`` once settled, or ``None`` prior to delivery.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class FxFutureBuilder(_FactoryOnly):
    """Fluent builder for listed contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import FxFuture
    >>> builder = FxFuture.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> FxFuture:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        FxFuture
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> FxFutureBuilder:
        """Set the FX future identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        FxFutureBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def terms(self, value: ListedFutureTerms) -> FxFutureBuilder:
        """Set the FX future contract terms.

        Parameters
        ----------
        value : ListedFutureTerms
            Position, contract multiplier, trade and official marks, and lifecycle dates.

        Returns
        -------
        FxFutureBuilder
            The active builder.

        Raises
        ------
        ValueError
            If the value is invalid or the builder has already been consumed.
        TypeError
            If the value has an incompatible host type.
        """
        ...

    def base_currency(self, value: str) -> FxFutureBuilder:
        """Set the contract's base currency.

        Parameters
        ----------
        value : str
            ISO currency in the denominator of quote currency per unit of base currency.

        Returns
        -------
        FxFutureBuilder
            Active builder with the requested input.

        Raises
        ------
        ValueError
            If the field is invalid or the builder has already been consumed.
        """
        ...

    def domestic_discount_curve_id(self, value: str) -> FxFutureBuilder:
        """Set the contract's domestic discount curve id.

        Parameters
        ----------
        value : str
            Market identifier of the quote-currency discount curve.

        Returns
        -------
        FxFutureBuilder
            Active builder with the requested input.

        Raises
        ------
        ValueError
            If the field is invalid or the builder has already been consumed.
        """
        ...

    def foreign_discount_curve_id(self, value: str) -> FxFutureBuilder:
        """Set the contract's foreign discount curve id.

        Parameters
        ----------
        value : str
            Market identifier of the base-currency discount curve.

        Returns
        -------
        FxFutureBuilder
            Active builder with the requested input.

        Raises
        ------
        ValueError
            If the field is invalid or the builder has already been consumed.
        """
        ...

    def quoted_spot(self, value: float | None) -> FxFutureBuilder:
        """Set the contract's quoted spot.

        Parameters
        ----------
        value : float | None
            Optional positive spot override in quote currency per unit of base currency. Pass None to clear it.

        Returns
        -------
        FxFutureBuilder
            Active builder with the requested input.

        Raises
        ------
        ValueError
            If the field is invalid or the builder has already been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> FxFutureBuilder:
        """Set the FX future grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        FxFutureBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> FxFutureBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        FxFutureBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> FxFutureBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        FxFutureBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> FxFutureBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        FxFutureBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def mark_source(self, value: FxFutureMarkSource) -> FxFutureBuilder:
        """Set the explicit live-mark source election for the FX future.

        Parameters
        ----------
        value : FxFutureMarkSource
            Live-mark source label: ``"observed_mark"`` or ``"cip_proxy"``.

        Returns
        -------
        FxFutureBuilder
            The same builder carrying the updated mark source election.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized mark source or the builder has been
            consumed.
        """
        ...

    def spot_basis(self, value: FxSpotBasis) -> FxFutureBuilder:
        """Set the FX spot value-date basis election.

        Parameters
        ----------
        value : FxSpotBasis
            Serialized ``FxSpotBasis`` mapping (``{"type": "cash"}`` or
            ``{"type": "value_date", "date": "YYYY-MM-DD"}``).

        Returns
        -------
        FxFutureBuilder
            The same builder carrying the updated spot basis.

        Raises
        ------
        ValueError
            If ``value`` cannot be decoded as ``FxSpotBasis`` or the builder has
            been consumed.
        """
        ...

    def settlement_type(self, value: SettlementType) -> FxFutureBuilder:
        """Set the contract's settlement convention.

        Parameters
        ----------
        value : SettlementType
            Settlement convention wire label: ``"cash"`` or ``"physical"``.

        Returns
        -------
        FxFutureBuilder
            The same builder carrying the updated settlement convention.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized settlement type or the builder has
            been consumed.
        """
        ...

    def applied_clearing_price(self, value: float | None) -> FxFutureBuilder:
        """Set the applied clearing price for variation margin settlement.

        Parameters
        ----------
        value : float | None
            Positive finite clearing price in quote currency per unit of base
            currency, or ``None`` to clear it.

        Returns
        -------
        FxFutureBuilder
            The same builder carrying the updated clearing price.

        Raises
        ------
        ValueError
            If the builder has already been consumed.
        """
        ...

    def variation_margin_payment_date(self, value: datetime.date | str | None) -> FxFutureBuilder:
        """Set the variation-margin payment date override.

        Parameters
        ----------
        value : datetime.date | str | None
            Explicit variation-margin payment date (``datetime.date`` or
            ISO-8601 ``"YYYY-MM-DD"`` string), or ``None`` to clear it.

        Returns
        -------
        FxFutureBuilder
            The same builder carrying the updated variation-margin payment date.

        Raises
        ------
        ValueError
            If ``value`` is not a valid date or the builder has been consumed.
        TypeError
            If ``value`` is not a date-like object, string, or ``None``.
        """
        ...

    def variation_margin_status(self, value: PaymentDisposition | None) -> FxFutureBuilder:
        """Set the variation-margin settlement disposition.

        Parameters
        ----------
        value : PaymentDisposition | None
            ``"pending"`` when margin is due and unpaid, ``"discharged"`` once
            settled, or ``None`` to clear it.

        Returns
        -------
        FxFutureBuilder
            The same builder carrying the updated variation-margin status.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized disposition label or the builder
            has been consumed.
        """
        ...

    def delivery_payment_status(self, value: PaymentDisposition | None) -> FxFutureBuilder:
        """Set the physical delivery settlement disposition.

        Parameters
        ----------
        value : PaymentDisposition | None
            ``"pending"`` when delivery settlement is due and unpaid,
            ``"discharged"`` once settled, or ``None`` to clear it.

        Returns
        -------
        FxFutureBuilder
            The same builder carrying the updated delivery settlement status.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized disposition label or the builder
            has been consumed.
        """
        ...
