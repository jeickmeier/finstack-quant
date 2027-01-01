"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/term_loan.rs``."""

from __future__ import annotations

from decimal import Decimal

from finstack_quant._factory_only import _FactoryOnly
import datetime
from typing import Any, Literal
import pandas as pd
from finstack_quant.cashflows.builder import CashFlowSchedule, FloatingRateSpec
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, StubKind, Tenor
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.math import Compounding
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes, Rate
from finstack_quant.valuations.instruments._pricing import MetricPricingOverrides
from finstack_quant._wire.valuations import (
    DdtlSpec,
    InstrumentPricingOverrides,
    LoanCallSchedule,
    OidEirSpec,
    ScenarioPricingOverrides,
    TermLoanCovenantEvents,
    UpfrontFee,
)

class OidSchedule(_FactoryOnly):
    """
    Contractual amortization schedule of original issue discount and one-time fees.

    Returned by :meth:`TermLoan.oid_schedule` and
    :meth:`RevolvingCredit.oid_schedule`. Tracks unamortized balances on the
    contractual effective-interest or ratable path.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import RevolvingCredit
    >>> schedule = RevolvingCredit.example().oid_schedule()
    >>> schedule.unamortized_before("2024-06-30").amount
    0.0
    """

    def unamortized_before(
        self,
        date: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> Money:
        """
        Return the contractual unamortized balance carried into ``date``.

        Parameters
        ----------
        date : datetime.date | datetime.datetime | pd.Timestamp | str
            Date to inspect before any discount paid on that date.

        Returns
        -------
        Money
            Unamortized balance in the schedule's currency.

        Raises
        ------
        ValueError
            If ``date`` is malformed or the amount is not representable as ``Money``.
        """
        ...
    def roll(
        self,
        opening: Money,
        start: datetime.date | datetime.datetime | pd.Timestamp | str,
        end: datetime.date | datetime.datetime | pd.Timestamp | str,
    ) -> dict[str, Money]:
        """
        Carry an unamortized balance across the half-open interval ``[start, end)``.

        Parameters
        ----------
        opening : Money
            Balance carried into ``start``, net of prior write-offs, in the
            schedule's currency.
        start : datetime.date | datetime.datetime | pd.Timestamp | str
            Inclusive start date; discount paid on this date is included.
        end : datetime.date | datetime.datetime | pd.Timestamp | str
            Exclusive end date; discount paid on this date is excluded.

        Returns
        -------
        dict[str, Money]
            Mapping with ``"paid"`` (discount/fees paid in the interval) and
            ``"closing"`` (unamortized balance carried into ``end``).

        Raises
        ------
        ValueError
            If a date is malformed, currencies mismatch, or an amount is not
            representable as ``Money``.
        """
        ...

class TermLoan(_FactoryOnly):
    """
    Typed wrapper for the canonical Rust ``TermLoan`` instrument.

    Construct via :meth:`TermLoan.builder` (a bare decimal ``rate`` builds a
    fixed-rate loan; a serde ``dict`` builds a floating one), the
    ``TermLoan.example*`` presets or :meth:`TermLoan.from_json`. Every
    public Rust field is readable as a property.
    Instances are accepted directly by :func:`price_instrument` and
    :func:`instrument_cashflows`.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import TermLoan
    >>> loan = TermLoan.example()
    >>> (loan.id, loan.rate)
    ('TERM-LOAN-USD-5Y', Decimal('0.06'))
    """

    @staticmethod
    def builder() -> TermLoanBuilder:
        """
        Create a fluent builder (mirrors Rust ``TermLoan::builder()``).

        Returns
        -------
        TermLoanBuilder
            A builder with fluent, consuming setter methods.

        Notes
        -----
        This factory does not raise; it returns an empty builder.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import TermLoan
        >>> builder = TermLoan.builder()
        >>> builder.id("EXAMPLE") is builder
        True
        """
        ...
    @staticmethod
    def example() -> TermLoan:
        """
        Canonical example: 5-year USD 6% quarterly Act/360 loan with 2.5% per-period amortization (mirrors Rust ``TermLoan::example``).

        Returns
        -------
        TermLoan
            The example loan.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import TermLoan
        >>> TermLoan.example().id
        'TERM-LOAN-USD-5Y'
        """
        ...
    @staticmethod
    def example_floating_with_ddtl() -> TermLoan:
        """
        Canonical example: 7-year USD SOFR + 400bp leveraged loan with a delayed-draw commitment and a 0% floor (mirrors Rust ``TermLoan::example_floating_with_ddtl``).

        Returns
        -------
        TermLoan
            The example loan.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import TermLoan
        >>> TermLoan.example_floating_with_ddtl().ddtl is not None
        True
        """
        ...
    @staticmethod
    def example_callable() -> TermLoan:
        """
        Canonical example: loan carrying a prepayment (call) schedule (mirrors Rust ``TermLoan::example_callable``).

        Returns
        -------
        TermLoan
            The example loan.

        Raises
        ------
        ValueError
            If construction fails (should not occur).

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import TermLoan
        >>> TermLoan.example_callable().call_schedule is not None
        True
        """
        ...
    def oid_schedule(self, schedule: CashFlowSchedule) -> OidSchedule:
        """
        Compute the effective-interest amortization schedule for OID and one-time fees.

        Mirrors Rust ``TermLoan::oid_schedule``.

        Parameters
        ----------
        schedule : CashFlowSchedule
            Full contractual schedule in the lender's perspective, without later
            prepayments.

        Returns
        -------
        OidSchedule
            Amortization schedule supporting :meth:`OidSchedule.unamortized_before`
            and :meth:`OidSchedule.roll`.

        Raises
        ------
        ValueError
            If the schedule has no effective rate or an amount is not representable.
        """
        ...
    def prepayment_price(
        self,
        schedule: CashFlowSchedule,
        market: MarketContext,
        exercise: datetime.date | datetime.datetime | pd.Timestamp | str,
        purpose: Literal["ordinary", "refinancing"],
    ) -> float | None:
        """
        Compute the clean prepayment price as a fraction of par on ``exercise``.

        Mirrors Rust ``TermLoan::prepayment_price``.

        Parameters
        ----------
        schedule : CashFlowSchedule
            Full contractual cashflow schedule of the loan.
        market : MarketContext
            Market context supplying any make-whole reference curve.
        exercise : datetime.date | datetime.datetime | pd.Timestamp | str
            Prepayment date.
        purpose : Literal["ordinary", "refinancing"]
            Whether repayment is from borrower cash (``"ordinary"``) or new debt
            that triggers soft-call protection (``"refinancing"``).

        Returns
        -------
        float | None
            Clean prepayment price as a fraction of par (e.g. ``1.01`` for 101%),
            or ``None`` during a non-call period.

        Raises
        ------
        KeyError
            If a required make-whole reference curve is missing from ``market``.
        ValueError
            If ``purpose`` or ``exercise`` is invalid, or the reference curve
            starts after ``exercise``.
        """
        ...
    def evaluate_ytw(
        self,
        schedule: CashFlowSchedule,
        market: MarketContext,
        as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
        target_price: Money,
    ) -> dict[str, Any]:
        """Evaluate every exercisable call and maturity workout branch for Yield-to-Worst.

        Parameters
        ----------
        schedule : CashFlowSchedule
            Full internal cashflow schedule with historical fixings applied.
        market : MarketContext
            Market context holding reference curves for make-whole calls.
        as_of : datetime.date | datetime.datetime | pd.Timestamp | str
            Trade/valuation date used to resolve settlement.
        target_price : Money
            Dirty purchase price at settlement in the loan currency.

        Returns
        -------
        dict[str, Any]
            Serialized ``TermLoanYtwResult`` dictionary containing the worst
            yield, workout kind/date, and all evaluated workout candidates.

        Raises
        ------
        ValueError
            If any workout branch fails validation or no finite workout exists.
        KeyError
            If required market curves are missing from ``market``.
        """
        ...
    @staticmethod
    def from_json(json: str) -> TermLoan:
        """
        Deserialize a validated TermLoan from its canonical v1 envelope.

        Parameters
        ----------
        json : str
            A ``finstack_quant.instrument/1`` envelope containing an exact
            ``"term_loan"`` payload. The UTF-8 input must not exceed 16 MiB.
            Bare payloads and cross-type coercion are rejected.

        Returns
        -------
        TermLoan
            The validated instrument.

        Raises
        ------
        ValueError
            If input exceeds 16 MiB, is malformed, uses an unsupported
            envelope schema, carries another type, or fails validation.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import TermLoan
        >>> TermLoan.from_json(TermLoan.example().to_json()).id
        'TERM-LOAN-USD-5Y'
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to a canonical ``finstack_quant.instrument/1`` envelope.

        Returns
        -------
        str
            Canonical instrument envelope accepted by :func:`price_instrument`
            and :meth:`TermLoan.from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def to_dict(self) -> dict[str, object]:
        """
        Serde form of the loan spec as a plain Python ``dict``.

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
    def to_builder(self) -> TermLoanBuilder:
        """
        Convert this term loan into an editable :class:`TermLoanBuilder`.

        Returns
        -------
        TermLoanBuilder
            Builder pre-populated with this loan's fields for incremental editing.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import TermLoan
        >>> tl = TermLoan.example().to_builder().id("TL-EDIT").build()
        >>> tl.id
        'TL-EDIT'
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
    def currency(self) -> str:
        """
        Currency the loan is denominated in.

        Returns
        -------
        str
            ISO-4217 currency code such as ``"USD"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def notional_limit(self) -> Money:
        """
        Committed notional (facility limit).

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
    def issue_date(self) -> datetime.date:
        """
        Issue / funding date.

        Returns
        -------
        datetime.date
            The issue date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def maturity(self) -> datetime.date:
        """
        Maturity (final redemption) date.

        Returns
        -------
        datetime.date
            The contractual maturity date.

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
            The annual decimal rate of a fixed loan (``0.06`` is 6%), or the
            typed index, spread, floor, cap and reset terms of a floating one.
            Either value can be passed back to :meth:`TermLoanBuilder.rate`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def frequency(self) -> Tenor:
        """
        Coupon and fee payment frequency. A simple floating loan can reset several times
        within one payment period and settles the accrued interest together.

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
        Contractual term-index reset cadence of this loan.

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
        Quote compounding of the discount margin, z-spread and OAS.

        Shared by pricing, quote inversion and CS01; stated independently of
        the payment frequency, never derived from it.

        Returns
        -------
        Compounding
            Typed compounding convention for the loan's spread quotes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def day_count(self) -> DayCount:
        """
        Accrual day-count convention.

        Returns
        -------
        DayCount
            The day count.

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
    def business_day_convention(self) -> str:
        """
        Business day convention (serde string).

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
        Holiday calendar identifier.

        Returns
        -------
        str | None
            Calendar id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def stub(self) -> StubKind:
        """
        Stub-period handling rule for the schedule.

        Returns
        -------
        StubKind
            The ``StubKind`` variant (``NONE``, ``SHORT_FRONT``, ...).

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
            Curve id used for discounting.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def credit_curve_id(self) -> str | None:
        """
        Hazard curve identifier.

        Returns
        -------
        str | None
            Curve id, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def amortization(self) -> str | dict[str, object]:
        """
        Amortization specification in serde form.

        Returns
        -------
        str | dict[str, object]
            ``"none"``, ``{"percent_of_remaining_per_period": {"fraction": "0.025"}}``, ``{"linear_between": {...}}``, ...

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def prepayment_application_order(self) -> str:
        """
        How unscheduled prepayments reduce future scheduled amortization installments.

        Returns
        -------
        str
            ``"inverse_order"`` (default), ``"pro_rata"``, or ``"forward_order"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def coupon_type(self) -> str:
        """
        Coupon type (serde string).

        Returns
        -------
        str
            ``"cash"``, ``"pik"``, ...

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def upfront_fee(self) -> dict[str, object] | None:
        """
        Upfront (arrangement or OID) fee paid on the issue date.

        Returns
        -------
        dict[str, object] | None
            ``UpfrontFee`` serde dict (``{"amount": Money-dict}`` or
            ``{"fraction_of_commitment": 0.02}``), or ``None`` when the loan
            has no upfront fee.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def ddtl(self) -> dict[str, object] | None:
        """
        Delayed-draw term loan specification in serde form.

        Returns
        -------
        dict[str, object] | None
            The spec dict, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def covenants(self) -> dict[str, object] | None:
        """
        Covenant event schedule in serde form.

        Returns
        -------
        dict[str, object] | None
            The events dict, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def oid_eir(self) -> dict[str, object] | None:
        """
        OID / effective-interest-rate specification in serde form.

        Returns
        -------
        dict[str, object] | None
            The spec dict, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def call_schedule(self) -> dict[str, object] | None:
        """
        Prepayment (call) schedule in serde form.

        Returns
        -------
        dict[str, object] | None
            The schedule dict, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def settlement_days(self) -> int:
        """
        Settlement lag in business days.

        Returns
        -------
        int
            The lag (Rust default 2).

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
            Registered model key such as ``"discounting"`` or ``"black76"``.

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
        """
        Expiry date exposed by the Rust ``Instrument`` trait.

        Returns
        -------
        datetime.date | None
            The expiry/maturity date, or ``None`` when the instrument type reports none.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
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

class TermLoanBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`TermLoan`; wraps the Rust ``FinancialBuilder``
    output one setter for one setter.

    Builders are consumed by ``build()``; create a new builder per
    instrument. Required fields: ``id``, ``currency``, ``notional_limit``,
    ``maturity``, ``rate``, ``frequency``, ``day_count``,
    ``discount_curve_id``, ``amortization``. Nested specs accept a ``dict``
    in the Rust serde shape.

    Examples
    --------
    >>> from finstack_quant.core.dates import DayCount, Tenor
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import TermLoan
    >>> loan = (
    ...     TermLoan
    ...     .builder()
    ...     .id("TL-1")
    ...     .currency("USD")
    ...     .notional_limit(Money(10_000_000.0, "USD"))
    ...     .issue_date("2024-01-01")
    ...     .maturity("2029-01-01")
    ...     .rate(0.06)
    ...     .frequency(Tenor.quarterly())
    ...     .day_count(DayCount.ACT_360)
    ...     .business_day_convention("modified_following")
    ...     .yield_basis("act_360")
    ...     .discount_curve_id("USD-OIS")
    ...     .amortization({"percent_of_remaining_per_period": {"fraction": "0.025"}})
    ...     .quote_compounding("quarterly")
    ...     .build()
    ... )
    >>> loan.rate
    Decimal('0.06')
    """

    def id(self, value: str) -> TermLoanBuilder:
        """
        Set the instrument identifier.

        Parameters
        ----------
        value : str
            Instrument identifier.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def currency(self, value: Currency | str) -> TermLoanBuilder:
        """
        Set the loan currency.

        Parameters
        ----------
        value : Currency | str
            ISO-4217 :class:`~finstack_quant.core.currency.Currency` or currency code string (e.g. ``"USD"``).

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized currency code.
        """
        ...
    def notional_limit(self, value: Money) -> TermLoanBuilder:
        """
        Set the committed notional (facility limit).

        Parameters
        ----------
        value : Money
            Committed notional (facility limit), in the loan currency.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        TypeError
            If ``value`` is not a ``finstack_quant.core.money.Money``.
        """
        ...
    def issue_date(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> TermLoanBuilder:
        """
        Set the required contractual issue / funding date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Required contractual issue / funding date (ISO 8601 strings accepted). Omission raises ValueError on build().

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def maturity(self, value: datetime.date | datetime.datetime | pd.Timestamp | str) -> TermLoanBuilder:
        """
        Set the maturity date.

        Parameters
        ----------
        value : datetime.date | datetime.datetime | pd.Timestamp | str
            Maturity date (ISO 8601 strings accepted).

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or the date cannot be interpreted.
        """
        ...
    def rate(self, value: Decimal | float | Rate | FloatingRateSpec | dict[str, object]) -> TermLoanBuilder:
        """
        Set the interest rate specification.

        Parameters
        ----------
        value : Decimal | float | Rate | FloatingRateSpec | dict[str, object]
            A decimal (``0.06`` = 6%) or ``Rate`` sets a fixed rate (mirrors
            Rust ``RateSpec::Fixed``). A ``FloatingRateSpec`` sets a
            floating rate. A ``dict`` is the Rust ``RateSpec`` in serde form
            with exact decimal strings, such as ``{"fixed": {"rate": "0.06"}}``.
            The optional reset cadence belongs to ``TermLoanBuilder.reset_frequency``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed or a dict/str does not
            deserialize as a ``RateSpec``.
        TypeError
            If ``value`` has an unsupported type.
        """
        ...
    def quote_compounding(self, value: Compounding | str) -> TermLoanBuilder:
        """
        Set the quote compounding of the discount margin, z-spread and OAS (required).

        Parameters
        ----------
        value : Compounding | str
            :class:`Compounding` instance or label (``"continuous"``,
            ``"simple"``, ``"semi_annual"``, ``"quarterly"``, ``"monthly"`` or
            ``"periodic(n)"``); stated independently of the payment frequency.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the label is unknown or the builder was already consumed by ``build()``.
        """
        ...
    def frequency(self, value: Tenor | str) -> TermLoanBuilder:
        """
        Set the payment frequency.

        Parameters
        ----------
        value : Tenor | str
            Coupon and fee payment frequency (e.g. ``Tenor.quarterly()``). A semiannual
            payment with quarterly term resets settles both components on the payment date.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``, or a string ``value`` is not a recognized tenor string.
        """
        ...
    def reset_frequency(self, value: Tenor | str | None) -> TermLoanBuilder:
        """
        Set the loan's term-index reset cadence independently of interest payments.

        Parameters
        ----------
        value : Tenor | str | None
            Reset tenor such as "3M", or None for one reset per payment period.

        Returns
        -------
        TermLoanBuilder
            This builder with the reset schedule updated.

        Raises
        ------
        ValueError
            If the tenor is invalid or the builder was already consumed.
        TypeError
            If a supplied tenor is neither a Tenor nor a string.
        """
        ...
    def day_count(self, value: DayCount | str) -> TermLoanBuilder:
        """
        Set the accrual day-count convention.

        Parameters
        ----------
        value : DayCount | str
            Day count convention (e.g. ``DayCount.ACT_360``).

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``, or a string ``value`` is not a recognized day-count name.
        """
        ...
    def yield_basis(self, value: str) -> TermLoanBuilder:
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
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If ``value`` is not a supported basis or the builder was already
            consumed by ``build()``.
        """
        ...
    def business_day_convention(self, value: str) -> TermLoanBuilder:
        """
        Set the business day convention.

        Parameters
        ----------
        value : str
            Business day convention (serde string). Default ``"modified_following"``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized name.
        """
        ...
    def calendar_id(self, value: str) -> TermLoanBuilder:
        """
        Set the holiday calendar identifier (e.g. ``"usny"``).

        Parameters
        ----------
        value : str
            Holiday calendar identifier (e.g. ``"usny"``).

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def stub(
        self, value: StubKind | Literal["none", "short_front", "long_front", "short_back", "long_back"]
    ) -> TermLoanBuilder:
        """
        Set the stub rule.

        Parameters
        ----------
        value : StubKind | Literal["none", "short_front", "long_front", "short_back", "long_back"]
            Stub rule (serde string). Default ``"short_front"``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized name.
        """
        ...
    def discount_curve_id(self, value: str) -> TermLoanBuilder:
        """
        Set the discount curve identifier.

        Parameters
        ----------
        value : str
            Discount curve identifier.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def credit_curve_id(self, value: str) -> TermLoanBuilder:
        """
        Set the hazard curve identifier for credit-risky pricing.

        Parameters
        ----------
        value : str
            Hazard curve identifier for credit-risky pricing.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def amortization(self, value: dict[str, object] | str) -> TermLoanBuilder:
        """
        Set the amortization schedule.

        Parameters
        ----------
        value : dict[str, object] | str
            Amortization rule as a tag such as ``"none"`` or a tagged dictionary.
            Per-period rules take an exact decimal string in ``[0, 1]``. For example,
            ``{"percent_of_remaining_per_period": {"fraction": "0.025"}}``
            repays 2.5% of the remaining balance at each coupon boundary.
            Use ``percent_of_original_per_period`` for a share of original principal.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as an ``AmortizationSpec``.
        """
        ...
    def prepayment_application_order(self, value: str) -> TermLoanBuilder:
        """
        Set how unscheduled prepayments reduce future scheduled amortization installments.

        Parameters
        ----------
        value : str
            ``"inverse_order"`` (default, reduces balloon and tail installments first),
            ``"pro_rata"`` (scales remaining installments proportionally), or
            ``"forward_order"`` (credits earliest upcoming scheduled installments first).

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized name.
        """
        ...
    def coupon_type(self, value: str) -> TermLoanBuilder:
        """
        Set the coupon type.

        Parameters
        ----------
        value : str
            Coupon type (serde string). ``"cash"`` (default), ``"pik"``, ...

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` is not a recognized name.
        """
        ...
    def upfront_fee(self, value: UpfrontFee) -> TermLoanBuilder:
        """
        Set the upfront (arrangement or OID) fee paid on the issue date.

        Parameters
        ----------
        value : UpfrontFee
            The ``UpfrontFee`` serde form, as a ``dict``:
            ``{"amount": Money}`` for an absolute fee (a ``Money`` or its
            ``{"amount": "20000", "currency": "USD"}`` dict) or
            ``{"fraction_of_commitment": 0.02}`` for a decimal fraction of the
            DDTL commitment, else ``notional_limit``. The ``upfront_fee``
            getter returns this shape.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not match the ``UpfrontFee`` shape.
        """
        ...
    def ddtl(self, value: DdtlSpec) -> TermLoanBuilder:
        """
        Set the delayed-draw (DDTL) specification.

        Parameters
        ----------
        value : DdtlSpec
            Rust ``DdtlSpec`` in serde form (a ``dict``), e.g. ``TermLoan.example_floating_with_ddtl().ddtl``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``DdtlSpec``.
        """
        ...
    def covenants(self, value: TermLoanCovenantEvents) -> TermLoanBuilder:
        """
        Set the covenant event schedule.

        Parameters
        ----------
        value : TermLoanCovenantEvents
            Rust ``TermLoanCovenantEvents`` in serde form (a ``dict``), e.g. ``{"events": [...]}``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``TermLoanCovenantEvents``.
        """
        ...
    def oid_eir(self, value: OidEirSpec) -> TermLoanBuilder:
        """
        Set the OID / effective-interest-rate specification.

        Parameters
        ----------
        value : OidEirSpec
            Rust ``OidEirSpec`` in serde form (a ``dict``), e.g. ``{"integral_fees": ["upfront_and_origination"]}`` (empty by default).

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``OidEirSpec``.
        """
        ...
    def call_schedule(self, value: LoanCallSchedule) -> TermLoanBuilder:
        """
        Set the prepayment (call) schedule.

        Parameters
        ----------
        value : LoanCallSchedule
            Rust ``LoanCallSchedule`` in serde form (a ``dict``), e.g. ``TermLoan.example_callable().call_schedule``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does not deserialize as a ``LoanCallSchedule``.
        """
        ...
    def settlement_days(self, value: int) -> TermLoanBuilder:
        """
        Set the settlement lag in business days (default 2).

        Parameters
        ----------
        value : int
            Settlement lag.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()``.
        """
        ...
    def instrument_pricing_overrides(self, value: InstrumentPricingOverrides) -> TermLoanBuilder:
        """
        Set the instrument-owned pricing inputs.

        Parameters
        ----------
        value : InstrumentPricingOverrides
            Rust ``InstrumentPricingOverrides`` in serde form (a ``dict``): ``{"market_quotes": {...}, "model_config": {...}}``, e.g.
            ``{"market_quotes": {"quoted_clean_price_pct": 99.0}}``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``InstrumentPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def metric_pricing_overrides(self, value: MetricPricingOverrides | dict[str, object]) -> TermLoanBuilder:
        """
        Set the metric-time pricing configuration stored on the instrument.

        Parameters
        ----------
        value : MetricPricingOverrides | dict[str, object]
            Rust ``MetricPricingOverrides`` as the typed class or a ``dict``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``MetricPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def scenario_pricing_overrides(self, value: ScenarioPricingOverrides) -> TermLoanBuilder:
        """
        Set the scenario-only pricing adjustments.

        Parameters
        ----------
        value : ScenarioPricingOverrides
            Rust ``ScenarioPricingOverrides`` in serde form (a ``dict``), e.g. ``{"scenario_price_shock_decimal": -0.02}``.

        Returns
        -------
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by ``build()`` or ``value`` does
            not deserialize as ``ScenarioPricingOverrides`` (unknown fields are rejected).
        """
        ...
    def attributes(self, value: Attributes | dict[str, Any] | None) -> TermLoanBuilder:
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
        TermLoanBuilder
            ``self``, for chaining.

        Raises
        ------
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
            ``TermLoanBuilder(consumed=False)`` before build and ``consumed=True`` after build.
        """
        ...
    def build(self) -> TermLoan:
        """
        Build the validated term loan.

        Runs the same validation as the Rust ``TermLoanBuilder::build`` (structural
        invariants only); pricing-time checks run in :func:`price_instrument`.

        Returns
        -------
        TermLoan
            The validated instrument.

        Raises
        ------
        ValueError
            If the builder was already consumed, a required field is missing
            (the message names the builder and every missing field, e.g.
            ``TermLoanBuilder: missing required field 'id'``), or the instrument
            fails validation.
        """
        ...
