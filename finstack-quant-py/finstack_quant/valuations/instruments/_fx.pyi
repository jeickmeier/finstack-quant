"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/fx.rs``."""

from __future__ import annotations
from finstack_quant._factory_only import _FactoryOnly

import datetime
from typing import Any, Literal
import pandas as pd
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import FxPairConvention, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.models import IvControls
from finstack_quant._wire.valuations import (
    FxDeltaConvention,
    FxForwardTradeDateParams,
    FxOptionDelivery,
    FxOptionParams,
    FxOptionPremium,
    FxSpotBasis,
    InstrumentPricingOverrides,
    PaymentDisposition,
    ScenarioPricingOverrides,
)

class FxForward(_FactoryOnly):
    """
    Outright FX forward on a currency pair (typed wrapper for the canonical
    Rust ``FxForward``). The notional is denominated in ``base_currency``; PV
    is reported in ``quote_currency`` via covered interest parity. A missing
    ``contract_rate`` values the forward at-market (zero PV at inception).

    Construct via :meth:`FxForward.builder`, :meth:`FxForward.from_trade_date`
    (spot-lag and tenor roll from a trade date), :meth:`FxForward.example` or
    :meth:`FxForward.from_json`; fix the rate with
    :meth:`FxForward.with_forward_points` / :meth:`FxForward.with_forward_pips`.
    Every public Rust field is readable as a property; price it with
    :func:`price_instrument`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import FxForward
    >>> fwd = FxForward.example()
    >>> (str(fwd.base_currency), str(fwd.quote_currency), fwd.contract_rate)
    ('EUR', 'USD', 1.12)
    """

    @property
    def spot_basis(self) -> dict[str, Any]:
        """Cash spot or an outright with a fixed spot value date.

        Returns
        -------
        dict[str, Any]
            ``{"type": "cash"}`` or ``{"type": "value_date", "date": "YYYY-MM-DD"}``.

        This property does not raise.
        """
        ...

    @staticmethod
    def builder() -> FxForwardBuilder:
        """
        Create a fluent builder (mirrors Rust ``FxForward::builder()``).

        Returns
        -------
        FxForwardBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxForward
        >>> builder = FxForward.builder()
        >>> builder.id("EXAMPLE") is builder
        True
        """
        ...

    def to_builder(self) -> FxForwardBuilder:
        """Copy this FX forward into an independent editable builder.

        Returns
        -------
        FxForwardBuilder
            Builder seeded with the currencies, contract rate, settlement terms and pricing overrides.

        Notes
        -----
        This method does not raise or change the original instrument.
        """
        ...
    @staticmethod
    def from_json(json: str) -> FxForward:
        """
        Deserialize a validated FxForward from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"fx_forward"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        FxForward
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxForward
        >>> FxForward.from_json(FxForward.example().to_json()).id
        'EURUSD-FWD-6M'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`FxForward.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the instrument spec as a plain Python ``dict``.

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
            Registered model key such as ``"hazard_rate"`` or ``"black76"``.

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
    @staticmethod
    def example() -> FxForward:
        """
        Canonical 6-month EUR/USD forward, EUR 1,000,000 at 1.12 (mirrors Rust
        ``FxForward::example``): curves ``USD-OIS`` / ``EUR-OIS``, maturity
        2025-06-15.

        Returns
        -------
        FxForward
            The example forward.

        Raises
        ------
        ValueError
            If the canonical example fails validation (never for a released build).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxForward
        >>> FxForward.example().maturity
        datetime.date(2025, 6, 15)
        """
        ...
    @staticmethod
    def from_trade_date(params: FxForwardTradeDateParams) -> FxForward:
        """
        Build a forward from a trade date and an FX tenor (mirrors Rust
        ``FxForward::from_trade_date``): spot is ``trade_date`` plus
        ``settlement_days`` business days on the joint base/quote calendar,
        then the maturity is ``tenor`` after spot on that calendar with
        ``business_day_convention`` and optional business-EOM preservation.
        Every convention is explicit; nothing is inferred from the currencies.

        Parameters
        ----------
        params : FxForwardTradeDateParams
            ``FxForwardTradeDateParams`` as a dict. Required keys:

            - ``id`` (str): unique instrument identifier.
            - ``base_currency`` / ``quote_currency`` (Currency | str): base
              (foreign, notional) and quote (domestic, PV) ISO-4217 codes.
            - ``trade_date`` (datetime.date | str): ISO 8601 trade date.
            - ``tenor`` (Tenor | dict): a ``Tenor`` (``Tenor.parse("3M")``) or its wire dict
              ``{"count": 3, "unit": "months"}``: tenor from spot.
            - ``notional`` (Money | dict): notional in ``base_currency``, a
              ``Money`` or its wire dict ``{"amount": "1000000", "currency": "USD"}``.
            - ``domestic_discount_curve_id`` / ``foreign_discount_curve_id``
              (str): quote- and base-currency discount curves.
            - ``base_calendar_id`` / ``quote_calendar_id`` (str): holiday
              calendars; their joint calendar counts the spot lag and rolls the
              maturity. A composite id such as ``"target2+usny"`` adds a
              required USD gate.
            - ``settlement_days`` (int): spot lag in business days, as the
              trade's convention states it.
            - ``business_day_convention`` (str): serde name of the maturity roll
              (``"modified_following"``, ``"following"``, ...).
            - ``preserve_business_eom`` (bool): keep a business month-end spot
              on the business month-end of the maturity month (month and year
              tenors only).

        Returns
        -------
        FxForward
            Validated at-market forward (no ``contract_rate``).

        Raises
        ------
        ValueError
            If ``params`` has a missing, unknown or malformed key, the
            currencies coincide, the tenor/date is invalid, a computed spot or
            maturity is not a business day after spot, business-EOM
            preservation is requested with a day or week tenor, or the
            notional currency differs from ``base_currency``.
        KeyError
            If a calendar identifier is unknown.

        Examples
        --------
        >>> from finstack_quant.core.dates import Tenor
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import FxForward
        >>> fwd = FxForward.from_trade_date({
        ...     "id": "EURUSD-3M",
        ...     "base_currency": "EUR",
        ...     "quote_currency": "USD",
        ...     "trade_date": "2025-01-15",
        ...     "tenor": Tenor.parse("3M"),
        ...     "notional": Money(1_000_000.0, "EUR"),
        ...     "contract_rate": 1.12,
        ...     "domestic_discount_curve_id": "USD-OIS",
        ...     "foreign_discount_curve_id": "EUR-OIS",
        ...     "base_calendar_id": "target2",
        ...     "quote_calendar_id": "usny",
        ...     "settlement_days": 2,
        ...     "business_day_convention": "modified_following",
        ...     "preserve_business_eom": False,
        ... })
        >>> fwd.contract_rate
        1.12
        """
        ...
    def with_forward_points(self, spot_rate: float, forward_points: float) -> FxForward:
        """
        Return a copy whose contract rate is ``spot_rate + forward_points``
        (mirrors Rust ``FxForward::with_forward_points``). Forward points are in
        rate units (``0.0025`` for 25 pips on EUR/USD).

        Parameters
        ----------
        spot_rate : float
            Spot rate, quote currency per unit of base currency; must be positive.
        forward_points : float
            Forward points in rate units, added to ``spot_rate``.

        Returns
        -------
        FxForward
            New forward with ``contract_rate`` set.

        Raises
        ------
        ValueError
            If ``spot_rate`` is not positive/finite, or the resulting contract
            rate is not positive.
        """
        ...
    def with_forward_pips(self, spot_rate: float, pips: float, convention: FxPairConvention) -> FxForward:
        """
        Return a copy whose contract rate is ``spot_rate + pips * pip_size``
        (mirrors Rust ``FxForward::with_forward_pips``); the pip size comes from
        the explicit ``convention``, which must name this forward's ordered pair.

        Parameters
        ----------
        spot_rate : float
            Spot rate, quote currency per unit of base currency; must be positive.
        pips : float
            Forward points quoted in pips.
        convention : FxPairConvention
            Quote metadata of this forward's base/quote order, carrying the
            pip size.

        Returns
        -------
        FxForward
            New forward with ``contract_rate`` set.

        Raises
        ------
        ValueError
            If ``convention`` names another pair or order, ``pips`` or
            ``spot_rate`` is not finite, or the resulting contract rate is not
            positive.
        """
        ...
    def market_forward_rate(
        self, market: MarketContext, as_of: datetime.date | datetime.datetime | pd.Timestamp | str
    ) -> float:
        """
        Covered-interest-parity forward rate implied by the market (mirrors Rust
        ``FxForward::market_forward_rate``): ``F = S * DF_foreign(T) / DF_domestic(T)``.

        Parameters
        ----------
        market : MarketContext
            Market carrying both discount curves and the FX matrix (or an
            explicit ``quoted_spot`` on the instrument).
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date.

        Returns
        -------
        float
            Forward rate, quote currency per unit of base currency.

        Raises
        ------
        KeyError
            If a discount curve or the FX spot is missing from ``market``.
        ValueError
            If ``as_of`` is invalid.
        """
        ...
    @property
    def base_currency(self) -> str:
        """
        Base (foreign) currency; the notional currency.

        Returns
        -------
        str
            ISO-4217 code of the base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def quote_currency(self) -> str:
        """
        Quote (domestic) currency; the PV currency.

        Returns
        -------
        str
            ISO-4217 code of the quote currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def maturity(self) -> datetime.date:
        """
        Maturity / settlement date.

        Returns
        -------
        datetime.date
            The maturity date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def notional(self) -> Money:
        """
        Notional amount in the base currency.

        Returns
        -------
        Money
            Currency-tagged notional.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def contract_rate(self) -> float:
        """
        Contract forward rate (quote per base).

        Returns
        -------
        float
            The fixed contractual forward exchange rate.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def quote_amount(self) -> Money | None:
        """
        Explicitly rounded booked quote-currency leg magnitude, when specified.

        Returns
        -------
        Money | None
            Positive booked amount in ``quote_currency``, or ``None`` when the
            quote leg is materialized from ``notional * contract_rate``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def domestic_discount_curve_id(self) -> str:
        """
        Domestic (quote-currency) discount curve identifier.

        Returns
        -------
        str
            The curve id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def foreign_discount_curve_id(self) -> str:
        """
        Foreign (base-currency) discount curve identifier.

        Returns
        -------
        str
            The curve id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def quoted_spot(self) -> float | None:
        """
        Explicit spot override (quote per base).

        Returns
        -------
        float | None
            The override, or ``None`` to use the FX matrix.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def base_calendar_id(self) -> str | None:
        """
        Base-currency holiday calendar identifier.

        Returns
        -------
        str | None
            The calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def quote_calendar_id(self) -> str | None:
        """
        Quote-currency holiday calendar identifier.

        Returns
        -------
        str | None
            The calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def position(self) -> Literal["long", "short"]:
        """
        Holder position direction on the base currency.

        Returns
        -------
        Literal["long", "short"]
            ``"long"`` (receive base / pay quote) or ``"short"`` (pay base / receive quote).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def payment_status(self) -> str | None:
        """
        Settlement disposition on or after maturity.

        Returns
        -------
        str | None
            ``"pending"`` when settlement is due and unpaid, ``"discharged"``
            once settled, or ``None`` prior to maturity.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expiry(self) -> datetime.date | None:
        """
        Expiry as seen by the pricer.

        Returns
        -------
        datetime.date | None
            ``None``: FX forwards carry no option expiry.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def __repr__(self) -> str:
        """The instrument identifier and a short summary of its fields.

        Returns
        -------
        str
            The type name, instrument identifier, and a bounded summary of its canonical wire fields.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical instrument JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored instrument fails.
        """
        ...

class FxForwardBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`FxForward`; wraps the Rust ``FinancialBuilder``
    output one setter for one setter.

    Builders are consumed by ``build()``; create a new builder per
    instrument. Required fields: ``id``, ``base_currency``,
    ``quote_currency``, ``maturity``, ``notional``, ``spot_basis``,
    ``domestic_discount_curve_id``, ``foreign_discount_curve_id``.

    Examples
    --------
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import FxForward
    >>> fwd = (
    ...     FxForward
    ...     .builder()
    ...     .spot_basis({"type": "cash"})
    ...     .id("EURUSD-FWD")
    ...     .base_currency("EUR")
    ...     .quote_currency(Currency("USD"))
    ...     .maturity("2025-06-15")
    ...     .notional(Money(1_000_000.0, Currency("EUR")))
    ...     .contract_rate(1.12)
    ...     .domestic_discount_curve_id("USD-OIS")
    ...     .foreign_discount_curve_id("EUR-OIS")
    ...     .build()
    ... )
    >>> fwd.contract_rate
    1.12
    """

    def spot_basis(self, value: FxSpotBasis) -> FxForwardBuilder:
        """Set the spot basis election.

        Parameters
        ----------
        value : FxSpotBasis
            Wire dict containing ``{"type": "cash"}`` or ``{"type": "value_date", "date": "YYYY-MM-DD"}``.

        Returns
        -------
        FxForwardBuilder
            This builder for continued configuration.

        Raises
        ------
        ValueError
            If the election is malformed or the builder has already been consumed.
        """
        ...

    def id(self, value: str) -> FxForwardBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Unique identifier for the FX forward.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def base_currency(self, value: Currency | str) -> FxForwardBuilder:
        """
        Set the base currency (foreign currency, numerator of the pair).

        Parameters
        ----------
        value : Currency | str
            Base (foreign) currency, as a ``Currency`` or ISO-4217 code.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a string code is not ISO-4217.
        """
        ...
    def quote_currency(self, value: Currency | str) -> FxForwardBuilder:
        """
        Set the quote currency (domestic currency, denominator of the pair).

        Parameters
        ----------
        value : Currency | str
            Quote (domestic) currency; also the PV currency.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a string code is not ISO-4217.
        """
        ...
    def maturity(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> FxForwardBuilder:
        """
        Set the maturity/settlement date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Maturity/settlement date (ISO 8601 strings accepted).

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def notional(self, value: Money) -> FxForwardBuilder:
        """
        Set the notional amount in base currency.

        Parameters
        ----------
        value : Money
            Notional amount, denominated in the base currency.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def contract_rate(self, value: float) -> FxForwardBuilder:
        """
        Set the contract forward rate (quote per base).

        Parameters
        ----------
        value : float
            Contract forward rate; when never set the forward is valued at-market (zero PV at inception).

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def quote_amount(self, value: Money | None) -> FxForwardBuilder:
        """
        Set the explicitly rounded booked quote-currency leg magnitude.

        Parameters
        ----------
        value : Money | None
            Strictly positive booked amount denominated in ``quote_currency``,
            or ``None`` to materialize the quote leg from ``notional * contract_rate``.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def domestic_discount_curve_id(self, value: str) -> FxForwardBuilder:
        """
        Set the domestic (quote currency) discount curve identifier.

        Parameters
        ----------
        value : str
            Domestic (quote currency) discount curve identifier.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def foreign_discount_curve_id(self, value: str) -> FxForwardBuilder:
        """
        Set the foreign (base currency) discount curve identifier.

        Parameters
        ----------
        value : str
            Foreign (base currency) discount curve identifier.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def quoted_spot(self, value: float) -> FxForwardBuilder:
        """
        Set an explicit spot rate override (quote per base).

        Parameters
        ----------
        value : float
            Spot FX rate; when never set the spot is sourced from the market's FX matrix.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def base_calendar_id(self, value: str) -> FxForwardBuilder:
        """
        Set the base currency calendar identifier for business day adjustment.

        Parameters
        ----------
        value : str
            Base currency holiday calendar identifier.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def quote_calendar_id(self, value: str) -> FxForwardBuilder:
        """
        Set the quote currency calendar identifier for business day adjustment.

        Parameters
        ----------
        value : str
            Quote currency holiday calendar identifier.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> FxForwardBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> FxForwardBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> FxForwardBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> FxForwardBuilder:
        """
        Set instrument attributes (tags and metadata).

        Parameters
        ----------
        value : Attributes | dict | None
            Attribute bag: an ``Attributes`` or its serde ``dict`` form
            (``{"tags": [...], "meta": {...}}``, as ``to_dict()`` returns it);
            ``None`` clears it.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is neither ``Attributes``, a ``dict`` nor ``None``.
        ValueError
            If the ``dict`` has a key other than ``tags`` / ``meta`` or a non-string tag or value.
        """
        ...
    def position(self, value: Literal["long", "short"]) -> FxForwardBuilder:
        """
        Set the holder position direction on the base currency.

        Parameters
        ----------
        value : Literal["long", "short"]
            ``"long"`` (receive base / pay quote) or ``"short"`` (pay base / receive quote).

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If ``value`` is not ``"long"`` or ``"short"``, or the builder
            was already consumed by ``build()``.
        """
        ...
    def payment_status(self, value: PaymentDisposition | None) -> FxForwardBuilder:
        """
        Set the settlement disposition on or after maturity.

        Parameters
        ----------
        value : PaymentDisposition | None
            ``"pending"`` when settlement is due and unpaid, ``"discharged"``
            once settled, or ``None`` to clear it prior to maturity.

        Returns
        -------
        FxForwardBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized disposition label or the builder
            was already consumed by ``build()``.
        """
        ...
    def __repr__(self) -> str:
        """Whether the builder has been consumed.

        Returns
        -------
        str
            ``FxForwardBuilder(consumed=False)`` before build and ``consumed=True`` after build.
        """
        ...
    def build(self) -> FxForward:
        """
        Build the validated FX forward.

        Runs only the Rust ``FxForwardBuilder::build`` validation (structural
        invariants); pricing-time checks run in :func:`price_instrument`.

        Returns
        -------
        FxForward
            The validated instrument.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names the builder and every missing field, e.g.
            ``FxForwardBuilder: missing required field 'id'``), or the instrument
            fails validation (``base_currency`` equals ``quote_currency``, notional not in the base currency).
        """
        ...

class FxOption(_FactoryOnly):
    """
    Vanilla FX option priced with Garman–Kohlhagen (typed wrapper for the
    canonical Rust ``FxOption``). ``strike`` is quoted as quote currency per
    unit of base currency; the notional is in ``base_currency``. The option
    carries its premium currency, which the premium-adjusted delta metrics
    use.

    Construct via :meth:`FxOption.builder`, :meth:`FxOption.european`,
    :meth:`FxOption.example` or :meth:`FxOption.from_json`. Every public Rust
    field is readable as a property. The ``implied_vol`` method mirrors the Rust accessor. Price it with :func:`price_instrument`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import FxOption
    >>> opt = FxOption.example()
    >>> (opt.option_type, opt.strike, opt.delta_convention["premium_currency"])
    ('call', 1.12, 'USD')
    """

    @property
    def delivery(self) -> dict[str, Any]:
        """Cash payoff at expiry or a physical exchange on a booked date.

        Returns
        -------
        dict[str, Any]
            ``{"type": "cash_at_expiry"}`` or ``{"type": "physical", "date": "YYYY-MM-DD", "position": "long", "exercised": None}``. The position can be ``"long"`` or ``"short"``. Use a bool for a confirmed expiry outcome.

        This property does not raise.
        """
        ...

    @property
    def spot_basis(self) -> dict[str, Any]:
        """Cash spot or an outright with a fixed spot value date.

        Returns
        -------
        dict[str, Any]
            ``{"type": "cash"}`` or ``{"type": "value_date", "date": "YYYY-MM-DD"}``.

        This property does not raise.
        """
        ...

    @staticmethod
    def builder() -> FxOptionBuilder:
        """
        Create a fluent builder (mirrors Rust ``FxOption::builder()``).

        Returns
        -------
        FxOptionBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxOption
        >>> builder = FxOption.builder()
        >>> builder.id("EXAMPLE") is builder
        True
        """
        ...

    def to_builder(self) -> FxOptionBuilder:
        """Copy this FX option into an independent editable builder.

        Returns
        -------
        FxOptionBuilder
            Builder seeded with the strike, delta convention, booked delivery and pricing overrides.

        Notes
        -----
        This method does not raise or change the original instrument.
        """
        ...
    @staticmethod
    def from_json(json: str) -> FxOption:
        """
        Deserialize a validated FxOption from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"fx_option"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        FxOption
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxOption
        >>> FxOption.from_json(FxOption.example().to_json()).id
        'FXOPT-EURUSD-CALL'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`FxOption.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the instrument spec as a plain Python ``dict``.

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
            Registered model key such as ``"hazard_rate"`` or ``"black76"``.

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
    @staticmethod
    def example() -> FxOption:
        """
        Canonical EUR/USD call, strike 1.12, EUR 1,000,000 (mirrors Rust
        ``FxOption::example``): forward-delta convention, premium in USD, curves
        ``USD-OIS`` / ``EUR-OIS``, surface ``EURUSD-VOL``.

        Returns
        -------
        FxOption
            The example option.

        Raises
        ------
        ValueError
            If the canonical example fails validation (never for a released build).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import FxOption
        >>> FxOption.example().vol_surface_id
        'EURUSD-VOL'
        """
        ...
    @staticmethod
    def european(params: FxOptionParams) -> FxOption:
        """
        Build a European FX option with ACT/365F model day count (mirrors Rust
        ``FxOption::european``). Both discount curves are taken from
        ``params`` exactly; none is inferred from a currency code.

        Parameters
        ----------
        params : FxOptionParams
            ``FxOptionParams`` as a dict. Every key is required:

            - ``id`` (str): unique instrument identifier.
            - ``base_currency`` / ``quote_currency`` (Currency | str): base
              (foreign, notional) and quote (domestic) ISO-4217 codes.
            - ``strike`` (float): quote currency per unit of base currency.
            - ``expiry`` (datetime.date | str): ISO 8601 date when the exercise outcome is determined.
            - ``notional`` (Money | dict): notional in ``base_currency``, a
              ``Money`` or its wire dict ``{"amount": "1000000", "currency": "USD"}``.
            - ``domestic_discount_curve_id`` (str): exact id of the quote-currency
              (domestic) discount curve.
            - ``foreign_discount_curve_id`` (str): exact id of the base-currency
              (foreign) discount curve.
            - ``vol_surface_id`` (str): FX volatility surface identifier.
            - ``option_type`` (str): ``"call"`` or ``"put"`` on the base currency.
            - ``spot_basis`` (dict): cash spot or outright with a booked spot value date.
            - ``delivery`` (dict): cash at expiry or physical exchange on a fixed date.
            - ``delta_convention`` (dict): ``{"premium_currency"}`` with
              ``premium_currency`` the base or quote code the premium is paid in.

        Returns
        -------
        FxOption
            The validated option.

        Raises
        ------
        ValueError
            If ``params`` has a missing, unknown or malformed key, the
            currencies coincide, the premium currency is neither leg, or the
            notional is not positive.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import FxOption
        >>> opt = FxOption.european({
        ...     "id": "EURUSD-CALL",
        ...     "base_currency": "EUR",
        ...     "quote_currency": "USD",
        ...     "strike": 1.12,
        ...     "expiry": "2025-06-15",
        ...     "notional": Money(1_000_000.0, "EUR"),
        ...     "domestic_discount_curve_id": "USD-OIS",
        ...     "foreign_discount_curve_id": "EUR-OIS",
        ...     "vol_surface_id": "EURUSD-VOL",
        ...     "option_type": "call",
        ...     "spot_basis": {"type": "cash"},
        ...     "delivery": {"type": "cash_at_expiry"},
        ...     "delta_convention": {"premium_currency": "USD"},
        ... })
        >>> (opt.domestic_discount_curve_id, opt.foreign_discount_curve_id)
        ('USD-OIS', 'EUR-OIS')
        """
        ...
    def implied_vol(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        target_price: float,
        controls: IvControls,
    ) -> float:
        """
        Implied volatility that reproduces ``target_price`` (mirrors Rust
        ``FxOption::implied_vol``, Garman–Kohlhagen inversion).

        Parameters
        ----------
        market : MarketContext
            Market carrying both discount curves and the FX spot.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date.
        target_price : float
            Observed option PV in quote currency (same scaling as the value
            :func:`price_instrument` returns).
        controls : dict[str, Any]
            Serialized ``IvControls`` solver controls (initial guess, tolerance,
            bounds, and iteration limit).

        Returns
        -------
        float
            Annualized lognormal volatility as a decimal (``0.10`` = 10%).

        Raises
        ------
        KeyError
            If a curve or the spot is missing from ``market``.
        ValueError
            If ``as_of`` or ``controls`` is invalid.
        RuntimeError
            If the root search does not converge (price outside no-arbitrage bounds).
        """
        ...

    @property
    def booked_premium(self) -> dict[str, Any] | None:
        """
        Booked option premium specification, when recorded on the contract.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``BookedOptionPremium`` mapping, or ``None`` when unset.

        Raises
        ------
        ValueError
            If the stored value cannot be serialized.
        """
        ...

    @property
    def base_currency(self) -> Currency:
        """
        Base (foreign) currency; the notional currency.

        Returns
        -------
        Currency
            The base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def quote_currency(self) -> Currency:
        """
        Quote (domestic) currency.

        Returns
        -------
        Currency
            The quote currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def strike(self) -> float:
        """
        Strike, quote currency per unit of base currency.

        Returns
        -------
        float
            The strike rate.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def option_type(self) -> str:
        """
        Option type on the base currency.

        Returns
        -------
        str
            ``"call"`` or ``"put"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def delta_convention(self) -> dict[str, str]:
        """
        Delta convention.

        Returns
        -------
        dict[str, str]
            ``{"premium_currency"}``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expiry(self) -> datetime.date:
        """
        Last date on which the option may be exercised.

        Returns
        -------
        datetime.date
            Unadjusted calendar expiry date. Time to expiry used in pricing
            is measured from the valuation date to this date under the
            pricing day-count convention.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def day_count(self) -> DayCount:
        """
        Day count for the time-to-expiry year fraction.

        Returns
        -------
        DayCount
            ``DayCount.ACT_365F`` unless set otherwise.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def notional(self) -> Money:
        """
        Notional amount in the base currency.

        Returns
        -------
        Money
            Currency-tagged notional.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def domestic_discount_curve_id(self) -> str:
        """
        Domestic (quote-currency) discount curve identifier.

        Returns
        -------
        str
            The curve id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def foreign_discount_curve_id(self) -> str:
        """
        Foreign (base-currency) discount curve identifier.

        Returns
        -------
        str
            The curve id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def vol_surface_id(self) -> str:
        """
        FX volatility surface identifier.

        Returns
        -------
        str
            The surface id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def __repr__(self) -> str:
        """The instrument identifier and a short summary of its fields.

        Returns
        -------
        str
            The type name, instrument identifier, and a bounded summary of its canonical wire fields.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical instrument JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored instrument fails.
        """
        ...

class FxOptionBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`FxOption`; wraps the Rust ``FinancialBuilder``
    output one setter for one setter.

    Builders are consumed by ``build()``; create a new builder per
    instrument. Required fields: ``id``, ``base_currency``,
    ``quote_currency``, ``strike``, ``option_type``, ``delta_convention``,
    ``expiry``, ``notional``, ``domestic_discount_curve_id``,
    ``foreign_discount_curve_id``, ``vol_surface_id`` (``day_count``
    defaults to ACT/365F).

    Examples
    --------
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import FxOption
    >>> opt = (
    ...     FxOption
    ...     .builder()
    ...     .spot_basis({"type": "cash"})
    ...     .delivery({"type": "cash_at_expiry"})
    ...     .id("EURUSD-CALL")
    ...     .base_currency("EUR")
    ...     .quote_currency("USD")
    ...     .strike(1.12)
    ...     .option_type("call")
    ...     .delta_convention({"premium_currency": "USD"})
    ...     .expiry("2025-06-15")
    ...     .day_count("act_365f")
    ...     .notional(Money(1_000_000.0, Currency("EUR")))
    ...     .domestic_discount_curve_id("USD-OIS")
    ...     .foreign_discount_curve_id("EUR-OIS")
    ...     .vol_surface_id("EURUSD-VOL")
    ...     .build()
    ... )
    >>> opt.delta_convention["premium_currency"]
    'USD'
    """

    def delivery(self, value: FxOptionDelivery) -> FxOptionBuilder:
        """Set the delivery election.

        Parameters
        ----------
        value : FxOptionDelivery
            Wire dict containing ``{"type": "cash_at_expiry"}`` or ``{"type": "physical", "date": "YYYY-MM-DD", "position": "long", "exercised": None}``. The position can be ``"long"`` or ``"short"``. Use a bool for a confirmed expiry outcome.

        Returns
        -------
        FxOptionBuilder
            This builder for continued configuration.

        Raises
        ------
        ValueError
            If the election is malformed or the builder has already been consumed.
        """
        ...

    def spot_basis(self, value: FxSpotBasis) -> FxOptionBuilder:
        """Set the spot basis election.

        Parameters
        ----------
        value : FxSpotBasis
            Wire dict containing ``{"type": "cash"}`` or ``{"type": "value_date", "date": "YYYY-MM-DD"}``.

        Returns
        -------
        FxOptionBuilder
            This builder for continued configuration.

        Raises
        ------
        ValueError
            If the election is malformed or the builder has already been consumed.
        """
        ...

    def id(self, value: str) -> FxOptionBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Unique identifier for the FX option.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def base_currency(self, value: Currency | str) -> FxOptionBuilder:
        """
        Set the base currency (foreign currency).

        Parameters
        ----------
        value : Currency | str
            Base (foreign) currency, as a ``Currency`` or ISO-4217 code.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a string code is not ISO-4217.
        """
        ...
    def quote_currency(self, value: Currency | str) -> FxOptionBuilder:
        """
        Set the quote currency (domestic currency).

        Parameters
        ----------
        value : Currency | str
            Quote (domestic) currency, as a ``Currency`` or ISO-4217 code.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a string code is not ISO-4217.
        """
        ...
    def strike(self, value: float) -> FxOptionBuilder:
        """
        Set the strike exchange rate (quote per base).

        Parameters
        ----------
        value : float
            Strike exchange rate, quote currency per unit of base currency.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def option_type(self, value: Literal["call", "put"]) -> FxOptionBuilder:
        """
        Set the option type: ``"call"`` or ``"put"`` on base currency.

        Parameters
        ----------
        value : Literal["call", "put"]
            Option type of the FX option.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized option type.
        """
        ...
    def delta_convention(self, value: FxDeltaConvention) -> FxOptionBuilder:
        """
        Set the premium-currency convention for the premium-adjusted delta metrics.

        Parameters
        ----------
        value : FxDeltaConvention
            ``FxDeltaConvention`` serde form, as a ``dict`` with the one
            required key ``premium_currency`` (ISO-4217 code or ``Currency``;
            must be the base or quote currency, checked by ``build()``). The
            ``FxOption.delta_convention`` getter returns this shape.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``, ``value`` does not match the ``FxDeltaConvention`` shape (an unknown or missing key).
        """
        ...
    def expiry(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> FxOptionBuilder:
        """
        Set the option expiry date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Option expiry date (ISO 8601 strings accepted).

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def day_count(self, value: DayCount | str) -> FxOptionBuilder:
        """
        Set the model day count for volatility, dividend carry and exercise times.

        Parameters
        ----------
        value : DayCount | str
            Day count convention; ACT/365F when never set.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or a string name is not a recognized day count.
        """
        ...
    def notional(self, value: Money) -> FxOptionBuilder:
        """
        Set the notional amount in base currency.

        Parameters
        ----------
        value : Money
            Notional amount, denominated in the base currency.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def domestic_discount_curve_id(self, value: str) -> FxOptionBuilder:
        """
        Set the domestic currency discount curve identifier.

        Parameters
        ----------
        value : str
            Domestic currency discount curve identifier.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def foreign_discount_curve_id(self, value: str) -> FxOptionBuilder:
        """
        Set the foreign currency discount curve identifier.

        Parameters
        ----------
        value : str
            Foreign currency discount curve identifier.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def vol_surface_id(self, value: str) -> FxOptionBuilder:
        """
        Set the FX volatility surface identifier.

        Parameters
        ----------
        value : str
            FX volatility surface identifier for option pricing.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def booked_premium(self, value: FxOptionPremium | None) -> FxOptionBuilder:
        """
        Set the booked option premium specification.

        Parameters
        ----------
        value : dict[str, Any] | None
            Serialized ``BookedOptionPremium`` dict, or ``None`` to clear it.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``BookedOptionPremium``.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> FxOptionBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> FxOptionBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> FxOptionBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> FxOptionBuilder:
        """
        Set instrument attributes (tags and metadata).

        Parameters
        ----------
        value : Attributes | dict | None
            Attribute bag: an ``Attributes`` or its serde ``dict`` form
            (``{"tags": [...], "meta": {...}}``, as ``to_dict()`` returns it);
            ``None`` clears it.

        Returns
        -------
        FxOptionBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is neither ``Attributes``, a ``dict`` nor ``None``.
        ValueError
            If the ``dict`` has a key other than ``tags`` / ``meta`` or a non-string tag or value.
        """
        ...
    def __repr__(self) -> str:
        """Whether the builder has been consumed.

        Returns
        -------
        str
            ``FxOptionBuilder(consumed=False)`` before build and ``consumed=True`` after build.
        """
        ...
    def build(self) -> FxOption:
        """
        Build the validated FX option.

        Runs only the Rust ``FxOptionBuilder::build`` validation (structural
        invariants); pricing-time checks run in :func:`price_instrument`.

        Returns
        -------
        FxOption
            The validated instrument.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names the builder and every missing field, e.g.
            ``FxOptionBuilder: missing required field 'id'``), or the instrument
            fails validation (``base_currency`` equals ``quote_currency``, premium currency is neither leg, notional not in the base currency).
        """
        ...
