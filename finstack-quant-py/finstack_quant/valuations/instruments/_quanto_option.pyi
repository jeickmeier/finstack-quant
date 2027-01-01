"""Typed quanto option and its builder."""

from __future__ import annotations

from datetime import date
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates import DayCount
from finstack_quant.core.money import Money
from finstack_quant.core.currency import Currency
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    FxSpotBasis,
    InstrumentPricingOverrides,
    OptionType,
    PaymentDisposition,
    ScenarioPricingOverrides,
)

class QuantoOption(_FactoryOnly):
    """Option on a foreign underlier with a contractual payout conversion into the settlement currency.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import QuantoOption
    >>> isinstance(QuantoOption.example(), QuantoOption)
    True
    """

    @staticmethod
    def builder() -> QuantoOptionBuilder:
        """Start authoring a quanto option.

        Returns
        -------
        QuantoOptionBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import QuantoOption
        >>> _ = QuantoOption.builder().id("example-quanto-option")
        """
        ...

    def to_builder(self) -> QuantoOptionBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        QuantoOptionBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> QuantoOption:
        """Construct the built-in quanto option example.

        Returns
        -------
        QuantoOption
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import QuantoOption
        >>> QuantoOption.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> QuantoOption:
        """
        Deserialize a validated QuantoOption from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"quanto_option"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        QuantoOption
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import QuantoOption
        >>> contract = QuantoOption.example()
        >>> QuantoOption.from_json(contract.to_json()).id == contract.id != ""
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
            and :meth:`QuantoOption.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this quanto option as a plain Python ``dict``.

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
            Underlying equity ticker symbol

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def strike(self) -> float:
        """Read the contract's strike.

        Returns
        -------
        float
            Per-unit strike of the equity underlying, in base_currency price units.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def option_type(self) -> object:
        """Read the contract's option type.

        Returns
        -------
        object
            Option type (call or put)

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
            Option expiry date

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
            Strike-equivalent domestic reference notional. When quantity and payoff_fx_rate are supplied, this must equal quantity * payoff_fx_rate * strike.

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
            Number of underlying units covered by the option payoff. Quanto pricing is performed per unit of the underlying in the base currency. This quantity converts the per-unit price into contract-level exposure.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payoff_fx_rate(self) -> float:
        """Read the contract's payoff fx rate.

        Returns
        -------
        float
            Fixed payoff FX conversion rate from base-currency payoff into quote currency. Example: for a JPY-underlying option settled in USD at a fixed 140 JPY/USD conversion, payoff_fx_rate is 1.0 / 140.0 USD per JPY.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def base_currency(self) -> str:
        """Read the contract's base currency.

        Returns
        -------
        str
            Base currency (equity denomination)

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def quote_currency(self) -> str:
        """Read the contract's quote currency.

        Returns
        -------
        str
            Quote currency (payment/settlement currency)

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def correlation(self) -> object:
        """Read the contract's correlation.

        Returns
        -------
        object
            Correlation between equity price and FX rate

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
            Day count convention (defaults to ACT/365F).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def domestic_discount_curve_id(self) -> str:
        """Read the contract's domestic discount curve id.

        Returns
        -------
        str
            Discount curve ID (domestic currency)

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def foreign_discount_curve_id(self) -> str:
        """Read the contract's foreign discount curve id.

        Returns
        -------
        str
            Discount curve ID (foreign currency)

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
            Equity spot price identifier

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
            Equity volatility surface ID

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
            Optional dividend-yield scalar ID

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def fx_spot_id(self) -> str | None:
        """Read the contract's fx spot id.

        Returns
        -------
        str | None
            Optional FX rate identifier. The referenced scalar must be quoted as **quote currency per unit of base currency** (e.g. for base JPY / quote USD, USD-per-JPY ≈ 0.0071, conventionally named JPYUSD). The pricer compounds it with exp((r_quote − r_base)·t) to obtain the ATM forward for the FX vol lookup, so an inverted quote (JPY-per-USD) silently mislocates the smile. validate() rejects ids whose embedded pair name contradicts this direction.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def fx_vol_surface_id(self) -> str | None:
        """Read the contract's fx vol surface id.

        Returns
        -------
        str | None
            Optional FX volatility surface ID. Must be calibrated in the same **quote-per-base** direction as fx_spot_id so absolute-strike lookups at the CIRP forward land on the correct smile. validate() rejects ids whose embedded pair name contradicts this direction.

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
    def spot_basis(self) -> dict[str, object]:
        """Read the contract's FX spot quoting basis.

        Returns
        -------
        dict[str, object]
            Serialized ``FxSpotBasis`` describing the spot quote convention.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payment_date(self) -> date:
        """Read the contract's cash settlement payment date.

        Returns
        -------
        date
            Contractual settlement date for option payout or premium cashflows.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def fx_value_date(self) -> date | None:
        """Read the optional FX forward value date for FX volatility lookup.

        Returns
        -------
        date | None
            Explicit FX forward value date used for FX vol lookup, or ``None``
            when derived from option expiry.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def observed_fixing(self) -> float | None:
        """Read the authorized underlying expiry fixing level.

        Returns
        -------
        float | None
            Authorized underlying fixing in ``base_currency`` establishing
            post-expiry entitlement, or ``None`` prior to fixing.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payment_status(self) -> str | None:
        """Read the explicit settlement disposition on and after ``payment_date``.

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

class QuantoOptionBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import QuantoOption
    >>> builder = QuantoOption.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> QuantoOption:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        QuantoOption
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> QuantoOptionBuilder:
        """Set the quanto option identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        QuantoOptionBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def underlying_ticker(self, value: str) -> QuantoOptionBuilder:
        """Set the contract's underlying ticker.

        Parameters
        ----------
        value : str
            Underlying equity ticker symbol

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def strike(self, value: float) -> QuantoOptionBuilder:
        """Set the contract's strike.

        Parameters
        ----------
        value : float
            Per-unit strike of the equity underlying, in base_currency price units.

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def option_type(self, value: OptionType) -> QuantoOptionBuilder:
        """Set the contract's option type.

        Parameters
        ----------
        value : OptionType
            Option type (call or put)

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def expiry(self, value: date | str) -> QuantoOptionBuilder:
        """Set the contract's expiry.

        Parameters
        ----------
        value : date | str
            Option expiry date

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def notional(self, value: Money) -> QuantoOptionBuilder:
        """Set the contract's notional.

        Parameters
        ----------
        value : Money
            Strike-equivalent domestic reference notional. When quantity and payoff_fx_rate are supplied, this must equal quantity * payoff_fx_rate * strike.

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def quantity(self, value: float) -> QuantoOptionBuilder:
        """Set the contract's quantity.

        Parameters
        ----------
        value : float
            Number of underlying units covered by the option payoff. Quanto pricing is performed per unit of the underlying in the base currency. This quantity converts the per-unit price into contract-level exposure.

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def payoff_fx_rate(self, value: float) -> QuantoOptionBuilder:
        """Set the contract's payoff fx rate.

        Parameters
        ----------
        value : float
            Fixed payoff FX conversion rate from base-currency payoff into quote currency. Example: for a JPY-underlying option settled in USD at a fixed 140 JPY/USD conversion, payoff_fx_rate is 1.0 / 140.0 USD per JPY.

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def base_currency(self, value: Currency | str) -> QuantoOptionBuilder:
        """Set the contract's base currency.

        Parameters
        ----------
        value : Currency | str
            Base currency (equity denomination)

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def quote_currency(self, value: Currency | str) -> QuantoOptionBuilder:
        """Set the contract's quote currency.

        Parameters
        ----------
        value : Currency | str
            Quote currency (payment/settlement currency)

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def correlation(self, value: float) -> QuantoOptionBuilder:
        """Set the contract's correlation.

        Parameters
        ----------
        value : float
            Correlation between equity price and FX rate

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def day_count(self, value: DayCount | str) -> QuantoOptionBuilder:
        """Set the contract's day count.

        Parameters
        ----------
        value : DayCount | str
            Day count convention (defaults to ACT/365F).

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def domestic_discount_curve_id(self, value: str) -> QuantoOptionBuilder:
        """Set the contract's domestic discount curve id.

        Parameters
        ----------
        value : str
            Discount curve ID (domestic currency)

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def foreign_discount_curve_id(self, value: str) -> QuantoOptionBuilder:
        """Set the contract's foreign discount curve id.

        Parameters
        ----------
        value : str
            Discount curve ID (foreign currency)

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def spot_id(self, value: str) -> QuantoOptionBuilder:
        """Set the contract's spot id.

        Parameters
        ----------
        value : str
            Equity spot price identifier

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def vol_surface_id(self, value: str) -> QuantoOptionBuilder:
        """Set the contract's vol surface id.

        Parameters
        ----------
        value : str
            Equity volatility surface ID

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def div_yield_id(self, value: str | None) -> QuantoOptionBuilder:
        """Set the contract's div yield id.

        Parameters
        ----------
        value : str | None
            Optional dividend-yield scalar ID

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def fx_spot_id(self, value: str | None) -> QuantoOptionBuilder:
        """Set the contract's fx spot id.

        Parameters
        ----------
        value : str | None
            Optional FX rate identifier. The referenced scalar must be quoted as **quote currency per unit of base currency** (e.g. for base JPY / quote USD, USD-per-JPY ≈ 0.0071, conventionally named JPYUSD). The pricer compounds it with exp((r_quote − r_base)·t) to obtain the ATM forward for the FX vol lookup, so an inverted quote (JPY-per-USD) silently mislocates the smile. validate() rejects ids whose embedded pair name contradicts this direction.

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def fx_vol_surface_id(self, value: str | None) -> QuantoOptionBuilder:
        """Set the contract's fx vol surface id.

        Parameters
        ----------
        value : str | None
            Optional FX volatility surface ID. Must be calibrated in the same **quote-per-base** direction as fx_spot_id so absolute-strike lookups at the CIRP forward land on the correct smile. validate() rejects ids whose embedded pair name contradicts this direction.

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> QuantoOptionBuilder:
        """Set the quanto option grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        QuantoOptionBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> QuantoOptionBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        QuantoOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> QuantoOptionBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        QuantoOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> QuantoOptionBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        QuantoOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def position(self, value: str) -> QuantoOptionBuilder:
        """Set the contract's holder position direction.

        Parameters
        ----------
        value : str
            Holder side (``"long"`` or ``"short"``).

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be parsed or the builder has been consumed.
        """
        ...

    def spot_basis(self, value: FxSpotBasis) -> QuantoOptionBuilder:
        """Set the contract's FX spot quoting basis.

        Parameters
        ----------
        value : FxSpotBasis
            Serialized ``FxSpotBasis`` specifying the spot quote convention.

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        """
        ...

    def payment_date(self, value: date | str) -> QuantoOptionBuilder:
        """Set the contract's cash settlement payment date.

        Parameters
        ----------
        value : date | str
            Contractual settlement date (``datetime.date`` or ISO-8601 string).

        Returns
        -------
        QuantoOptionBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the date cannot be parsed or the builder has been consumed.
        """
        ...

    def fx_value_date(self, value: date | str | None) -> QuantoOptionBuilder:
        """Set the optional FX forward value date for FX volatility lookup.

        Parameters
        ----------
        value : date | str | None
            Explicit FX forward value date (``datetime.date`` or ISO-8601
            ``"YYYY-MM-DD"`` string), or ``None`` to clear it.

        Returns
        -------
        QuantoOptionBuilder
            The same builder carrying the updated FX value date.

        Raises
        ------
        ValueError
            If ``value`` is not a valid date or the builder has been consumed.
        TypeError
            If ``value`` is not a date-like object, string, or ``None``.
        """
        ...

    def observed_fixing(self, value: float | None) -> QuantoOptionBuilder:
        """Set the authorized underlying expiry fixing level.

        Parameters
        ----------
        value : float | None
            Authorized underlying fixing in ``base_currency`` establishing
            post-expiry entitlement, or ``None`` to clear it.

        Returns
        -------
        QuantoOptionBuilder
            The same builder carrying the updated expiry fixing.

        Raises
        ------
        ValueError
            If the builder has already been consumed.
        """
        ...

    def payment_status(self, value: PaymentDisposition | None) -> QuantoOptionBuilder:
        """Set the explicit settlement disposition on and after ``payment_date``.

        Parameters
        ----------
        value : PaymentDisposition | None
            ``"pending"`` when payment is due and unpaid, ``"discharged"`` once
            settled, or ``None`` to clear it.

        Returns
        -------
        QuantoOptionBuilder
            The same builder carrying the updated payment disposition.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized disposition label or the builder
            has been consumed.
        """
        ...
