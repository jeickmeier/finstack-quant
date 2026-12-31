"""Typed autocallable note and its builder."""

from __future__ import annotations

from datetime import date
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates import DayCount
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    AutocallRow,
    FinalPayoffType,
    InstrumentPricingOverrides,
    ScenarioPricingOverrides,
)

class Autocallable(_FactoryOnly):
    """Structured note with observed call levels and contractual early redemption.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Autocallable
    >>> isinstance(Autocallable.example(), Autocallable)
    True
    """

    @staticmethod
    def builder() -> AutocallableBuilder:
        """Start authoring an autocallable note.

        Returns
        -------
        AutocallableBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Autocallable
        >>> _ = Autocallable.builder().id("example-autocallable")
        """
        ...

    def to_builder(self) -> AutocallableBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        AutocallableBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> Autocallable:
        """Construct the built-in autocallable note example.

        Returns
        -------
        Autocallable
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Autocallable
        >>> Autocallable.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> Autocallable:
        """
        Deserialize a validated Autocallable from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"autocallable"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        Autocallable
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Autocallable
        >>> future = Autocallable.example()
        >>> Autocallable.from_json(future.to_json()).id == future.id != ""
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
            and :meth:`Autocallable.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this autocallable note as a plain Python ``dict``.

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
    def underlying_ticker(self) -> str:
        """Read the contract's underlying ticker.

        Returns
        -------
        str
            Underlying asset ticker symbol

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def observations(self) -> list[AutocallRow]:
        """Read fixing and payment terms in contractual order.

        Returns
        -------
        list[AutocallRow]
            ISO dates, optional decimal call ratio, optional coupon pair of threshold and signed fraction, and coupon payment evidence.

        Raises
        ------
        ValueError
            If the terms cannot be represented in Python.
        """
        ...

    @property
    def strike_setting_date(self) -> date | None:
        """Read the contractual strike-setting date.

        Returns
        -------
        date | None
            Date before every fixing or None for an already fixed level.

        Raises
        ------
        ValueError
            If the date cannot be represented in Python.
        """
        ...

    @property
    def expiry(self) -> date:
        """Read the contract's expiry.

        Returns
        -------
        date
            Explicit terminal expiry date for the structure.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def memory_coupons(self) -> bool:
        """Read the contract's memory coupons.

        Returns
        -------
        bool
            Memory ("Phoenix") coupon feature. When enabled, a coupon whose coupon barrier is missed accrues until a later observation meets its coupon barrier. The current and all accrued coupons are then paid on that observation's payment date. Coupon eligibility remains independent of autocall eligibility.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def final_payoff_type(self) -> dict[str, object] | str:
        """Read the contract's final payoff type.

        Returns
        -------
        dict[str, object] | str
            Capital protection or participation with a performance cap, or a knock-in put with a decimal barrier. Thresholds use their exact shortest decimal representation, so 0.7 on a 100 reference includes a touch at 70.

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
            Notional amount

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
            Day count convention for interest calculations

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
            Discount curve ID for present value calculations

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def spot_id(self) -> str:
        """Read the contract's spot id.

        Returns
        -------
        str
            Spot price identifier for underlying asset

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
            Volatility surface ID for option pricing

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def div_yield_id(self) -> str | None:
        """Read the contract's div yield id.

        Returns
        -------
        str | None
            Optional dividend-yield scalar ID. Some(id): lookup MUST succeed (a missing or non-unitless scalar returns an error). None: no implicit default; treated as zero continuous dividend yield. Set explicitly for index underlyings.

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
            Positive contractual reference level. Omit only on the explicit strike-setting date to use that day's spot.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def past_fixings(self) -> list[tuple[date, float]]:
        """Read the contract's past fixings.

        Returns
        -------
        list[tuple[date, float]]
            Observed underlying fixings for seasoned trades (date, level pairs). For a mid-life autocallable, each observation on or before valuation through the first call requires a matching fixing; pricing errors otherwise. Past fixings are evaluated deterministically (autocall, missed memory coupons, discrete knock-in monitoring) and only the remaining future observation dates are simulated.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def principal_status(self) -> str | None:
        """Read settlement evidence for the called or maturity principal.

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

class AutocallableBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Autocallable
    >>> builder = Autocallable.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> Autocallable:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        Autocallable
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> AutocallableBuilder:
        """Set the autocallable note identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        AutocallableBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def underlying_ticker(self, value: str) -> AutocallableBuilder:
        """Set the contract's underlying ticker.

        Parameters
        ----------
        value : str
            Underlying asset ticker symbol

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def observations(self, value: list[AutocallRow]) -> AutocallableBuilder:
        """Set the full fixing and payment schedule in contractual order.

        Parameters
        ----------
        value : list[AutocallRow]
            Rows with ISO dates, optional decimal call ratio, optional coupon pair of threshold and signed fraction, and coupon settlement evidence.

        Returns
        -------
        AutocallableBuilder
            Active builder with the supplied observations.

        Raises
        ------
        ValueError
            If rows cannot be decoded or the builder has been consumed.
        """
        ...

    def strike_setting_date(self, value: date | str | None) -> AutocallableBuilder:
        """Set the contractual inception fixing date.

        Parameters
        ----------
        value : date | str | None
            Date or ISO date before every fixing. Only an already fixed level permits None.

        Returns
        -------
        AutocallableBuilder
            Active builder with the inception fixing date.

        Raises
        ------
        ValueError
            If the date is invalid or the builder has been consumed.
        """
        ...

    def expiry(self, value: date | str) -> AutocallableBuilder:
        """Set the contract's expiry.

        Parameters
        ----------
        value : date | str
            Explicit terminal expiry date for the structure.

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def memory_coupons(self, value: bool) -> AutocallableBuilder:
        """Set the contract's memory coupons.

        Parameters
        ----------
        value : bool
            Memory ("Phoenix") coupon feature. When enabled, a coupon whose coupon barrier is missed accrues until a later observation meets its coupon barrier. The current and all accrued coupons are then paid on that observation's payment date. Coupon eligibility remains independent of autocall eligibility.

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def final_payoff_type(self, value: FinalPayoffType) -> AutocallableBuilder:
        """Set the contract's final payoff type.

        Parameters
        ----------
        value : FinalPayoffType
            Capital protection or participation with a performance cap, or a knock-in put with a decimal barrier. Thresholds use their exact shortest decimal representation, so 0.7 on a 100 reference includes a touch at 70.

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def notional(self, value: Money) -> AutocallableBuilder:
        """Set the contract's notional.

        Parameters
        ----------
        value : Money
            Notional amount

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def day_count(self, value: DayCount | str) -> AutocallableBuilder:
        """Set the contract's day count.

        Parameters
        ----------
        value : DayCount | str
            Day count convention for interest calculations

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def discount_curve_id(self, value: str) -> AutocallableBuilder:
        """Set the contract's discount curve id.

        Parameters
        ----------
        value : str
            Discount curve ID for present value calculations

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def spot_id(self, value: str) -> AutocallableBuilder:
        """Set the contract's spot id.

        Parameters
        ----------
        value : str
            Spot price identifier for underlying asset

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def vol_surface_id(self, value: str) -> AutocallableBuilder:
        """Set the contract's vol surface id.

        Parameters
        ----------
        value : str
            Volatility surface ID for option pricing

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def div_yield_id(self, value: str | None) -> AutocallableBuilder:
        """Set the contract's div yield id.

        Parameters
        ----------
        value : str | None
            Optional dividend-yield scalar ID. Some(id): lookup MUST succeed (a missing or non-unitless scalar returns an error). None: no implicit default; treated as zero continuous dividend yield. Set explicitly for index underlyings.

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def initial_level(self, value: float | None) -> AutocallableBuilder:
        """Set the contract's initial level.

        Parameters
        ----------
        value : float | None
            Positive contractual reference level. Omit only on the explicit strike-setting date to use that day's spot.

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def past_fixings(self, value: list[tuple[date | str, float]]) -> AutocallableBuilder:
        """Set the contract's past fixings.

        Parameters
        ----------
        value : list[tuple[date | str, float]]
            Observed underlying fixings for seasoned trades (date, level pairs). For a mid-life autocallable, each observation on or before valuation through the first call requires a matching fixing; pricing errors otherwise. Past fixings are evaluated deterministically (autocall, missed memory coupons, discrete knock-in monitoring) and only the remaining future observation dates are simulated.

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def principal_status(self, value: str | None) -> AutocallableBuilder:
        """Set settlement evidence for the called or maturity principal.

        Parameters
        ----------
        value : str | None
            Use pending for money owed today or discharged for a settled claim. Omit only before the due date.

        Returns
        -------
        AutocallableBuilder
            Active builder carrying the settlement evidence.

        Raises
        ------
        ValueError
            If a status is unknown or the builder has already been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> AutocallableBuilder:
        """Set the autocallable note grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        AutocallableBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> AutocallableBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        AutocallableBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> AutocallableBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        AutocallableBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> AutocallableBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        AutocallableBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
