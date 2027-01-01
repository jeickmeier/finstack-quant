"""Typed non-deliverable forward and its builder."""

from __future__ import annotations

import datetime
from datetime import date
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.currency import Currency
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    FxSpotBasis,
    InstrumentPricingOverrides,
    NdfFixingSource,
    NdfQuoteConvention,
    NdfTradeDateParams,
    PaymentDisposition,
    Position,
    ScenarioPricingOverrides,
)

class Ndf(_FactoryOnly):
    """Cash-settled currency forward with separate fixing and settlement terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Ndf
    >>> isinstance(Ndf.example(), Ndf)
    True
    """

    @staticmethod
    def builder() -> NdfBuilder:
        """Start authoring a non-deliverable forward.

        Returns
        -------
        NdfBuilder
            Empty builder for the exact contractual terms.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Ndf
        >>> _ = Ndf.builder().id("example-ndf")
        """
        ...

    def to_builder(self) -> NdfBuilder:
        """Copy the current terms into an editable builder.

        Returns
        -------
        NdfBuilder
            Builder retaining contractual terms, market identifiers and pricing overrides.

        Notes
        -----
        This method does not raise.
        """
        ...

    @staticmethod
    def example() -> Ndf:
        """Construct the built-in non-deliverable forward example.

        Returns
        -------
        Ndf
            Validated contract with its lifecycle and market dependencies.

        Raises
        ------
        ValueError
            If the built-in instrument fixture is invalid.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Ndf
        >>> Ndf.example().id != ""
        True
        """
        ...

    @staticmethod
    def from_trade_date(params: NdfTradeDateParams) -> Ndf:
        """
        Build a non-deliverable forward from a trade date and a tenor (mirrors
        Rust ``Ndf::from_trade_date``): spot is ``trade_date`` plus
        ``settlement_days`` business days on the joint base/settlement
        calendar, the maturity is ``tenor`` after spot on that calendar with
        ``business_day_convention`` and optional business-EOM preservation,
        and the fixing date is ``fixing_offset_days`` joint business days
        before the maturity, adjusted Preceding. Every convention is explicit;
        nothing is inferred from the currencies.

        Parameters
        ----------
        params : NdfTradeDateParams
            ``NdfTradeDateParams`` as a dict. Required keys:

            - ``id`` (str): unique instrument identifier.
            - ``base_currency`` (Currency | str): restricted (non-deliverable)
              currency, the numerator and the notional currency.
            - ``settlement_currency`` (Currency | str): convertible settlement
              currency (typically USD), the denominator.
            - ``trade_date`` (datetime.date | str): ISO 8601 trade date.
            - ``tenor`` (Tenor | dict): a ``Tenor`` (``Tenor.parse("3M")``) or
              its wire dict ``{"count": 3, "unit": "months"}``: tenor from spot
              to maturity.
            - ``notional`` (Money | dict): notional in ``base_currency``, a
              ``Money`` or its wire dict
              ``{"amount": "10000000", "currency": "CNY"}``.
            - ``contract_rate`` (float): contract forward rate in
              ``quote_convention`` units (e.g. ``7.25`` CNY per USD for
              ``"base_per_settlement"``).
            - ``quote_convention`` (str): explicit quote orientation:
              ``"base_per_settlement"`` or ``"settlement_per_base"``.
            - ``domestic_discount_curve_id`` (str): settlement-currency discount
              curve.
            - ``base_calendar_id`` / ``settlement_calendar_id`` (str): holiday
              calendars; their joint calendar counts the spot lag and the
              fixing offset and rolls the maturity.
            - ``settlement_days`` (int): spot lag in business days, as the
              trade's convention states it.
            - ``fixing_offset_days`` (int): joint business days from the fixing
              to the maturity (typically ``2``); a negative value places the
              fixing after the maturity's unadjusted date.
            - ``business_day_convention`` (str): serde name of the maturity roll
              (``"modified_following"``, ``"following"``, ...).
            - ``preserve_business_eom`` (bool): keep a business month-end spot
              on the business month-end of the maturity month (month and year
              tenors only).

        Returns
        -------
        Ndf
            Validated forward with its fixing date, maturity, contract rate
            and both calendars set.

        Raises
        ------
        ValueError
            If ``params`` has a missing, unknown or malformed key, the
            currencies coincide, the tenor or date is invalid, business-EOM
            preservation is requested with a day or week tenor, the contract
            rate is not positive and finite, or the notional currency differs
            from ``base_currency``.
        KeyError
            If a calendar identifier is unknown.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Ndf
        >>> ndf = Ndf.from_trade_date({
        ...     "id": "USDCNY-NDF-3M",
        ...     "base_currency": "CNY",
        ...     "settlement_currency": "USD",
        ...     "trade_date": "2025-01-15",
        ...     "tenor": {"count": 3, "unit": "months"},
        ...     "notional": {"amount": "10000000", "currency": "CNY"},
        ...     "contract_rate": 7.25,
        ...     "quote_convention": "base_per_settlement",
        ...     "domestic_discount_curve_id": "USD-OIS",
        ...     "base_calendar_id": "weekends_only",
        ...     "settlement_calendar_id": "usny",
        ...     "settlement_days": 2,
        ...     "fixing_offset_days": 2,
        ...     "business_day_convention": "modified_following",
        ...     "preserve_business_eom": False,
        ... })
        >>> (ndf.fixing_date, ndf.maturity)
        (datetime.date(2025, 4, 15), datetime.date(2025, 4, 17))
        """
        ...

    @staticmethod
    def from_json(json: str) -> Ndf:
        """
        Deserialize a validated Ndf from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"ndf"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        Ndf
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import Ndf
        >>> contract = Ndf.example()
        >>> Ndf.from_json(contract.to_json()).id == contract.id != ""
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
            and :meth:`Ndf.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def to_dict(self) -> dict[str, object]:
        """
        Canonical Rust terms for this non-deliverable forward as a plain Python ``dict``.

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
    def base_currency(self) -> str:
        """Read the contract's base currency.

        Returns
        -------
        str
            Base currency (restricted/non-deliverable currency, numerator).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def settlement_currency(self) -> str:
        """Read the contract's settlement currency.

        Returns
        -------
        str
            Settlement currency (freely convertible, typically USD, denominator and PV currency).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def fixing_date(self) -> date:
        """Read the contract's fixing date.

        Returns
        -------
        date
            Fixing date (rate observation date, typically T-2 before maturity).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def maturity(self) -> date:
        """Read the contract's maturity.

        Returns
        -------
        date
            Maturity/settlement date.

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
            Notional amount in base currency.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def contract_rate(self) -> float:
        """Read the contract's contract rate.

        Returns
        -------
        float
            Contractual forward rate interpreted according to ``quote_convention``.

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
            Settlement currency discount curve ID.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def quote_convention(self) -> object:
        """Read the contract's quote convention.

        Returns
        -------
        object
            Quote convention for contract_rate and observed_fixing.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def foreign_discount_curve_id(self) -> str | None:
        """Read the contract's foreign discount curve id.

        Returns
        -------
        str | None
            Optional foreign (base) currency discount curve ID. Required for pre-fixing forward estimation unless quoted_forward is supplied.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def observed_fixing(self) -> float | None:
        """Read the contract's observed fixing.

        Returns
        -------
        float | None
            Observed fixing rate. Interpretation depends on quote_convention. If Some, NDF is post-fixing.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def fixing_source(self) -> object | None:
        """Read the contract's fixing source.

        Returns
        -------
        object | None
            Official fixing source/benchmark enum for type-safe specification. Use this field for validated fixing sources. See NdfFixingSource for supported benchmarks and their typical currencies.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def quoted_spot(self) -> float | None:
        """Read the contract's quoted spot.

        Returns
        -------
        float | None
            Optional spot rate override for forward rate calculation. Interpretation depends on quote_convention.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def quoted_forward(self) -> float | None:
        """Read the contract's quoted forward.

        Returns
        -------
        float | None
            Explicit pre-fixing forward rate in quote_convention units. Use this for NDF market quotes or basis-adjusted forwards when a base currency discount curve is unavailable.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def base_calendar_id(self) -> str | None:
        """Read the contract's base calendar id.

        Returns
        -------
        str | None
            Optional base currency calendar.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def settlement_calendar_id(self) -> str | None:
        """Read the contract's settlement calendar id.

        Returns
        -------
        str | None
            Optional settlement currency calendar.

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
            ``"long"`` (buy base, sell settlement) or ``"short"`` (sell base,
            buy settlement).

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def spot_basis(self) -> dict[str, Any]:
        """Read the FX spot value-date basis for pre-fixing CIP projection.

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
    def benchmark_value_date(self) -> date | None:
        """Read the optional benchmark reference value date.

        Returns
        -------
        date | None
            Explicit benchmark reference value date for pre-fixing CIP
            projection, or ``None`` when omitted.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def payment_status(self) -> str | None:
        """Read the explicit settlement disposition on or after maturity.

        Returns
        -------
        str | None
            ``"pending"`` when settlement is due and unpaid, ``"discharged"``
            once settled, or ``None`` before maturity.

        Notes
        -----
        This property does not raise.
        """
        ...

class NdfBuilder(_FactoryOnly):
    """Fluent builder for contracts with explicit lifecycle terms.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import Ndf
    >>> builder = Ndf.example().to_builder()
    >>> builder.id("RISK-TIPS").build().id
    'RISK-TIPS'
    """

    def build(self) -> Ndf:
        """Validate the contractual terms and consume the builder.

        Returns
        -------
        Ndf
            Native instrument ready for pricing against the selected market.

        Raises
        ------
        ValueError
            If a required field is missing, the terms are inconsistent, or the
            builder has already been consumed.
        """
        ...

    def id(self, value: str) -> NdfBuilder:
        """Set the non-deliverable forward identifier.

        Parameters
        ----------
        value : str
            Stable contract identifier used for pricing and metric keys.

        Returns
        -------
        NdfBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def base_currency(self, value: Currency | str) -> NdfBuilder:
        """Set the contract's base currency.

        Parameters
        ----------
        value : Currency | str
            Base currency (restricted/non-deliverable currency, numerator).

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def settlement_currency(self, value: Currency | str) -> NdfBuilder:
        """Set the contract's settlement currency.

        Parameters
        ----------
        value : Currency | str
            Settlement currency (freely convertible, typically USD, denominator and PV currency).

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def fixing_date(self, value: date | str) -> NdfBuilder:
        """Set the contract's fixing date.

        Parameters
        ----------
        value : date | str
            Fixing date (rate observation date, typically T-2 before maturity).

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def maturity(self, value: date | str) -> NdfBuilder:
        """Set the contract's maturity.

        Parameters
        ----------
        value : date | str
            Maturity/settlement date.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def notional(self, value: Money) -> NdfBuilder:
        """Set the contract's notional.

        Parameters
        ----------
        value : Money
            Notional amount in base currency.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def contract_rate(self, value: float) -> NdfBuilder:
        """Set the contract's contract rate.

        Parameters
        ----------
        value : float
            Contractual forward rate interpreted according to ``quote_convention``.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def domestic_discount_curve_id(self, value: str) -> NdfBuilder:
        """Set the contract's domestic discount curve id.

        Parameters
        ----------
        value : str
            Settlement currency discount curve ID.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def quote_convention(self, value: NdfQuoteConvention) -> NdfBuilder:
        """Set the contract's quote convention.

        Parameters
        ----------
        value : NdfQuoteConvention
            Quote convention for contract_rate and observed_fixing.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def foreign_discount_curve_id(self, value: str | None) -> NdfBuilder:
        """Set the contract's foreign discount curve id.

        Parameters
        ----------
        value : str | None
            Optional foreign (base) currency discount curve ID. Required for pre-fixing forward estimation unless quoted_forward is supplied.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def observed_fixing(self, value: float | None) -> NdfBuilder:
        """Set the contract's observed fixing.

        Parameters
        ----------
        value : float | None
            Observed fixing rate. Interpretation depends on quote_convention. If Some, NDF is post-fixing.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def fixing_source(self, value: NdfFixingSource | None) -> NdfBuilder:
        """Set the contract's fixing source.

        Parameters
        ----------
        value : NdfFixingSource | None
            Official fixing source/benchmark enum for type-safe specification. Use this field for validated fixing sources. See NdfFixingSource for supported benchmarks and their typical currencies.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def quoted_spot(self, value: float | None) -> NdfBuilder:
        """Set the contract's quoted spot.

        Parameters
        ----------
        value : float | None
            Optional spot rate override for forward rate calculation. Interpretation depends on quote_convention.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def quoted_forward(self, value: float | None) -> NdfBuilder:
        """Set the contract's quoted forward.

        Parameters
        ----------
        value : float | None
            Explicit pre-fixing forward rate in quote_convention units. Use this for NDF market quotes or basis-adjusted forwards when a base currency discount curve is unavailable.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def base_calendar_id(self, value: str | None) -> NdfBuilder:
        """Set the contract's base calendar id.

        Parameters
        ----------
        value : str | None
            Optional base currency calendar.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def settlement_calendar_id(self, value: str | None) -> NdfBuilder:
        """Set the contract's settlement calendar id.

        Parameters
        ----------
        value : str | None
            Optional settlement currency calendar.

        Returns
        -------
        NdfBuilder
            Active builder carrying the supplied value.

        Raises
        ------
        ValueError
            If the value cannot be converted or the builder has been consumed.
        """
        ...

    def attributes(self, value: Attributes | dict[str, Any]) -> NdfBuilder:
        """Set the non-deliverable forward grouping and filter attributes.

        Parameters
        ----------
        value : Attributes | dict[str, Any]
            Tags and literal metadata carried with the contract.

        Returns
        -------
        NdfBuilder
            The same builder for additional contract edits.

        Raises
        ------
        ValueError
            If the value cannot be decoded or the builder has been consumed.
        TypeError
            If the input has an incompatible host type.
        """
        ...

    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> NdfBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        NdfBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> NdfBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        NdfBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> NdfBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        NdfBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...

    def position(self, value: Position) -> NdfBuilder:
        """Set the contract's holder position direction.

        Parameters
        ----------
        value : Position
            Holder side: ``"long"`` (buy base, sell settlement) or ``"short"``
            (sell base, buy settlement).

        Returns
        -------
        NdfBuilder
            The same builder carrying the updated position direction.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized position label or the builder has
            been consumed.
        """
        ...

    def spot_basis(self, value: FxSpotBasis) -> NdfBuilder:
        """Set the FX spot value-date basis for pre-fixing CIP projection.

        Parameters
        ----------
        value : FxSpotBasis
            Serialized ``FxSpotBasis`` mapping (``{"type": "cash"}`` or
            ``{"type": "value_date", "date": "YYYY-MM-DD"}``).

        Returns
        -------
        NdfBuilder
            The same builder carrying the updated spot basis.

        Raises
        ------
        ValueError
            If ``value`` cannot be decoded as ``FxSpotBasis`` or the builder has
            been consumed.
        """
        ...

    def benchmark_value_date(self, value: date | str | None) -> NdfBuilder:
        """Set the optional benchmark reference value date.

        Parameters
        ----------
        value : date | str | None
            Explicit benchmark reference value date (``datetime.date`` or
            ISO-8601 ``"YYYY-MM-DD"`` string) for pre-fixing CIP projection, or
            ``None`` to clear it.

        Returns
        -------
        NdfBuilder
            The same builder carrying the updated benchmark value date.

        Raises
        ------
        ValueError
            If ``value`` is not a valid date or the builder has been consumed.
        TypeError
            If ``value`` is not a date-like object, string, or ``None``.
        """
        ...

    def payment_status(self, value: PaymentDisposition | None) -> NdfBuilder:
        """Set the explicit settlement disposition on or after maturity.

        Parameters
        ----------
        value : PaymentDisposition | None
            ``"pending"`` when settlement is due and unpaid, ``"discharged"``
            once settled, or ``None`` to clear it.

        Returns
        -------
        NdfBuilder
            The same builder carrying the updated payment disposition.

        Raises
        ------
        ValueError
            If ``value`` is not a recognized disposition label or the builder
            has been consumed.
        """
        ...
