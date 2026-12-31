"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/credit/cds.rs``."""

from __future__ import annotations
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.margin import OtcMarginSpec

import datetime
from decimal import Decimal
from typing import Any, Literal
import pandas as pd
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes, Bps, Rate
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant.valuations.instruments._legs import PremiumLegSpec, ProtectionLegSpec
from finstack_quant._wire.valuations import CdsTradeParams, InstrumentPricingOverrides, ScenarioPricingOverrides

class CreditDefaultSwap(_FactoryOnly):
    """
    Single-name credit default swap (typed wrapper for the canonical Rust
    ``CreditDefaultSwap``).

    Standard contracts pay quarterly ACT/360 premiums with accrual on
    default. Protection pays at default. For standard spot trades the
    default clean valuation discounts the accrued premium rebate from
    T+3 business days to the valuation date. A booked upfront payment
    uses its own date.
    Construct via :meth:`CreditDefaultSwap.from_convention` (a regional
    convention's standard terms in one call), :meth:`CreditDefaultSwap.builder`,
    :meth:`CreditDefaultSwap.example` or :meth:`CreditDefaultSwap.from_json`.
    Price it with :func:`price_instrument`. Under the default convention,
    ``"par_spread"`` is the running spread in basis points that makes the
    clean value zero before any booked upfront payment. The ``"cs01"`` and
    ``"bucketed_cs01"`` metrics rebootstrap a quote-backed hazard curve from
    its stored calibration recipe.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CreditDefaultSwap
    >>> cds = CreditDefaultSwap.example()
    >>> (cds.id, cds.side, cds.convention, cds.doc_clause_effective)
    ('CDS-CORP-5Y', 'pay', 'isda_na', 'xr14')
    """

    @staticmethod
    def builder() -> CreditDefaultSwapBuilder:
        """
        Create a fluent builder (mirrors Rust ``CreditDefaultSwap::builder()``).

        Returns
        -------
        CreditDefaultSwapBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CreditDefaultSwap
        >>> builder = CreditDefaultSwap.builder()
        >>> builder.id("EXAMPLE") is builder
        True
        """
        ...

    def to_builder(self) -> CreditDefaultSwapBuilder:
        """Copy this credit default swap into an independent editable builder.

        Returns
        -------
        CreditDefaultSwapBuilder
            Builder seeded with the premium and protection legs, upfront election and pricing overrides.

        Notes
        -----
        This method does not raise or change the original instrument.
        """
        ...
    @staticmethod
    def from_json(json: str) -> CreditDefaultSwap:
        """
        Deserialize a validated CreditDefaultSwap from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"credit_default_swap"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        CreditDefaultSwap
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CreditDefaultSwap
        >>> CreditDefaultSwap.from_json(CreditDefaultSwap.example().to_json()).id
        'CDS-CORP-5Y'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`CreditDefaultSwap.from_json`.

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
    def example() -> CreditDefaultSwap:
        """
        Canonical 5-year USD 10,000,000 investment-grade payer CDS (mirrors Rust
        ``CreditDefaultSwap::example``): ``isda_na`` convention, 100bp running
        spread, 40% recovery, curves ``USD-OIS`` / ``CORP-HAZARD``, premium
        2024-03-20 to 2029-03-20.

        Returns
        -------
        CreditDefaultSwap
            The example CDS.

        Raises
        ------
        ValueError
            If the example instrument fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CreditDefaultSwap
        >>> CreditDefaultSwap.example().protection_leg.credit_curve_id
        'CORP-HAZARD'
        """
        ...
    @staticmethod
    def from_convention(
        convention: Literal["isda_na", "isda_eu", "isda_as", "custom"],
        coupon_bp: Decimal | Rate | Bps | float | str,
        params: CdsTradeParams,
    ) -> CreditDefaultSwap:
        """
        Build a CDS on the standard terms of a regional ISDA convention
        (mirrors Rust ``CreditDefaultSwap::from_convention``).

        The registry selects premium terms by regional convention and
        notional currency, using the region's default record when no
        currency-specific record exists. For example, ``"isda_as"`` uses
        ``jpto`` for JPY and ``auce`` for AUD. The standard schedule uses
        quarterly 20th dates from the roll on or before ``start``.

        Protection pays at default. The default clean spot quote includes
        a rebate of current-period accrual through trade-date close, settled
        T+3 business days on the premium calendar. A fully earned interim
        coupon receives no rebate. Use :meth:`CreditDefaultSwap.to_builder`
        to specify a contractual protection lag or a dated upfront payment.

        Parameters
        ----------
        convention : str
            Regional ISDA convention: ``"isda_na"``, ``"isda_eu"``,
            ``"isda_as"`` or ``"custom"``.
        coupon_bp : Decimal | Rate | Bps | float | str
            Contractual running premium coupon in basis points (``100`` = 1%
            a year). A ``Rate`` is converted from its decimal fraction.
        params : CdsTradeParams
            ``CdsTradeParams`` trade terms as a dict. Every key is
            required:

            - ``id`` (str): unique instrument identifier for the trade.
            - ``notional`` (Money | dict): strictly positive protection notional, a ``Money`` or its wire dict ``{"amount": "1000000", "currency": "USD"}``; its currency is the premium and protection currency.
            - ``side`` (str): ``"pay"`` buys protection, ``"receive"`` sells it.
            - ``include_valuation_date_cashflows`` (bool): True when same-day premium and upfront are still owed.
            - ``start`` (datetime.date | str): ISO 8601 date: premium accrual start (typically the last
              quarterly roll).
            - ``end`` (datetime.date | str): ISO 8601 date: scheduled maturity (a quarterly 20th).
            - ``recovery_rate`` (float): assumed recovery as a fraction of par
              (``0.4`` = 40%).
            - ``discount_curve_id`` (str): discount curve identifier.
            - ``credit_curve_id`` (str): hazard curve identifier of the reference entity.

        Returns
        -------
        CreditDefaultSwap
            The validated CDS.

        Raises
        ------
        ValueError
            If ``convention`` is not one of the four labels, ``coupon_bp``
            cannot be represented as a decimal, ``params`` has a missing,
            unknown or malformed key, ``start`` is after ``end``, or
            ``recovery_rate`` is outside ``[0, 1]``.
        KeyError
            If the registry has neither a currency-specific record nor
            a default record for the selected regional convention.
        TypeError
            If ``coupon_bp`` is a ``bool`` or is not a number, ``Decimal``,
            ``Rate``, ``Bps`` or numeric string.

        Examples
        --------
        >>> from finstack_quant.core.currency import Currency
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations.instruments import CreditDefaultSwap
        >>> cds = CreditDefaultSwap.from_convention(
        ...     "isda_na",
        ...     100.0,
        ...     {
        ...         "id": "CDS-CORP-5Y",
        ...         "notional": Money(10_000_000.0, Currency("USD")),
        ...         "side": "pay",
        ...         "start": "2024-03-20",
        ...         "end": "2029-06-20",
        ...         "recovery_rate": 0.4,
        ...         "discount_curve_id": "USD-OIS",
        ...         "include_valuation_date_cashflows": False,
        ...         "credit_curve_id": "CORP-HAZARD",
        ...     },
        ... )
        >>> (cds.convention, cds.premium_leg.coupon_bp, cds.premium_leg.date_regime)
        ('isda_na', 100.0, 'standard')
        >>> cds.protection_leg.settlement_delay
        0
        """
        ...
    @property
    def notional(self) -> Money:
        """
        Strictly positive notional amount of protection.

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
    def side(self) -> str:
        """
        Protection perspective.

        Returns
        -------
        str
            ``"pay"`` (buy protection) or ``"receive"`` (sell protection).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def convention(self) -> str:
        """
        ISDA regional convention (serde name).

        Returns
        -------
        str
            ``"isda_na"``, ``"isda_eu"``, ``"isda_as"`` or ``"custom"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def premium_leg(self) -> PremiumLegSpec:
        """
        Premium (fixed coupon) leg specification.

        Returns
        -------
        PremiumLegSpec
            The premium leg.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def protection_leg(self) -> ProtectionLegSpec:
        """
        Protection (default-contingent) leg specification.

        Returns
        -------
        ProtectionLegSpec
            The protection leg.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def valuation_convention(self) -> str:
        """
        Valuation presentation convention (serde name).

        Returns
        -------
        str
            ``"bloomberg_cdsw_clean"`` (default), ``"bloomberg_cdsw_clean_full_premium"``, ``"isda_dirty"`` or ``"quant_lib_isda_parity"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def include_valuation_date_cashflows(self) -> bool:
        """Whether coupons and actual upfront due on the valuation date enter PV.

        Returns:
            True when same-day payments are still owed and False when they have settled.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def upfront(self) -> tuple[datetime.date, Money] | None:
        """
        Points-upfront payment as ``(payment_date, amount)``; positive means the protection buyer pays.

        Returns
        -------
        tuple[datetime.date, Money] | None
            The upfront pair, or ``None`` when the trade has no upfront.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def doc_clause(self) -> str | None:
        """
        Explicit ISDA documentation clause (serde name).

        Returns
        -------
        str | None
            The clause, or ``None`` when derived from the convention.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def doc_clause_effective(self) -> str:
        """
        Effective documentation clause after convention-based resolution (mirrors Rust ``doc_clause_effective``).

        Returns
        -------
        str
            ``"xr14"`` for ``isda_na`` / ``isda_as`` / ``custom``, ``"mm14"`` for ``isda_eu``, or the explicit clause resolved to its 2014 variant.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def protection_effective_date(self) -> datetime.date | None:
        """
        Protection effective date for a forward-starting CDS.

        Returns
        -------
        datetime.date | None
            The date, or ``None`` when protection starts with the premium leg.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def protection_start(self) -> datetime.date:
        """
        Date protection starts (mirrors Rust ``protection_start``).

        Returns
        -------
        datetime.date
            ``protection_effective_date`` when set, else the premium start date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def margin_spec(self) -> dict[str, object] | None:
        """
        OTC margin specification in serde form.

        Returns
        -------
        dict[str, object] | None
            The ``OtcMarginSpec`` dict, or ``None`` for unmargined trades.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expiry(self) -> datetime.date | None:
        """
        Premium-leg end date as seen by the pricer.

        Returns
        -------
        datetime.date | None
            The scheduled maturity, or ``None``.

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

class CreditDefaultSwapBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`CreditDefaultSwap`; wraps the Rust
    ``FinancialBuilder`` output one setter for one setter.

    Builders are consumed by ``build()``; create a new builder per
    instrument. Required fields: ``id``, ``notional``, ``side``,
    ``convention``, ``premium``, ``protection``. ``valuation_convention``
    defaults to ``"bloomberg_cdsw_clean"``; ``upfront``, ``doc_clause``,
    ``protection_effective_date`` and ``margin_spec`` are optional.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import DayCount, Tenor
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import (
    ...     CreditDefaultSwap,
    ...     PremiumLegSpec,
    ...     ProtectionLegSpec,
    ... )
    >>> premium = PremiumLegSpec(
    ...     start=datetime.date(2024, 3, 20),
    ...     end=datetime.date(2029, 6, 20),
    ...     frequency=Tenor.quarterly(),
    ...     day_count=DayCount.ACT_360,
    ...     coupon_bp="100",
    ...     discount_curve_id="USD-OIS",
    ...     date_regime="standard",
    ...     business_day_convention="following",
    ...     calendar_id="usny",
    ... )
    >>> protection = ProtectionLegSpec("ACME-CDS", 0.4, 0)
    >>> cds = (
    ...     CreditDefaultSwap
    ...     .builder()
    ...     .id("CDS-1")
    ...     .include_valuation_date_cashflows(False)
    ...     .notional(Money(10_000_000.0, Currency("USD")))
    ...     .side("pay")
    ...     .convention("isda_na")
    ...     .premium_leg(premium)
    ...     .protection_leg(protection)
    ...     .upfront((datetime.date(2024, 6, 25), Money(-250_000.0, Currency("USD"))))
    ...     .build()
    ... )
    >>> cds.upfront[1].amount
    -250000.0
    """

    def id(self, value: str) -> CreditDefaultSwapBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Unique identifier for the CDS.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def notional(self, value: Money) -> CreditDefaultSwapBuilder:
        """
        Set the notional amount.

        Parameters
        ----------
        value : Money
            Strictly positive notional amount of protection.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def side(self, value: Literal["pay", "receive"]) -> CreditDefaultSwapBuilder:
        """
        Set the protection buyer/seller perspective.

        Parameters
        ----------
        value : Literal["pay", "receive"]
            ``"pay"`` to buy protection (pay premium), ``"receive"`` to sell protection (receive premium).

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized side.
        """
        ...
    def convention(self, value: Literal["isda_na", "isda_eu", "isda_as", "custom"]) -> CreditDefaultSwapBuilder:
        """
        Set the ISDA regional convention.

        Parameters
        ----------
        value : Literal["isda_na", "isda_eu", "isda_as", "custom"]
            Use ``"isda_na"`` for North America, ``"isda_eu"`` for Europe,
            ``"isda_as"`` for Asia-Pacific or ``"custom"`` for bespoke terms.
            The leg specifications supply the schedule and protection lag.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not one of the accepted strings (the message lists them).
        """
        ...
    def premium_leg(self, value: PremiumLegSpec) -> CreditDefaultSwapBuilder:
        """
        Set the premium leg specification.

        Parameters
        ----------
        value : PremiumLegSpec
            Premium leg specification.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def protection_leg(self, value: ProtectionLegSpec) -> CreditDefaultSwapBuilder:
        """
        Set the protection leg specification.

        Parameters
        ----------
        value : ProtectionLegSpec
            Credit curve, recovery fraction and contractual payment lag.
            Set ``settlement_delay=0`` for payment at default.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def valuation_convention(
        self,
        value: Literal[
            "bloomberg_cdsw_clean", "bloomberg_cdsw_clean_full_premium", "isda_dirty", "quant_lib_isda_parity"
        ],
    ) -> CreditDefaultSwapBuilder:
        """
        Set the valuation presentation convention.

        Parameters
        ----------
        value : Literal["bloomberg_cdsw_clean", "bloomberg_cdsw_clean_full_premium", "isda_dirty", "quant_lib_isda_parity"]
            ``"bloomberg_cdsw_clean"`` (default) reports clean valuation-date
            PV with the accrued rebate. ``"bloomberg_cdsw_clean_full_premium"``
            uses the full premium annuity for the quoted par spread.
            ``"isda_dirty"`` reports dirty PV and ``"quant_lib_isda_parity"``
            follows QuantLib ``IsdaCdsEngine``.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized convention.
        """
        ...
    def include_valuation_date_cashflows(self, value: bool) -> CreditDefaultSwapBuilder:
        """Elect how valuation-date premiums and actual upfront cash enter PV.

        Args:
            value: True for cash still owed on the valuation date. False for already-settled cash.

        Returns:
            This builder for chaining.

        Raises:
            ValueError: If the builder has already been consumed by build().
        """
        ...

    def upfront(
        self, value: tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money]
    ) -> CreditDefaultSwapBuilder:
        """
        Set the points-upfront payment (the standard post-Big-Bang quote).

        Parameters
        ----------
        value : tuple[datetime.date | datetime.datetime | pd.Timestamp | str, Money]
            ``(payment_date, amount)`` in the notional currency. A positive
            amount is payable by the protection buyer, a negative amount by
            the seller. Pricing uses the supplied payment date independently
            of the standard spot cash date.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is not a ``(date, Money)`` pair.
        """
        ...
    def doc_clause(
        self,
        value: Literal["cr14", "mr14", "mm14", "xr14", "isda_na", "isda_eu", "isda_as", "isda_au", "isda_nz", "custom"],
    ) -> CreditDefaultSwapBuilder:
        """
        Set the ISDA documentation clause for restructuring credit events.

        Parameters
        ----------
        value : Literal["cr14", "mr14", "mm14", "xr14", "isda_na", "isda_eu", "isda_as", "isda_au", "isda_nz", "custom"]
            One of the four 2014 ISDA restructuring elections, a regional ISDA corporate default, or ``"custom"``. If never set, the effective clause is derived from the CDS convention (see :attr:`CreditDefaultSwap.doc_clause_effective`).

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized documentation clause.
        """
        ...
    def protection_effective_date(
        self, value: datetime.date | datetime.datetime | pd.Timestamp | str
    ) -> CreditDefaultSwapBuilder:
        """
        Set the protection effective date for a forward-starting CDS.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Date on which credit protection begins; must satisfy ``premium.start <= value <= premium.end`` (ISO 8601 strings accepted).

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def margin_spec(self, value: OtcMarginSpec | dict[str, object]) -> CreditDefaultSwapBuilder:
        """
        Set the OTC margin (CSA / initial-margin) specification.

        Parameters
        ----------
        value : dict[str, object]
            Rust ``OtcMarginSpec`` in serde form (a ``dict``); cleared CDS use the ``cleared`` form, bilateral CDS need a SIMM credit classification.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as an ``OtcMarginSpec``.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> CreditDefaultSwapBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> CreditDefaultSwapBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> CreditDefaultSwapBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        CreditDefaultSwapBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> CreditDefaultSwapBuilder:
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
        CreditDefaultSwapBuilder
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
            ``CreditDefaultSwapBuilder(consumed=False)`` before build and ``consumed=True`` after build.
        """
        ...
    def build(self) -> CreditDefaultSwap:
        """
        Build the validated CDS.

        Runs only the Rust ``CreditDefaultSwapBuilder::build`` validation (structural
        invariants); pricing-time checks run in :func:`price_instrument`.

        Returns
        -------
        CreditDefaultSwap
            The validated instrument.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names the builder and every missing field, e.g.
            ``CreditDefaultSwapBuilder: missing required field 'id'``), or the instrument
            fails validation (recovery outside ``[0, 1]``, upfront currency mismatch, protection date outside the premium period).
        """
        ...
