"""Typed snowball note and its builder."""

from __future__ import annotations

import datetime
from datetime import date
from typing import Any
from decimal import Decimal
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.dates import DayCount
from finstack_quant.core.dates import Tenor
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    InstrumentPricingOverrides,
    PaymentDisposition,
    RateNotePeriod,
    ScenarioPricingOverrides,
    SnowballState,
)

class Snowball(_FactoryOnly):
    """Structured note with contractual observation and redemption rules.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Snowball
    >>> isinstance(Snowball.example(), Snowball)
    True
    """

    @staticmethod
    def builder() -> SnowballBuilder:
        """Start authoring a snowball note.

        Returns
        -------
        SnowballBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Snowball
        >>> _ = Snowball.builder().id("example-snowball")
        """
        ...

    def to_builder(self) -> SnowballBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        SnowballBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> Snowball:
        """Construct the built-in snowball note example.

        Returns
        -------
        Snowball
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Snowball
        >>> Snowball.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> Snowball:
        """
        Deserialize a validated Snowball from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"snowball"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        Snowball
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Snowball
        >>> future = Snowball.example()
        >>> Snowball.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`Snowball.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this snowball note as a plain Python ``dict``.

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
    def variant(self) -> dict[str, object] | str:
        """Read the contract's variant.

        Returns
        -------
        dict[str, object] | str
            Snowball or inverse floater variant (carrying initial coupon or gearing).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def position(self) -> str:
        """Read the contract's position side.

        Returns
        -------
        str
            ``"long"`` or ``"short"`` position label.

        Raises
        ------
        ValueError
            If the stored position label cannot be serialized.
        """
        ...

    @property
    def fixed_rate(self) -> Decimal:
        """Read the contract's fixed rate.

        Returns
        -------
        Decimal
            Fixed rate component as a decimal annual rate (0.05 = 5%).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def coupon_floor(self) -> Decimal:
        """Read the contract's coupon floor.

        Returns
        -------
        Decimal
            Floor on each period coupon (typically ``Decimal("0")``).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def coupon_cap(self) -> Decimal | None:
        """Read the contract's coupon cap.

        Returns
        -------
        Decimal | None
            Optional cap on each period coupon.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def notional(self) -> Money:
        """Read the contract's notional.

        Returns
        -------
        Money
            Notional amount.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def start_date(self) -> date:
        """Read the contract's start date.

        Returns
        -------
        date
            Accrual start of the first coupon period; also the first in-advance fixing date.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payment_dates(self) -> list[date]:
        """Read the contract's payment dates.

        Returns
        -------
        list[date]
            Coupon payment dates, one per period, strictly ascending and after start_date. Period i accrues from the previous payment date (or start_date) to payment_dates[i] and fixes in advance at its start.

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
            Rates forward curve that projects the floating index (also the fixing-series key).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def index_tenor(self) -> Tenor:
        """Read the contract's index tenor.

        Returns
        -------
        Tenor
            Contractual tenor of the observed floating index (must match the forward curve tenor).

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
            Discount curve ID.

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
            Day count convention.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def periods(self) -> list[dict[str, Any]] | None:
        """Read the explicit per-period schedule for the snowball note.

        Returns
        -------
        list[dict[str, Any]] | None
            Serialized list of ``RateNotePeriod`` rows specifying explicit
            accrual, fixing, payment dates, and statuses, or ``None`` when
            derived from ``start_date`` and ``payment_dates``.

        Raises
        ------
        ValueError
            If the stored periods cannot be serialized.
        """
        ...

    @property
    def seasoned_state(self) -> dict[str, Any] | None:
        """Read the authorized historical seasoned state.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``SnowballState`` fixing prefix or validated coupon
            snapshot for seasoned notes, or ``None`` for unseasoned trades.

        Raises
        ------
        ValueError
            If the stored seasoned state cannot be serialized.
        """
        ...

    @property
    def principal_status(self) -> str | None:
        """Read the recorded settlement disposition of maturity principal.

        Returns
        -------
        str | None
            ``"pending"`` when maturity principal is due and unpaid,
            ``"discharged"`` once settled, or ``None`` before maturity.

        Notes
        -----
        This property does not raise.
        """
        ...

class SnowballBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Snowball
    >>> builder = Snowball.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> Snowball:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        Snowball
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> SnowballBuilder:
        """Set the snowball note identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        SnowballBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def variant(self, value: dict[str, object] | str) -> SnowballBuilder:
        """Set the contract's variant.

        Parameters
        ----------
        value : dict[str, object] | str
            Snowball or inverse floater variant (carrying initial coupon or gearing).

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def position(self, value: str) -> SnowballBuilder:
        """Set the contract's position side.

        Parameters
        ----------
        value : str
            ``"long"`` or ``"short"`` position label.

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized position label or the builder has been consumed.
        """
        ...

    def fixed_rate(self, value: Decimal | str | int) -> SnowballBuilder:
        """Set the contract's fixed rate.

        Parameters
        ----------
        value : Decimal | str | int
            Fixed rate component as a decimal annual rate (0.05 = 5%).

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def coupon_floor(self, value: Decimal | float | str | int) -> SnowballBuilder:
        """Set the contract's coupon floor.

        Parameters
        ----------
        value : Decimal | float | str | int
            Floor on each period coupon (typically ``Decimal("0")``).

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def coupon_cap(self, value: Decimal | float | str | int | None) -> SnowballBuilder:
        """Set the contract's coupon cap.

        Parameters
        ----------
        value : Decimal | float | str | int | None
            Optional cap on each period coupon.

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def notional(self, value: Money) -> SnowballBuilder:
        """Set the contract's notional.

        Parameters
        ----------
        value : Money
            Notional amount.

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def start_date(self, value: date | str) -> SnowballBuilder:
        """Set the contract's start date.

        Parameters
        ----------
        value : date | str
            Accrual start of the first coupon period; also the first in-advance fixing date.

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def payment_dates(self, value: list[date | str]) -> SnowballBuilder:
        """Set the contract's payment dates.

        Parameters
        ----------
        value : list[date | str]
            Coupon payment dates, one per period, strictly ascending and after start_date. Period i accrues from the previous payment date (or start_date) to payment_dates[i] and fixes in advance at its start.

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def forward_curve_id(self, value: str) -> SnowballBuilder:
        """Set the contract's forward curve id.

        Parameters
        ----------
        value : str
            Rates forward curve that projects the floating index (also the fixing-series key).

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def index_tenor(self, value: Tenor | str) -> SnowballBuilder:
        """Set the contract's index tenor.

        Parameters
        ----------
        value : Tenor | str
            Contractual tenor of the observed floating index (must match the forward curve tenor).

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def discount_curve_id(self, value: str) -> SnowballBuilder:
        """Set the contract's discount curve id.

        Parameters
        ----------
        value : str
            Discount curve ID.

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def day_count(self, value: DayCount | str) -> SnowballBuilder:
        """Set the contract's day count.

        Parameters
        ----------
        value : DayCount | str
            Day count convention.

        Returns
        -------
        SnowballBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> SnowballBuilder:
        """Set the snowball note grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        SnowballBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> SnowballBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        SnowballBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> SnowballBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        SnowballBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> SnowballBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        SnowballBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def periods(self, value: list[RateNotePeriod] | None) -> SnowballBuilder:
        """Set the explicit per-period schedule for the snowball note.

        Parameters
        ----------
        value : list[RateNotePeriod] | None
            Sequence of serialized ``RateNotePeriod`` mappings specifying
            accrual, fixing, payment dates, and dispositions, or ``None`` to
            derive periods from ``start_date`` and ``payment_dates``.

        Returns
        -------
        SnowballBuilder
            The same builder carrying the updated per-period schedule.

        Raises
        ------
        ValueError
            If ``value`` cannot be decoded as ``list[RateNotePeriod]`` or the
            builder has been consumed.
        """
        ...

    def seasoned_state(self, value: SnowballState | None) -> SnowballBuilder:
        """Set the authorized historical seasoned state.

        Parameters
        ----------
        value : SnowballState | None
            Serialized ``SnowballState`` fixing prefix or validated coupon
            snapshot for seasoned notes, or ``None`` to clear it.

        Returns
        -------
        SnowballBuilder
            The same builder carrying the updated seasoned state.

        Raises
        ------
        ValueError
            If ``value`` cannot be decoded as ``SnowballState`` or the builder
            has been consumed.
        """
        ...

    def principal_status(self, value: PaymentDisposition | None) -> SnowballBuilder:
        """Set the recorded settlement disposition of maturity principal.

        Parameters
        ----------
        value : PaymentDisposition | None
            ``"pending"`` when maturity principal is due and unpaid,
            ``"discharged"`` once settled, or ``None`` to clear it.

        Returns
        -------
        SnowballBuilder
            The same builder carrying the updated principal payment disposition.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized disposition label or the builder
            has been consumed.
        """
        ...
