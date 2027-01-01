"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/convertible.rs``."""

from __future__ import annotations

import datetime
from typing import Any, Literal
import pandas as pd
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.math import Compounding
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    CashflowSpec,
    ConvertibleIvControls,
    ConvertibleSettlement,
    HazardSpreadControls,
    InstrumentPricingOverrides,
    PriceTrigger,
    ScenarioPricingOverrides,
)

class ConvertibleBond(_FactoryOnly):
    """
    Debt with an embedded equity conversion option. Conversion replaces
    principal with shares but retains unpaid coupons for periods completed
    on or before conversion, discounted to their payment dates.

    With issuer credit, the default ``"tree"`` model compensates stock drift
    for a jump to zero and pays fractional principal recovery on default.
    ``"tsiveriotis_fernandes"`` discounts cash at the risk-free rate plus
    ``hazard * (1 - recovery_rate)`` and equity at the risk-free rate.
    It has no default event, so ``jump_to_default`` requires ``"tree"``
    with credit. Under either model, ``oas`` solves for the whole constant
    spread on cash, not an increment to the hazard-derived spread.

    Construct via :meth:`ConvertibleBond.builder`,
    :meth:`ConvertibleBond.example` / :meth:`ConvertibleBond.example_mandatory`
    or :meth:`ConvertibleBond.from_json`. Every public Rust field is readable
    as a property (typed :class:`ConversionSpec` / :class:`CallPutSchedule`
    where Rust has a struct); ``conversion_ratio`` / ``parity`` /
    ``conversion_premium`` / ``greeks`` mirror the Rust accessors.
    Price it with :func:`price_instrument`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import ConvertibleBond
    >>> cb = ConvertibleBond.example()
    >>> (cb.id, cb.conversion_ratio, cb.spot_id)
    ('CB-TECH-5Y', 25.0, 'TECH')
    """

    @staticmethod
    def builder() -> ConvertibleBondBuilder:
        """
        Create a fluent builder (mirrors Rust ``ConvertibleBond::builder()``).

        Returns
        -------
        ConvertibleBondBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ConvertibleBond
        >>> builder = ConvertibleBond.builder()
        >>> builder.id("EXAMPLE") is builder
        True
        """
        ...
    @staticmethod
    def from_json(json: str) -> ConvertibleBond:
        """
        Deserialize a validated ConvertibleBond from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"convertible_bond"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        ConvertibleBond
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ConvertibleBond
        >>> ConvertibleBond.from_json(ConvertibleBond.example().to_json()).id
        'CB-TECH-5Y'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`ConvertibleBond.from_json`.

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
    def to_builder(self) -> ConvertibleBondBuilder:
        """
        Convert this convertible bond into an editable :class:`ConvertibleBondBuilder`.

        Returns
        -------
        ConvertibleBondBuilder
            Builder pre-populated with this bond's fields for incremental editing.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ConvertibleBond
        >>> cb = ConvertibleBond.example().to_builder().id("CB-EDIT").build()
        >>> cb.id
        'CB-EDIT'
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
            ``"tree"``, the defaultable-equity lattice.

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
    def example() -> ConvertibleBond:
        """
        Canonical 5-year USD 1,000,000 2% semi-annual convertible (mirrors Rust
        ``ConvertibleBond::example``): ratio 25 shares per bond, voluntary
        conversion, underlying ``"TECH"``, curves ``USD-IG`` / ``USD-CREDIT-BBB``,
        issue 2024-01-15, maturity 2029-01-15.

        Returns
        -------
        ConvertibleBond
            The example bond.

        Raises
        ------
        ValueError
            If the canonical example fails validation (never for a released build).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ConvertibleBond
        >>> ConvertibleBond.example().credit_curve_id
        'USD-CREDIT-BBB'
        """
        ...
    @staticmethod
    def example_mandatory() -> ConvertibleBond:
        """
        Mandatory (PERCS/DECS-style) convertible example (mirrors Rust
        ``ConvertibleBond::example_mandatory``): 3-year 5% semi-annual,
        mandatory-variable conversion at maturity (upper conversion price 60,
        lower 40), 130% soft call, call at 101% after year 2 and put at 100%
        after year 1.

        Returns
        -------
        ConvertibleBond
            The example bond.

        Raises
        ------
        ValueError
            If the canonical example fails validation (never for a released build).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ConvertibleBond
        >>> ConvertibleBond.example_mandatory().soft_call_trigger["threshold_pct"]
        130.0
        """
        ...
    def parity(self, market: MarketContext) -> float:
        """
        Conversion value divided by notional (mirrors Rust
        ``ConvertibleBond::parity``). Ordinary conversion uses the effective
        ratio times spot; mandatory-variable conversion uses the contractual
        lower-price, variable-share and upper-price regimes.

        Parameters
        ----------
        market : MarketContext
            Market carrying the underlying equity price.

        Returns
        -------
        float
            Dimensionless conversion-value-to-notional ratio; 1.0 means par.

        Raises
        ------
        KeyError
            If the ``spot_id`` price is missing from ``market``.
        ValueError
            If conversion terms are invalid or the equity price is negative
            or non-finite.
        """
        ...
    def conversion_premium(self, market: MarketContext, bond_price: float) -> float:
        """
        Conversion premium over parity (mirrors Rust
        ``ConvertibleBond::conversion_premium``):
        ``bond_price / conversion_value - 1``. Conversion value follows the
        policy, including mandatory-variable share delivery.

        Parameters
        ----------
        market : MarketContext
            Market carrying the underlying equity price.
        bond_price : float
            Observed bond price in notional currency units per bond.

        Returns
        -------
        float
            Conversion premium as a decimal fraction (``0.15`` = 15%).

        Raises
        ------
        KeyError
            If the ``spot_id`` price is missing from ``market``.
        ValueError
            If conversion value is nonpositive or ``bond_price`` is negative
            or non-finite.
        """
        ...
    def greeks(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> dict[str, float]:
        """
        Tree Greeks of the convertible (mirrors Rust ``ConvertibleBond::greeks``
        with the default tree).

        Bump sizes come from the bond's ``metric_pricing_overrides.bump_config``
        (``spot_bump_decimal``, ``vol_bump_decimal``, ``rate_bump_bp``), defaulting to
        1% of spot, 1 vol point and 1bp.

        Parameters
        ----------
        market : MarketContext
            Market carrying the curves, equity price and volatility. An active
            instrument volatility override takes precedence; otherwise surface
            volatility is sampled at the contractual conversion strike. Floating
            coupons require their forward curve and realized historical fixings.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date.

        Returns
        -------
        dict[str, float]
            ``price``, ``delta``, ``gamma``, ``vega``, ``theta``, ``rho``.

        Raises
        ------
        KeyError
            If required market data is missing.
        RuntimeError
            If the tree pricer fails.
        """
        ...
    def parity_as_of(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> float:
        """
        Compute equity conversion parity using anti-dilution events on or before ``as_of``.

        Parameters
        ----------
        market : MarketContext
            Market context containing ``spot_id`` in the bond currency.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Cutoff date filtering recorded dilution events to ``event.date <= as_of``.

        Returns
        -------
        float
            Policy-specific equity conversion value divided by notional.

        Raises
        ------
        KeyError
            If ``spot_id`` is missing from ``market``.
        ValueError
            If validation fails or ``as_of`` is invalid.
        """
        ...
    def conversion_premium_as_of(
        self,
        market: MarketContext,
        bond_price: float,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> float:
        """
        Compute decimal conversion premium using anti-dilution events on or before ``as_of``.

        Parameters
        ----------
        market : MarketContext
            Market context containing ``spot_id``.
        bond_price : float
            Finite nonnegative total bond value in notional currency units (not % of par).
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Cutoff date filtering recorded dilution events.

        Returns
        -------
        float
            Decimal conversion premium ``bond_price / conversion_value - 1``.

        Raises
        ------
        KeyError
            If ``spot_id`` is missing from ``market``.
        ValueError
            If ``bond_price`` or conversion value is invalid.
        """
        ...
    def crr_domain_lower_bound(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        model: str = "tree",
    ) -> float:
        """
        Compute the minimum CRR lattice volatility lower bound for the aligned convertible tree.

        Parameters
        ----------
        market : MarketContext
            Market context supplying discount curve, spot, dividend yield, and optional hazard curve.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date strictly before maturity.
        model : str, optional
            Convertible lattice model: ``"tree"`` (default) or ``"tsiveriotis_fernandes"``.

        Returns
        -------
        float
            Lower volatility bound ``max_i |b_i| / sqrt(h_i)`` as an annualized decimal.

        Raises
        ------
        ValueError
            If ``model`` is unknown, the bond is matured, or inputs fail validation.
        KeyError
            If required market data is missing.
        """
        ...
    def implied_vol_with_controls(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        controls: ConvertibleIvControls,
        model: str = "tree",
    ) -> float:
        """
        Solve implied equity volatility for the convertible bond with explicit solver controls.

        Parameters
        ----------
        market : MarketContext
            Market context supplying curves, spot, and optional dividend yield.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date strictly before maturity.
        controls : dict[str, Any]
            Serialized convertible ``IvControls`` with ``lower``, ``upper``,
            ``tol``, ``max_iterations``, and ``residual_tol``.
        model : str, optional
            Convertible lattice model: ``"tree"`` (default) or ``"tsiveriotis_fernandes"``.

        Returns
        -------
        float
            Annualized equity implied volatility as a decimal.

        Raises
        ------
        ValueError
            If ``controls`` violates the CRR lower bound or bracket conditions, or
            the bond lacks ``quoted_clean_price_pct``.
        KeyError
            If required market data is missing.
        RuntimeError
            If the solver fails to converge within ``residual_tol``.
        """
        ...
    def implied_hazard_spread(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        controls: HazardSpreadControls,
        model: str = "tree",
    ) -> float:
        """
        Solve parallel additive hazard-rate shift matching ``quoted_clean_price_pct``.

        Parameters
        ----------
        market : MarketContext
            Market context supplying the active issuer ``HazardCurve``, discount curve,
            spot, and volatility.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date strictly before maturity.
        controls : dict[str, Any]
            Serialized ``HazardSpreadControls`` with ``lower_shift``, ``upper_shift``,
            ``tol``, ``max_iterations``, and ``residual_tol``.
        model : str, optional
            Convertible lattice model: ``"tree"`` (default) or ``"tsiveriotis_fernandes"``.

        Returns
        -------
        float
            Additive parallel hazard-rate shift as a decimal fraction.

        Raises
        ------
        ValueError
            If ``credit_curve_id`` or ``quoted_clean_price_pct`` is missing,
            ``model`` is unsupported, or ``controls`` is invalid.
        KeyError
            If required market data is missing.
        RuntimeError
            If the root search fails to converge.
        """
        ...
    def calculate_accrued_interest_with_ex_dates(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        first_ex_dates: list[datetime.date | str | None] | None = None,
    ) -> float:
        """
        Compute settlement accrued interest with explicit per-coupon first ex-dates.

        Parameters
        ----------
        market : MarketContext
            Market context supplying forward curves and fixings for floating coupons.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Trade or valuation date from which settlement is resolved.
        first_ex_dates : list[datetime.date | str | None] | None, optional
            Optional inclusive first ex-date per cash coupon in schedule order;
            ``None`` or empty uses completed-period entitlement.

        Returns
        -------
        float
            Accrued interest in the bond's currency.

        Raises
        ------
        ValueError
            If dates or schedule entitlement rules are invalid.
        KeyError
            If required floating-rate market data is missing.
        """
        ...
    @property
    def notional(self) -> Money:
        """
        Principal amount.

        Returns
        -------
        Money
            Currency-tagged principal.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def issue_date(self) -> datetime.date:
        """
        Dated date from which the bond starts accruing interest.

        Returns
        -------
        datetime.date
            Calendar date, unadjusted for business days. It anchors the
            coupon schedule and the first accrual period.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def maturity(self) -> datetime.date:
        """
        Scheduled redemption date on which principal is repaid.

        Returns
        -------
        datetime.date
            Unadjusted calendar maturity; payment dates derived from it are
            rolled by the instrument's business-day convention.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def quote_compounding(self) -> Compounding:
        """
        Quote compounding of the OAS.

        Stated independently of the coupon frequency, never derived from it.

        Returns
        -------
        Compounding
            Typed compounding convention for the bond's OAS.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def discount_curve_id(self) -> str:
        """
        Curve identifier for risk-free discounting and equity financing.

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
    def credit_curve_id(self) -> str | None:
        """
        Issuer hazard curve identifier.

        Returns
        -------
        str | None
            Hazard curve for default and survival on ``"tree"`` or the cash spread
            on ``"tsiveriotis_fernandes"``. ``None`` disables issuer credit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def conversion(self) -> ConversionSpec:
        """
        Conversion terms.

        Returns
        -------
        ConversionSpec
            The typed conversion spec.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def conversion_ratio(self) -> float | None:
        """
        Base conversion ratio (shares per bond), derived from ratio or price (mirrors Rust ``conversion_ratio``).

        Returns
        -------
        float | None
            The ratio, or ``None`` when neither ratio nor price is set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def effective_conversion_ratio(self) -> float | None:
        """
        Conversion ratio after anti-dilution adjustments (mirrors Rust ``effective_conversion_ratio``).

        Returns
        -------
        float | None
            The adjusted ratio, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def spot_id(self) -> str:
        """
        Market-scalar id of the underlying share price.

        Returns
        -------
        str
            The ``MarketContext`` price id read for the equity spot.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def vol_surface_id(self) -> str:
        """
        Equity volatility id: a volatility surface, or a unitless scalar
        holding a flat volatility.

        Returns
        -------
        str
            The volatility id.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def div_yield_id(self) -> str | None:
        """
        Unitless continuous dividend-yield scalar id.

        Returns
        -------
        str | None
            The id, or ``None`` for a zero dividend yield.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def call_put(self) -> CallPutSchedule | None:
        """
        Call/put schedule.

        Returns
        -------
        CallPutSchedule | None
            The typed schedule, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def soft_call_trigger(self) -> dict[str, object] | None:
        """
        Soft-call trigger (``threshold_pct``, ``observation_days``, ``required_days_above``).

        Returns
        -------
        dict[str, object] | None
            The trigger dict, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def settlement_days(self) -> int | None:
        """
        Settlement lag in business days.

        Returns
        -------
        int | None
            The lag, or ``None`` for same-day.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def recovery_rate(self) -> float | None:
        """
        Principal recovery on ``"tree"`` or recovery used to derive the cash spread on ``"tsiveriotis_fernandes"``.

        Returns
        -------
        float | None
            Fraction in [0, 1], required with a credit curve; otherwise may be ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def resolved_settlement(self) -> dict[str, object] | None:
        """Recorded exercise and delayed delivery replacing debt and coupons.

        Returns
        -------
        dict[str, object] | None
            ISO exercise/delivery dates, shares, currency-tagged cash and recovery
            basis; ``None`` while the debt remains unresolved.

        Notes
        -----
        This accessor does not raise; it returns the stored claim without repricing.
        """
        ...
    @property
    def cashflow_spec(self) -> dict[str, object]:
        """
        Coupon/cashflow specification in serde form, the same shape as
        ``Bond.cashflow_spec``.

        Returns
        -------
        dict[str, object]
            ``{"fixed": {...}}``, ``{"floating": {...}}``, ``{"step_up": {...}}``
            or ``{"amortizing": {...}}``; a zero-coupon convertible is a fixed
            spec with rate ``"0"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expiry(self) -> datetime.date | None:
        """
        Maturity as seen by the pricer.

        Returns
        -------
        datetime.date | None
            The maturity, or ``None``.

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

class ConvertibleBondBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`ConvertibleBond`; wraps the Rust
    ``FinancialBuilder`` output one setter for one setter.

    Builders are consumed by ``build()``; create a new builder per
    instrument. Required fields: ``id``, ``notional``, ``issue_date``,
    ``maturity``, ``quote_compounding``, ``discount_curve_id``,
    ``conversion``, ``cashflow_spec``.

    Examples
    --------
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import ConversionSpec, ConvertibleBond
    >>> bond = (
    ...     ConvertibleBond
    ...     .builder()
    ...     .id("CONV-1")
    ...     .notional(Money(1_000.0, Currency("USD")))
    ...     .issue_date("2024-01-15")
    ...     .maturity("2029-01-15")
    ...     .quote_compounding("semi_annual")
    ...     .discount_curve_id("USD-OIS")
    ...     .conversion(
    ...         ConversionSpec(ratio=20.0, policy="voluntary", anti_dilution="full_ratchet", dividend_adjustment="none")
    ...     )
    ...     .spot_id("ACME")
    ...     .vol_surface_id("ACME-VOL")
    ...     .cashflow_spec(ConvertibleBond.example().cashflow_spec)
    ...     .build()
    ... )
    >>> bond.conversion_ratio
    20.0
    """

    def id(self, value: str) -> ConvertibleBondBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Unique identifier for the convertible bond.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def notional(self, value: Money) -> ConvertibleBondBuilder:
        """
        Set the principal amount.

        Parameters
        ----------
        value : Money
            Principal amount.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def issue_date(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> ConvertibleBondBuilder:
        """
        Set the issue date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Issue date (ISO 8601 strings accepted).

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def maturity(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> ConvertibleBondBuilder:
        """
        Set the maturity date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Maturity date (ISO 8601 strings accepted).

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def quote_compounding(self, value: Compounding | str) -> ConvertibleBondBuilder:
        """
        Set the quote compounding of the OAS (required).

        Parameters
        ----------
        value : Compounding | str
            :class:`Compounding` instance or label (``"continuous"``,
            ``"semi_annual"``, ``"quarterly"``, ``"monthly"`` or
            ``"periodic(n)"``). US issues are usually ``"semi_annual"`` and
            European ones ``"periodic(1)"``.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the label is unknown or the builder was already consumed by ``build()``.
        """
        ...
    def discount_curve_id(self, value: str) -> ConvertibleBondBuilder:
        """
        Set the curve for risk-free discounting and equity financing.

        Parameters
        ----------
        value : str
            Risk-free ``DiscountCurve`` identifier in the bond currency. Issuer
            credit belongs in ``credit_curve_id``, not in this curve.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def credit_curve_id(self, value: str) -> ConvertibleBondBuilder:
        """
        Set the issuer hazard curve identifier.

        Parameters
        ----------
        value : str
            ``HazardCurve`` identifier for ``"tree"`` default probabilities or
            the ``"tsiveriotis_fernandes"`` cash spread. Requires an explicit
            ``recovery_rate``. Omit for no issuer credit under either model.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def conversion(self, value: ConversionSpec | dict[str, object]) -> ConvertibleBondBuilder:
        """
        Set the conversion terms.

        Parameters
        ----------
        value : ConversionSpec | dict[str, object]
            Typed :class:`ConversionSpec` or a dict with ``ratio``, ``price``, ``policy``, ``anti_dilution``, ``dividend_adjustment`` and ``dilution_events``; at least one of ``ratio`` / ``price`` must be set.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not match the ``ConversionSpec`` shape.
        """
        ...
    def spot_id(self, value: str) -> ConvertibleBondBuilder:
        """
        Set the market-scalar id of the underlying share price (required).

        Parameters
        ----------
        value : str
            ``MarketContext`` price id holding the share price in the bond's
            currency, or a unitless level.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def vol_surface_id(self, value: str) -> ConvertibleBondBuilder:
        """
        Set the equity volatility id (required).

        Parameters
        ----------
        value : str
            Volatility surface id read at the conversion strike and maturity,
            or the id of a unitless scalar holding a flat volatility.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def div_yield_id(self, value: str) -> ConvertibleBondBuilder:
        """
        Set the continuous dividend-yield scalar id.

        Parameters
        ----------
        value : str
            Id of a unitless decimal dividend yield (``0.02`` = 2%). When never
            set the dividend yield is zero; a set id must exist in the market.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def call_put(self, value: CallPutSchedule | dict[str, object]) -> ConvertibleBondBuilder:
        """
        Set the call/put schedule.

        Parameters
        ----------
        value : CallPutSchedule | dict[str, object]
            Typed :class:`CallPutSchedule` or a dict with ``calls`` and ``puts`` arrays of windows.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not match the ``CallPutSchedule`` shape.
        """
        ...
    def soft_call_trigger(self, value: PriceTrigger) -> ConvertibleBondBuilder:
        """
        Set the soft-call trigger condition.

        Parameters
        ----------
        value : PriceTrigger
            ``PriceTrigger`` as a dict object string with ``threshold_pct`` (percent of conversion price, e.g. ``130.0``), ``observation_days`` and ``required_days_above``.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not match the ``PriceTrigger`` shape.
        """
        ...
    def settlement_days(self, value: int) -> ConvertibleBondBuilder:
        """
        Set the settlement lag.

        Parameters
        ----------
        value : int
            Business days from trade date to settlement (e.g. ``2`` for US corporate convertibles); same-day when never set.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def recovery_rate(self, value: float) -> ConvertibleBondBuilder:
        """
        Set the recovery fraction for the selected credit model.

        Parameters
        ----------
        value : float
            Fraction in [0, 1] (``0.40`` = 40%), required with ``credit_curve_id``.
            ``"tree"`` recovers this share of principal on default.
            ``"tsiveriotis_fernandes"`` uses it only in ``hazard * (1 - value)``.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def resolved_settlement(self, value: ConvertibleSettlement) -> ConvertibleBondBuilder:
        """Record the claim remaining after exercise extinguishes the debt.

        Parameters
        ----------
        value : ConvertibleSettlement
            Canonical ConvertibleSettlement dict: ISO ``exercise_date``
            and ``delivery_date``, nonnegative ``shares``, currency-tagged
            ``cash`` and ``recovery_basis``. Cash includes retained coupons;
            recovery basis excludes uncapitalized accrual. Omission leaves debt
            unresolved. Rust ``build()`` validates dates, amounts and currencies.

        Returns
        -------
        ConvertibleBondBuilder
            This builder for chaining.

        Raises
        ------
        ValueError
            If the builder was consumed or the record cannot be deserialized.
        """
        ...
    def cashflow_spec(self, value: CashflowSpec) -> ConvertibleBondBuilder:
        """
        Set the coupon/cashflow specification.

        Parameters
        ----------
        value : CashflowSpec
            Rust ``CashflowSpec`` as a dict object string (the same
            shape as ``Bond.cashflow_spec``, e.g. ``{"fixed": {"coupon_type":
            "cash", "rate": "0.05", ...schedule}}``); a zero-coupon convertible
            uses a fixed spec with rate ``"0"``.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``CashflowSpec``.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> ConvertibleBondBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> ConvertibleBondBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> ConvertibleBondBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        ConvertibleBondBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> ConvertibleBondBuilder:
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
        ConvertibleBondBuilder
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
            ``ConvertibleBondBuilder(consumed=False)`` before build and ``consumed=True`` after build.
        """
        ...
    def build(self) -> ConvertibleBond:
        """
        Build the validated convertible bond.

        Runs only the Rust ``ConvertibleBondBuilder::build`` validation (structural
        invariants); pricing-time checks run in :func:`price_instrument`.

        Returns
        -------
        ConvertibleBond
            The validated instrument.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names the builder and every missing field, e.g.
            ``ConvertibleBondBuilder: missing required field 'id'``), or the instrument
            fails validation (conversion terms set neither ``ratio`` nor ``price``, maturity not after issue).
        """
        ...

class ConversionSpec:
    """
    Conversion terms of a convertible bond (typed wrapper for the Rust
    ``ConversionSpec``). At least one of ``ratio`` (shares per bond) and
    ``price`` (conversion price per share) must be given; when both are,
    they must agree with ``notional / price``. Accepted by
    :meth:`ConvertibleBondBuilder.conversion` alongside dicts / JSON of the
    same shape; picklable.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import ConversionSpec
    >>> spec = ConversionSpec(ratio=25.0, policy="voluntary", anti_dilution="none", dividend_adjustment="none")
    >>> (spec.ratio, spec.policy, spec.anti_dilution)
    (25.0, 'voluntary', 'none')
    """

    def __init__(
        self,
        ratio: float | None = None,
        price: float | None = None,
        *,
        policy: str | dict[str, object],
        anti_dilution: Literal["none", "full_ratchet", "weighted_average"],
        dividend_adjustment: Literal["none", "adjust_price", "adjust_ratio"],
        dilution_events: list[dict[str, object]] | None = None,
    ) -> None:
        """
        Describe the conversion terms.

        Parameters
        ----------
        ratio : float | None
            Positive, finite conversion ratio (shares per bond). When ``None``,
            the bond derives it from ``price``. Supply at least one of the two.
        price : float | None
            Positive, finite conversion price per share. When ``None``, the
            bond derives it from ``ratio``.
        policy : str | dict[str, object]
            Conversion policy (keyword-only, required as in Rust): the bare label
            ``"voluntary"`` (not JSON text),
            or a tagged dict such as ``{"mandatory_on": "2027-03-15"}``,
            ``{"window": {"start": "2025-01-15", "end": "2028-01-15"}}``,
            ``{"upon_event": "qualified_ipo"}`` or ``{"mandatory_variable":
            {"conversion_date": ..., "upper_conversion_price": ...,
            "lower_conversion_price": ...}}`` (dates as ISO strings).
        anti_dilution : {"none", "full_ratchet", "weighted_average"}
            Anti-dilution protection (keyword-only, required as in Rust).
        dividend_adjustment : {"none", "adjust_price", "adjust_ratio"}
            Dividend protection (keyword-only, required as in Rust).
        dilution_events : list[dict[str, object]] | None
            Dilution events (``date``, ``new_issue_price``, ``new_shares_issued``,
            ``shares_outstanding_before``) in chronological order. Default empty.

        Raises
        ------
        ValueError
            If ``policy`` / ``anti_dilution`` / ``dividend_adjustment`` are not
            recognized, a label is JSON-encoded, both ``ratio`` and ``price``
            are absent, or the conversion terms or dilution events are invalid.
        TypeError
            If ``policy`` is neither a bare label string nor a tagged dict.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ConversionSpec
        >>> spec = ConversionSpec(
        ...     price=50.0, policy="voluntary", anti_dilution="none", dividend_adjustment="adjust_ratio"
        ... )
        >>> spec.dividend_adjustment
        'adjust_ratio'
        """
        ...
    @staticmethod
    def from_json(json: str) -> ConversionSpec:
        """
        Deserialize from the canonical JSON shape.

        Parameters
        ----------
        json : str
            JSON object with ``ratio``, ``price``, ``policy``, ``anti_dilution``,
            ``dividend_adjustment`` and optional ``dilution_events``.

        Returns
        -------
        ConversionSpec
            The parsed terms.

        Raises
        ------
        ValueError
            If ``json`` is malformed or has unknown fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import ConversionSpec
        >>> ConversionSpec.from_json(
        ...     ConversionSpec(
        ...         ratio=20.0, policy="voluntary", anti_dilution="none", dividend_adjustment="none"
        ...     ).to_json()
        ... ).ratio
        20.0
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to the canonical JSON shape.

        Returns
        -------
        str
            JSON accepted by :meth:`from_json` and :meth:`ConvertibleBondBuilder.conversion`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    @property
    def ratio(self) -> float | None:
        """
        Conversion ratio (shares per bond).

        Returns
        -------
        float | None
            The explicit ratio, or ``None`` when derived from ``price``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def price(self) -> float | None:
        """
        Conversion price per share.

        Returns
        -------
        float | None
            The explicit price, or ``None`` when derived from ``ratio``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def policy(self) -> str | dict[str, object]:
        """
        Conversion policy in serde form.

        Returns
        -------
        str | dict[str, object]
            ``"voluntary"`` or the tagged dict form.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def anti_dilution(self) -> str:
        """
        Anti-dilution policy (serde name).

        Returns
        -------
        str
            ``"none"``, ``"full_ratchet"`` or ``"weighted_average"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def dividend_adjustment(self) -> str:
        """
        Dividend adjustment policy (serde name).

        Returns
        -------
        str
            ``"none"``, ``"adjust_price"`` or ``"adjust_ratio"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def dilution_events(self) -> list[dict[str, object]]:
        """
        Dilution events.

        Returns
        -------
        list[dict[str, object]]
            Serde dicts, in order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def __repr__(self) -> str:
        """A short summary of the conversion terms.

        Returns
        -------
        str
            The type name and a bounded summary of its canonical wire fields.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

class CallPutSchedule:
    """
    Issuer call and holder put windows (typed wrapper for the Rust
    ``CallPutSchedule``). Each window is a dict ``{"start", "end",
    "price_pct_of_par", "make_whole"?}`` with dates as ISO strings and prices
    in percent of par (``101.0`` = 101%). Accepted by
    :meth:`ConvertibleBondBuilder.call_put` alongside dicts / JSON of the
    same shape; picklable.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import CallPutSchedule
    >>> sched = CallPutSchedule(calls=[{"start": "2026-03-15", "end": "2027-03-15", "price_pct_of_par": 101.0}])
    >>> (len(sched.calls), len(sched.puts))
    (1, 0)
    """

    def __init__(
        self,
        calls: list[dict[str, object]] | None = None,
        puts: list[dict[str, object]] | None = None,
    ) -> None:
        """
        Describe the call and put windows.

        Parameters
        ----------
        calls : list[dict[str, object]] | None
            Issuer call windows (``start``, ``end``,
            ``price_pct_of_par``, optional ``make_whole``); default none.
        puts : list[dict[str, object]] | None
            Holder put windows of the same shape; default none.

        Raises
        ------
        ValueError
            If a window does not match the schema.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CallPutSchedule
        >>> CallPutSchedule().calls
        []
        """
        ...
    @staticmethod
    def from_json(json: str) -> CallPutSchedule:
        """
        Deserialize from the canonical JSON shape (``{"calls": [...], "puts": [...]}``).

        Parameters
        ----------
        json : str
            JSON object with ``calls`` and ``puts`` arrays.

        Returns
        -------
        CallPutSchedule
            The parsed schedule.

        Raises
        ------
        ValueError
            If ``json`` is malformed or has unknown fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import CallPutSchedule
        >>> CallPutSchedule.from_json('{"calls": [], "puts": []}').puts
        []
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to the canonical JSON shape.

        Returns
        -------
        str
            JSON accepted by :meth:`from_json` and :meth:`ConvertibleBondBuilder.call_put`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    @property
    def calls(self) -> list[dict[str, object]]:
        """
        Issuer call windows.

        Returns
        -------
        list[dict[str, object]]
            Serde dicts, in order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def puts(self) -> list[dict[str, object]]:
        """
        Holder put windows.

        Returns
        -------
        list[dict[str, object]]
            Serde dicts, in order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style rendering of the key economics, e.g. ``CallPutSchedule(calls=<1>, puts=<0>)``.

        Returns
        -------
        str
            ``CallPutSchedule(<field>=<value>, ...)``.

        Notes
        -----
        This method does not raise; it renders stored values.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...
