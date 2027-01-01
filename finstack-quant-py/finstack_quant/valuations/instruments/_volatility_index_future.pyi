"""Market price-curve identifier for futures index levels expressed in index points.."""

from __future__ import annotations

import datetime
from typing import Any

import pandas as pd
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides

from finstack_quant.valuations.instruments._listed import ListedFutureTerms
from finstack_quant._wire.valuations import InstrumentPricingOverrides, ScenarioPricingOverrides

class VolatilityIndexFuture(_FactoryOnly):
    """Market price-curve identifier for futures index levels expressed in index points..

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import VolatilityIndexFuture
    >>> isinstance(VolatilityIndexFuture.example(), VolatilityIndexFuture)
    True
    """

    @staticmethod
    def builder() -> VolatilityIndexFutureBuilder:
        """Start authoring a volatility-index future.

        Returns
        -------
        VolatilityIndexFutureBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import VolatilityIndexFuture
        >>> _ = VolatilityIndexFuture.builder().id("example-volatility-index-future")
        """
        ...

    def to_builder(self) -> VolatilityIndexFutureBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        VolatilityIndexFutureBuilder
            Builder retaining exchange terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> VolatilityIndexFuture:
        """Construct the built-in volatility-index future example.

        Returns
        -------
        VolatilityIndexFuture
            Validated position and exchange lifecycle terms.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import VolatilityIndexFuture
        >>> VolatilityIndexFuture.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> VolatilityIndexFuture:
        """
        Deserialize a validated VolatilityIndexFuture from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"volatility_index_future"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        VolatilityIndexFuture
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import VolatilityIndexFuture
        >>> future = VolatilityIndexFuture.example()
        >>> VolatilityIndexFuture.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`VolatilityIndexFuture.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this volatility-index future as a plain Python ``dict``.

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
    def vol_index_curve_id(self) -> str:
        """Market price-curve identifier for futures index levels expressed in index points.

        Returns
        -------
        str
            Volatility index curve identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def payment_date(self) -> datetime.date | None:
        """Optional cash settlement payment date.

        Returns
        -------
        datetime.date | None
            Settlement payment date, or ``None`` when settled on expiry.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def discount_curve_id(self) -> str | None:
        """Optional discount curve identifier for unpaid SOQ settlement discounting.

        Returns
        -------
        str | None
            Discount curve identifier used between ``settlement_date`` and
            ``payment_date``, or ``None`` when unset.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class VolatilityIndexFutureBuilder(_FactoryOnly):
    """Fluent builder for listed contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import VolatilityIndexFuture
    >>> builder = VolatilityIndexFuture.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> VolatilityIndexFuture:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        VolatilityIndexFuture
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> VolatilityIndexFutureBuilder:
        """Set the volatility-index future identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        VolatilityIndexFutureBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def terms(self, value: ListedFutureTerms) -> VolatilityIndexFutureBuilder:
        """Set the volatility-index future contract terms.

        Parameters
        ----------
        value : ListedFutureTerms
            Position, contract multiplier, trade and official marks, and lifecycle dates.

        Returns
        -------
        VolatilityIndexFutureBuilder
            The active builder.

        Raises
        ------
        ValueError
            If the value is invalid or the builder has already been consumed.
        TypeError
            If the value has an incompatible host type.
        """
        ...

    def vol_index_curve_id(self, value: str) -> VolatilityIndexFutureBuilder:
        """Set the contract's vol index curve id.

        Parameters
        ----------
        value : str
            Market price-curve identifier for futures index levels expressed in index points.

        Returns
        -------
        VolatilityIndexFutureBuilder
            Active builder with the requested input.

        Raises
        ------
        ValueError
            If the field is invalid or the builder has already been consumed.
        """
        ...

    def payment_date(
        self, value: datetime.date | datetime.datetime | pd.Timestamp | str | None
    ) -> VolatilityIndexFutureBuilder:
        """Set the optional cash settlement payment date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str | None
            Settlement payment date (ISO 8601 strings accepted), or ``None`` to settle on expiry.

        Returns
        -------
        VolatilityIndexFutureBuilder
            Active builder with the requested input.

        Raises
        ------
        ValueError
            If a date is malformed or the builder has already been consumed.
        """
        ...

    def discount_curve_id(self, value: str | None) -> VolatilityIndexFutureBuilder:
        """Set the optional discount curve identifier for delayed settlement payment.

        Parameters
        ----------
        value : str | None
            Discount curve identifier used when ``settlement_date <= as_of < payment_date``,
            or ``None`` to clear.

        Returns
        -------
        VolatilityIndexFutureBuilder
            Active builder with the requested input.

        Raises
        ------
        ValueError
            If the builder has already been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> VolatilityIndexFutureBuilder:
        """Set the volatility-index future grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        VolatilityIndexFutureBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> VolatilityIndexFutureBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        VolatilityIndexFutureBuilder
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
    ) -> VolatilityIndexFutureBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        VolatilityIndexFutureBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> VolatilityIndexFutureBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        VolatilityIndexFutureBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
