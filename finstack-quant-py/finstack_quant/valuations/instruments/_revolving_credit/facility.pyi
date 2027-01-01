"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/revolving_credit/facility.rs``."""

from __future__ import annotations

from decimal import Decimal

import datetime
from typing import Any
import pandas as pd
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.cashflows.builder import CashFlowSchedule, FloatingRateSpec
from finstack_quant.core.dates import BusinessDayConvention, DayCount, StubKind, Tenor
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.math import Compounding
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes, Bps, Rate
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant.valuations.instruments._term_loan import OidSchedule
from finstack_quant._wire.valuations import (
    CorporateBorrowingBaseSpec,
    DrawRepaySpec,
    InstrumentPricingOverrides,
    LetterOfCreditSpec,
    OidEirSpec,
    RevolverTermOutSpec,
    RevolvingCreditFees,
    ScenarioPricingOverrides,
)

class RevolvingCredit(_FactoryOnly):
    """
    Typed wrapper for the canonical Rust ``RevolvingCredit`` instrument.

    Construct via :meth:`RevolvingCredit.builder`, the
    :meth:`RevolvingCredit.example` preset or :meth:`RevolvingCredit.from_json`.
    Every public Rust field is readable as a property. Stochastic
    facilities support path capture through ``price_instrument`` with
    ``extras={"capture": {"paths": {"mode": "all"}}}``. Read
    ``result.capture.paths.path(path_id)["schedule"]`` for the complete
    contractual schedule of a retained trajectory, including fixing data.
    The ``bank_discounts`` field holds dated pathwise discount factors.
    :meth:`raw_cashflow_schedule` returns the contractual schedule for a
    deterministic facility and the path-averaged schedule for a stochastic
    facility. Instances are accepted directly by
    :func:`price_instrument` and :meth:`AssetPool.with_instruments`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import RevolvingCredit
    >>> facility = RevolvingCredit.example()
    >>> (facility.id, facility.is_stochastic)
    ('RCF-USD-3Y', False)
    """

    @staticmethod
    def builder() -> RevolvingCreditBuilder:
        """
        Create a fluent builder (mirrors Rust ``RevolvingCredit::builder()``).

        Returns
        -------
        RevolvingCreditBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RevolvingCredit
        >>> builder = RevolvingCredit.builder()
        >>> builder.id("RCF-1") is builder
        True
        """
        ...
    @staticmethod
    def example() -> RevolvingCredit:
        """
        Canonical example: USD 50M three-year SOFR + 250bp facility with USD 10M drawn and a scheduled draw and repayment (mirrors Rust ``RevolvingCredit::example``).

        Returns
        -------
        RevolvingCredit
            The example facility.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RevolvingCredit
        >>> RevolvingCredit.example().id
        'RCF-USD-3Y'
        """
        ...
    @staticmethod
    def from_json(json: str) -> RevolvingCredit:
        """
        Deserialize a validated facility from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"revolving_credit"`` payload. The UTF-8 input must not exceed
            16 MiB. Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        RevolvingCredit
            The validated facility represented by the payload.

        Raises
        ------
        ValueError
            If the input exceeds 16 MiB, is malformed, has an unsupported
            envelope schema, carries a type other than ``"revolving_credit"``,
            or fails facility validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RevolvingCredit
        >>> facility = RevolvingCredit.example()
        >>> RevolvingCredit.from_json(facility.to_json()).id == facility.id
        True
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Envelope accepted by :func:`price_instrument` and :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def to_dict(self) -> dict[str, Any]:
        """
        Serde form of the facility as a Python ``dict``.

        Returns
        -------
        dict[str, Any]
            Canonical serde shape of the Rust ``RevolvingCredit``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    def to_builder(self) -> RevolvingCreditBuilder:
        """
        Convert this revolving credit facility into an editable :class:`RevolvingCreditBuilder`.

        Returns
        -------
        RevolvingCreditBuilder
            Builder pre-populated with this facility's fields for incremental editing.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import RevolvingCredit
        >>> rc = RevolvingCredit.example().to_builder().id("RC-EDIT").build()
        >>> rc.id
        'RC-EDIT'
        """
        ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(RevolvingCredit.from_json, (json,))``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def raw_cashflow_schedule(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> CashFlowSchedule:
        """
        Cashflow schedule of the facility: contractual for a deterministic ``draw_repay_spec``, path-averaged for a stochastic one.

        Parameters
        ----------
        market : MarketContext
            Market context with the curves the schedule projects from.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Valuation date; flows are projected from this date.

        Returns
        -------
        CashFlowSchedule
            Dated interest, fee and principal flows from the lender's
            perspective (draws negative, repayments positive).

        Raises
        ------
        ValueError
            If the facility fails validation or the schedule cannot be built.
        KeyError
            If a required curve is missing from ``market``.
        """
        ...
    def oid_schedule(self) -> OidSchedule:
        """
        Compute the ratable amortization schedule for the facility's upfront fee.

        Mirrors Rust ``RevolvingCredit::oid_schedule``.

        Returns
        -------
        OidSchedule
            Amortization schedule supporting :meth:`OidSchedule.unamortized_before`
            and :meth:`OidSchedule.roll`.

        Raises
        ------
        ValueError
            If the upfront fee amount is not representable as ``Money``.
        """
        ...
    def weighted_average_cost_over_horizon(
        self,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        horizon_end: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> float:
        """
        Compute the annualized weighted-average facility cost over ``(as_of, horizon_end]``.

        Parameters
        ----------
        market : MarketContext
            Market context supplying forward curves and fixings for floating rates.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            State cut date strictly before ``horizon_end`` and facility maturity.
        horizon_end : datetime.date | datetime.datetime | pd.Timestamp | str
            Reporting horizon end date satisfying ``as_of < horizon_end <= maturity``.

        Returns
        -------
        float
            Annualized weighted-average cost as a decimal rate.

        Raises
        ------
        ValueError
            If commitment is non-positive, ``horizon_end`` is outside ``(as_of, maturity]``,
            or fee/rate evaluation fails.
        KeyError
            If required market curves or fixings are missing.
        """
        ...
    def facility_fee_bp_at(
        self,
        date: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> float:
        """
        Evaluate the contractual facility fee rate in basis points on ``date``.

        Parameters
        ----------
        date : datetime.date | datetime.datetime | pd.Timestamp | str
            Observation date.

        Returns
        -------
        float
            Annualized facility fee in basis points.

        Raises
        ------
        ValueError
            If ``date`` is malformed or the fee schedule fails validation.
        """
        ...
    def lc_fee_bp_at(
        self,
        date: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> float:
        """
        Evaluate the letter-of-credit fee rate in basis points on ``date``.

        Parameters
        ----------
        date : datetime.date | datetime.datetime | pd.Timestamp | str
            Observation date.

        Returns
        -------
        float
            Annualized LC fee in basis points (``0.0`` when no LC sub-facility is configured).

        Raises
        ------
        ValueError
            If ``date`` is malformed or the LC fee schedule fails validation.
        """
        ...
    def lc_outstanding_at(
        self,
        date: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> Money:
        """
        Evaluate the outstanding letter-of-credit balance on ``date``.

        Parameters
        ----------
        date : datetime.date | datetime.datetime | pd.Timestamp | str
            Observation date.

        Returns
        -------
        Money
            Outstanding LC balance in the commitment currency (zero when no LC sub-facility is configured).

        Raises
        ------
        ValueError
            If ``date`` is malformed or LC balance evaluation fails.
        """
        ...
    def market_dependencies(self) -> dict[str, Any]:
        """
        Market-data dependencies (curves, fixings) as a dict.

        Returns
        -------
        dict[str, Any]
            Serde form of the Rust ``MarketDependencies``.

        Raises
        ------
        ValueError
            If the instrument cannot enumerate its dependencies.
        """
        ...
    @property
    def id(self) -> str:
        """
        Instrument identifier.

        Returns
        -------
        str
            Stable identifier.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def commitment(self) -> Money:
        """
        Total committed amount.

        Returns
        -------
        Money
            Currency-tagged commitment.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def drawn(self) -> Money:
        """
        Drawn balance at the simulation anchor (the later of the commitment and valuation dates), in both deterministic and stochastic mode.

        Returns
        -------
        Money
            Currency-tagged drawn balance.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def issue_date(self) -> datetime.date:
        """
        Date the facility becomes available.

        Returns
        -------
        datetime.date
            The commitment date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def maturity(self) -> datetime.date:
        """
        Expiry of the commitment.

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
    def rate(self) -> Decimal | FloatingRateSpec:
        """
        Coupon: the decimal of a fixed rate, or the floating-rate terms.

        Returns
        -------
        Decimal | FloatingRateSpec
            The annual decimal rate of a fixed facility (``0.06`` is 6%), or
            the typed index, spread, floor, cap and reset terms of a floating
            one. Either value can be passed back to
            :meth:`RevolvingCreditBuilder.rate`.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def day_count(self) -> DayCount:
        """
        Interest accrual day count.

        Returns
        -------
        DayCount
            The accrual convention.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def yield_basis(self) -> str:
        """
        Annual basis of the yield quotes and effective-interest-rate accretion.

        Separate from the accrual ``day_count`` (resolution O11): yields to
        maturity, call and worst are effective annual rates on this basis.

        Returns
        -------
        str
            ``"act_365f"`` or ``"act_360"``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    @property
    def frequency(self) -> Tenor:
        """
        Payment frequency for interest and fees.

        Returns
        -------
        Tenor
            The payment tenor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def reset_frequency(self) -> Tenor | None:
        """
        Contractual term-index reset cadence of this facility.

        Returns
        -------
        Tenor | None
            Independent reset tenor or None for one reset per payment period.

        Notes
        -----
        This accessor does not raise. It returns the stored reset cadence.
        """
        ...
    @property
    def quote_compounding(self) -> Compounding:
        """
        Quote compounding of the discount margin and z-spread.

        Shared by pricing, quote inversion and CS01; stated independently of
        the payment frequency, never derived from it.

        Returns
        -------
        Compounding
            Typed compounding convention for the facility's spread quotes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def fees(self) -> RevolvingCreditFees:
        """
        Fee structure as its serde ``dict`` (including dated ``steps``).

        Returns
        -------
        RevolvingCreditFees
            ``upfront_fee``, ``commitment_fee_tiers``, ``usage_fee_tiers``,
            ``facility_fee_bp`` and ``steps``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    @property
    def commitment_steps(self) -> list[dict[str, Any]]:
        """
        Scheduled commitment changes as serde ``dict`` rows (``date``, ``amount``, ``reduction_fee_bp``); empty when the commitment is flat.

        Returns
        -------
        list[dict[str, Any]]
            One row per commitment step, in date order.

        Raises
        ------
        ValueError
            If the rows cannot be serialized.
        """
        ...
    @property
    def margin_steps(self) -> list[dict[str, Any]]:
        """
        Dated margin steps as serde ``dict`` rows (``date``, ``delta_bp``); empty when the margin is flat.

        Returns
        -------
        list[dict[str, Any]]
            One row per margin step, in date order.

        Raises
        ------
        ValueError
            If the rows cannot be serialized.
        """
        ...
    @property
    def scheduled_fees(self) -> list[dict[str, Any]]:
        """
        Dated fixed fees as serde ``dict`` rows (``date``, ``amount``); empty when none are scheduled.

        Returns
        -------
        list[dict[str, Any]]
            One row per scheduled fee, in date order.

        Raises
        ------
        ValueError
            If the rows cannot be serialized.
        """
        ...
    @property
    def oid_eir(self) -> dict[str, Any] | None:
        """
        Effective-interest-rate fee-eligibility spec (``{"integral_fees": [...]}``), or ``None`` when no integral fees are elected.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``OidEirSpec`` dictionary, or ``None``.

        Raises
        ------
        ValueError
            If the spec cannot be serialized.
        """
        ...
    @property
    def lc(self) -> dict[str, Any] | None:
        """
        Letter-of-credit sub-facility as its serde ``dict`` (``sublimit``, ``outstanding``, ``events``, ``fee_bp``, ``fronting_fee_bp``, ``leq``), or ``None`` without an LC sublimit.

        Returns
        -------
        dict[str, Any] | None
            The LC sub-facility, or ``None``.

        Raises
        ------
        ValueError
            If the spec cannot be serialized.
        """
        ...
    @property
    def borrowing_base(self) -> dict[str, Any] | None:
        """
        Optional corporate ABL borrowing-base specification (``schedule`` or ``collateral``), or ``None`` when unconstrained by a borrowing base.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``CorporateBorrowingBaseSpec``, or ``None``.

        Raises
        ------
        ValueError
            If the spec cannot be serialized.
        """
        ...
    @property
    def overadvance_policy(self) -> str:
        """
        Policy applied when a commitment step-down, borrowing-base contraction, or LC issuance exceeds the effective limit.

        Returns
        -------
        str
            ``"error"`` (default) or ``"auto_paydown"``.

        Raises
        ------
        ValueError
            If the policy cannot be serialized.
        """
        ...
    @property
    def term_out(self) -> dict[str, Any] | None:
        """
        Optional term-out conversion specification (``conversion_date``, ``amortization``, ``term_out_fee_bp``, ``term_out_margin_step_bp``), or ``None``.

        Returns
        -------
        dict[str, Any] | None
            Serialized ``RevolverTermOutSpec``, or ``None``.

        Raises
        ------
        ValueError
            If the spec cannot be serialized.
        """
        ...
    @property
    def draw_repay_spec(self) -> DrawRepaySpec:
        """
        Draw/repay specification as its serde ``dict``.

        Returns
        -------
        DrawRepaySpec
            ``{"deterministic": [...]}`` or ``{"stochastic": {...}}``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    @property
    def is_stochastic(self) -> bool:
        """
        Whether utilization is simulated (stochastic ``draw_repay_spec``).

        Returns
        -------
        bool
            ``True`` for a stochastic facility.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def discount_curve_id(self) -> str:
        """
        Discount curve identifier.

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
        Credit (hazard) curve identifier, or ``None``.

        Returns
        -------
        str | None
            The curve id when the facility carries credit risk.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def recovery_rate(self) -> float:
        """
        Recovery rate on default, as a decimal in ``[0, 1]``.

        Returns
        -------
        float
            The recovery fraction.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def leq(self) -> float:
        """
        Loan-equivalent exposure: fraction of the undrawn commitment drawn at default, as a decimal in ``[0, 1]``.

        Returns
        -------
        float
            The loan-equivalent exposure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def stub(self) -> StubKind:
        """
        Stub rule for schedule generation.

        Returns
        -------
        StubKind
            The stub kind.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def business_day_convention(self) -> str:
        """
        Business-day convention applied to payment dates (serde string, e.g. ``"modified_following"``).

        Returns
        -------
        str
            ``"modified_following"`` unless overridden.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def calendar_id(self) -> str | None:
        """
        Holiday calendar identifier used for payment, fixing and settlement rolls, or ``None`` for weekends only.

        Returns
        -------
        str | None
            The calendar identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def payment_lag_days(self) -> int:
        """
        Business days between an accrual end and its payment date.

        Returns
        -------
        int
            The payment lag; ``0`` pays on the adjusted accrual end.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def settlement_days(self) -> int:
        """
        Business days from the valuation date to the settlement date used by quote metrics.

        Returns
        -------
        int
            The settlement lag; ``0`` settles on the valuation date.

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
        Scenario-selection attributes.

        Returns
        -------
        Attributes
            The attribute map.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def default_model(self) -> str:
        """
        Default pricing model key from the ``Instrument`` trait.

        Returns
        -------
        str
            The model key.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expiry(self) -> datetime.date | None:
        """
        Expiry date exposed by the ``Instrument`` trait, or ``None``.

        Returns
        -------
        datetime.date | None
            The expiry date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class RevolvingCreditBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`RevolvingCredit`; wraps the Rust
    ``FinancialBuilder`` output one setter for one setter.

    Builders are consumed by ``build()``; create a new builder per facility.
    Required fields: ``id``, ``commitment``, ``drawn``,
    ``issue_date``, ``maturity``, ``rate``, ``day_count``,
    ``frequency``, ``fees``, ``draw_repay_spec``,
    ``discount_curve_id`` and ``recovery_rate``. Nested specs accept a
    ``dict`` in the Rust serde shape.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import RevolvingCredit
    >>> facility = (
    ...     RevolvingCredit
    ...     .builder()
    ...     .id("RCF-1")
    ...     .commitment(Money(50_000_000.0, Currency("USD")))
    ...     .drawn(Money(10_000_000.0, Currency("USD")))
    ...     .issue_date(datetime.date(2024, 1, 15))
    ...     .maturity(datetime.date(2027, 1, 15))
    ...     .rate(0.06)
    ...     .day_count("act_360")
    ...     .business_day_convention("modified_following")
    ...     .yield_basis("act_360")
    ...     .frequency("3M")
    ...     .fees({
    ...         "commitment_fee_tiers": [{"threshold": "0", "bp": "25"}],
    ...         "usage_fee_tiers": [{"threshold": "0", "bp": "10"}],
    ...         "facility_fee_bp": 5.0,
    ...     })
    ...     .draw_repay_spec({"deterministic": []})
    ...     .discount_curve_id("USD-OIS")
    ...     .recovery_rate(0.4)
    ...     .quote_compounding("quarterly")
    ...     .build()
    ... )
    >>> facility.is_stochastic
    False
    """

    def id(self, value: str) -> RevolvingCreditBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Unique identifier for the facility.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def commitment(self, value: Money) -> RevolvingCreditBuilder:
        """
        Set the total commitment.

        Parameters
        ----------
        value : Money
            Total commitment, in the facility currency.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        TypeError
            If ``value`` is not a ``finstack_quant.core.money.Money``.
        """
        ...
    def drawn(self, value: Money) -> RevolvingCreditBuilder:
        """
        Set the drawn balance at the simulation anchor, the later of the commitment date and the valuation date, in both modes. Deterministic draw/repay events must be dated after that anchor.

        Parameters
        ----------
        value : Money
            Drawn balance, in the facility currency.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        TypeError
            If ``value`` is not a ``finstack_quant.core.money.Money``.
        """
        ...
    def issue_date(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> RevolvingCreditBuilder:
        """
        Set the date the facility becomes available.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Commitment date (ISO 8601 strings accepted).

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If ``value`` is not a date or the builder was already consumed.
        """
        ...
    def maturity(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> RevolvingCreditBuilder:
        """
        Set the expiry of the commitment.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Maturity date (ISO 8601 strings accepted).

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If ``value`` is not a date or the builder was already consumed.
        """
        ...
    def rate(self, value: Decimal | float | Rate | Bps | FloatingRateSpec | dict[str, Any]) -> RevolvingCreditBuilder:
        """
        Set the facility coupon.

        Parameters
        ----------
        value : Decimal | float | Rate | Bps | FloatingRateSpec | dict[str, Any]
            A bare decimal, ``Rate`` or ``Bps`` builds a fixed rate (``0.06`` = 6%); a
            ``FloatingRateSpec`` a floating rate; a ``dict`` in the ``RateSpec`` serde shape
            (``{"fixed": {"rate": "0.06"}}`` or ``{"floating": {...}}`` with a
            ``FloatingRateSpec``) is used verbatim.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the spec does not match the serde shape or the builder was
            already consumed.
        TypeError
            If ``value`` has an unsupported type, including a string containing
            a label or JSON text.
        """
        ...
    def day_count(self, value: DayCount | str) -> RevolvingCreditBuilder:
        """
        Set the interest accrual day count.

        Parameters
        ----------
        value : DayCount | str
            Day count object or serde name (``"act_360"``, ``"act_365f"``,
            ``"30_360"``, ...).

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the name is unknown or the builder was already consumed.
        TypeError
            If ``value`` is neither ``DayCount`` nor ``str``.
        """
        ...
    def yield_basis(self, value: str) -> RevolvingCreditBuilder:
        """
        Set the required annual basis of yield quotes and EIR accretion.

        The basis is independent of the accrual day count (resolution O11);
        there is no default, so ``build()`` raises until it is set.

        Parameters
        ----------
        value : str
            ``"act_365f"`` or ``"act_360"``.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If ``value`` is not a supported basis or the builder was already
            consumed by ``build()``.
        """
        ...
    def quote_compounding(self, value: Compounding | str) -> RevolvingCreditBuilder:
        """
        Set the quote compounding of the discount margin and z-spread (required).

        Parameters
        ----------
        value : Compounding | str
            :class:`Compounding` instance or label (``"continuous"``,
            ``"simple"``, ``"semi_annual"``, ``"quarterly"``, ``"monthly"`` or
            ``"periodic(n)"``); stated independently of the payment frequency.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the label is unknown or the builder was already consumed by ``build()``.
        """
        ...
    def frequency(self, value: Tenor | str) -> RevolvingCreditBuilder:
        """
        Set the payment frequency for interest and fees.

        Parameters
        ----------
        value : Tenor | str
            Tenor object or string such as ``"3M"``.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the tenor cannot be parsed or the builder was already consumed.
        TypeError
            If ``value`` is neither ``Tenor`` nor ``str``.
        """
        ...
    def reset_frequency(self, value: Tenor | str | None) -> RevolvingCreditBuilder:
        """
        Set the facility's term-index reset cadence independently of interest payments.

        Parameters
        ----------
        value : Tenor | str | None
            Reset tenor such as "3M", or None for one reset per payment period.

        Returns
        -------
        RevolvingCreditBuilder
            This builder with the reset schedule updated.

        Raises
        ------
        ValueError
            If the tenor is invalid or the builder was already consumed.
        TypeError
            If a supplied tenor is neither a Tenor nor a string.
        """
        ...
    def fees(self, value: RevolvingCreditFees) -> RevolvingCreditBuilder:
        """
        Set the fee structure from its serde shape.

        Parameters
        ----------
        value : RevolvingCreditFees
            ``RevolvingCreditFees`` as a ``dict``
            (``upfront_fee`` as ``None``, ``{"amount": Money-dict}`` or
            ``{"fraction_of_commitment": 0.02}``; ``commitment_fee_tiers``,
            ``usage_fee_tiers``, ``facility_fee_bp`` and the dated ``steps`` list of
            ``{"date", "commitment_delta_bp", "usage_delta_bp",
            "facility_delta_bp"}`` rows).

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the spec does not match the serde shape or the builder was
            already consumed.
        """
        ...
    def commitment_steps(self, value: list[dict[str, Any]]) -> RevolvingCreditBuilder:
        """
        Set the scheduled commitment changes.

        Parameters
        ----------
        value : list[dict[str, Any]]
            Rows of ``{"date": "YYYY-MM-DD", "amount": Money-dict,
            "reduction_fee_bp": str}`` (a ``list`` of dicts),
            each the commitment in force from its date; ``reduction_fee_bp`` is
            the one-off reduction fee on a step down, a decimal string in basis
            points of the reduced amount (default ``"0"``). Dates must
            be strictly increasing, after the commitment date and on or before
            maturity.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If a row does not match the serde shape or the builder was
            already consumed; ordering and feasibility fail at ``build()``.
        """
        ...
    def scheduled_fees(self, value: list[dict[str, Any]]) -> RevolvingCreditBuilder:
        """
        Set the dated fixed fees (amendment, waiver, extension, consent).

        Parameters
        ----------
        value : list[dict[str, Any]]
            Rows of ``{"date": "YYYY-MM-DD", "amount": Money-dict}`` (a ``list`` of dicts), each paid on its date. Dates
            must lie after the commitment date and on or before maturity.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If a row does not match the serde shape or the builder was
            already consumed; date and sign checks fail at ``build()``.
        """
        ...
    def oid_eir(self, value: OidEirSpec | None) -> RevolvingCreditBuilder:
        """
        Set the effective-interest-rate fee-eligibility specification.

        Parameters
        ----------
        value : OidEirSpec | None
            ``{"integral_fees": [...]}`` listing fee categories integral to the
            effective interest rate, or ``None`` to omit.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the spec does not match the serde shape or the builder was
            already consumed.
        """
        ...
    def lc(self, value: LetterOfCreditSpec | None) -> RevolvingCreditBuilder:
        """
        Set the letter-of-credit sub-facility.

        Parameters
        ----------
        value : LetterOfCreditSpec | None
            ``LetterOfCreditSpec`` as a ``dict`` with
            ``sublimit`` and ``outstanding`` (Money dicts), ``events`` (rows
            of ``{"date", "amount", "is_issue"}``), ``fee_bp`` (``None``
            accrues the floating margin), ``fronting_fee_bp`` and ``leq`` (the
            fraction of the LC face drawn at default). ``None`` removes the
            sublimit.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the spec does not match the serde shape or the builder was
            already consumed; sublimit and capacity checks fail at ``build()``.
        """
        ...
    def borrowing_base(self, value: CorporateBorrowingBaseSpec | None) -> RevolvingCreditBuilder:
        """
        Set (or clear) the corporate ABL borrowing-base cap specification.

        Parameters
        ----------
        value : CorporateBorrowingBaseSpec | None
            Serialized ``CorporateBorrowingBaseSpec`` (``{"type": "schedule",
            "caps": [...]}`` or ``{"type": "collateral", "categories": [...],
            "reserves": [...], "balance_updates": [...]}``), or ``None`` to
            remove the borrowing base.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the spec does not match the serde shape or the builder was
            already consumed; ordering and capacity checks fail at ``build()``.
        """
        ...
    def overadvance_policy(self, value: str) -> RevolvingCreditBuilder:
        """
        Set the policy applied when a commitment step-down, borrowing-base
        contraction, or LC issuance exceeds the effective limit.

        Parameters
        ----------
        value : str
            ``"error"`` (default; reject overadvances) or ``"auto_paydown"``
            (automatically emit a mandatory ``PrePayment`` cure flow on the
            overadvance date).

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If ``value`` is not a supported policy or the builder was already
            consumed.
        """
        ...
    def term_out(self, value: RevolverTermOutSpec | None) -> RevolvingCreditBuilder:
        """
        Set (or clear) the term-out conversion specification.

        Parameters
        ----------
        value : RevolverTermOutSpec | None
            Serialized ``RevolverTermOutSpec`` (``conversion_date``,
            ``amortization``, optional ``term_out_fee_bp`` and
            ``term_out_margin_step_bp``), or ``None`` to remove term-out
            conversion.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the spec does not match the serde shape or the builder was
            already consumed; horizon and amortization checks fail at
            ``build()``.
        """
        ...
    def margin_steps(self, value: list[dict[str, Any]]) -> RevolvingCreditBuilder:
        """
        Set the dated margin steps.

        Parameters
        ----------
        value : list[dict[str, Any]]
            Rows of ``{"date": "YYYY-MM-DD", "delta_bp": str}`` (a decimal
            string in basis points; a ``list`` of
            dicts); each delta shifts the floating spread or
            the fixed rate from its date, cumulatively. Dates must be strictly
            increasing and strictly inside the facility life.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If a row does not match the serde shape or the builder was
            already consumed; ordering fails at ``build()``.
        """
        ...
    def draw_repay_spec(self, value: DrawRepaySpec) -> RevolvingCreditBuilder:
        """
        Set the draw/repay specification from its serde shape.

        Parameters
        ----------
        value : DrawRepaySpec
            ``DrawRepaySpec`` as a ``dict``:
            ``{"deterministic": [{"date": ..., "amount": Money, "is_draw": bool}, ...]}``
            or ``{"stochastic": {"utilization_process": {...}, "mc_config": ...}}``.
            The estimator count, antithetic flag and seed label come from
            ``instrument_pricing_overrides.model_config`` (``mc_paths``,
            ``mc_antithetic``, ``mc_seed_scenario``).

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the spec does not match the serde shape or the builder was
            already consumed.
        """
        ...
    def discount_curve_id(self, value: str) -> RevolvingCreditBuilder:
        """
        Set the discount curve identifier.

        Parameters
        ----------
        value : str
            Discount curve id in the market context.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        """
        ...
    def credit_curve_id(self, value: str | None) -> RevolvingCreditBuilder:
        """
        Set (or clear) the credit curve identifier.

        Parameters
        ----------
        value : str | None
            Hazard curve ID for survival weighting. A stochastic facility with
            a credit curve uses market-anchored spreads on that ACT/365F curve.
            With ``None``, an explicit spread process can still model default.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        """
        ...
    def recovery_rate(self, value: float) -> RevolvingCreditBuilder:
        """
        Set the recovery rate on default.

        Parameters
        ----------
        value : float
            Recovery fraction as a decimal in ``[0, 1]``. Converting spreads to
            default intensities requires recovery strictly below one.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        """
        ...
    def leq(self, value: float) -> RevolvingCreditBuilder:
        """
        Set the loan-equivalent exposure drawn at default.

        Parameters
        ----------
        value : float
            Fraction of the undrawn commitment assumed drawn at default, as a
            decimal in ``[0, 1]`` (default ``0.0``).

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        """
        ...
    def stub(self, value: StubKind | str) -> RevolvingCreditBuilder:
        """
        Set the stub rule for schedule generation.

        Parameters
        ----------
        value : StubKind | str
            Stub kind object or serde name (``"short_front"``, ``"short_back"``,
            ``"long_front"``, ``"long_back"``, ``"none"``); default
            ``"short_front"``.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the name is unknown or the builder was already consumed.
        TypeError
            If ``value`` is neither ``StubKind`` nor ``str``.
        """
        ...
    def business_day_convention(self, value: BusinessDayConvention | str) -> RevolvingCreditBuilder:
        """
        Set the business-day convention for payment dates.

        Parameters
        ----------
        value : BusinessDayConvention | str
            Convention object or serde name (``"modified_following"``,
            ``"following"``, ``"preceding"``, ...); default
            ``"modified_following"``. Accrual boundaries stay unadjusted.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the name is unknown or the builder was already consumed.
        TypeError
            If ``value`` is neither ``BusinessDayConvention`` nor ``str``.
        """
        ...
    def calendar_id(self, value: str | None) -> RevolvingCreditBuilder:
        """
        Set the holiday calendar used for payment, fixing and settlement rolls.

        Parameters
        ----------
        value : str | None
            Calendar identifier such as ``"usny"``; ``None`` (the default)
            adjusts for weekends only. An unknown identifier fails at
            ``build()``.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        """
        ...
    def payment_lag_days(self, value: int) -> RevolvingCreditBuilder:
        """
        Set the payment lag in business days after each accrual end.

        Parameters
        ----------
        value : int
            Business days on the facility calendar; ``0`` (the default) pays
            on the adjusted accrual end.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        """
        ...
    def settlement_days(self, value: int) -> RevolvingCreditBuilder:
        """
        Set the settlement lag used by quote metrics.

        Parameters
        ----------
        value : int
            Business days from the valuation date to settlement; ``0`` (the
            default) settles on the valuation date. The base present value is
            always anchored at the valuation date.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> RevolvingCreditBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> RevolvingCreditBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> RevolvingCreditBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> RevolvingCreditBuilder:
        """
        Set scenario-selection attributes.

        Parameters
        ----------
        value : Attributes | dict | None
            Attribute bag: an ``Attributes`` or its serde ``dict`` form
            (``{"tags": [...], "meta": {...}}``, as ``to_dict()`` returns it);
            ``None`` clears it.

        Returns
        -------
        RevolvingCreditBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed.
        TypeError
            If ``value`` is neither ``Attributes``, a ``dict`` nor ``None``.
        ValueError
            If the ``dict`` has a key other than ``tags`` / ``meta`` or a non-string tag or value.
        """
        ...
    def build(self) -> RevolvingCredit:
        """
        Consume the builder and validate the facility.

        Returns
        -------
        RevolvingCredit
            The validated facility.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names every missing field), or the facility fails validation.
        """
        ...
