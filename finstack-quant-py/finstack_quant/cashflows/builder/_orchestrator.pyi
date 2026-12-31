"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/orchestrator.rs``."""

from __future__ import annotations

import datetime
from decimal import Decimal
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.cashflows import PrincipalEventSpec
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.cashflows.builder._schedule import CashFlowSchedule
from finstack_quant.cashflows.builder._specs.amortization import AmortizationSpec
from finstack_quant.cashflows.builder._specs.coupon import (
    CouponType,
    FixedCouponSpec,
    FloatingCouponSpec,
    StepUpCouponSpec,
)
from finstack_quant.cashflows.builder._specs.fees import FeeSpec
from finstack_quant.cashflows.builder._specs.schedule import PrincipalExchange

class CashFlowBuilder(_FactoryOnly):
    """
    Fluent builder assembling a principal, coupon legs, fees, and principal
    events into a :class:`CashFlowSchedule`.

    Created only via :meth:`CashFlowSchedule.builder`; there is no direct
    constructor. Every chaining method mutates the builder in place and
    returns that same instance, matching the Rust ``&mut self`` fluent API.
    A rejected configuration leaves the builder unchanged. Every build
    needs principal, an explicit principal exchange and an amortization rule.

    Window boundaries: coupon windows (:meth:`add_fixed_window`,
    :meth:`add_floating_window`, :meth:`fixed_to_float`,
    :meth:`float_margin_steps`) and payment windows
    (:meth:`add_payment_window`, :meth:`payment_splits_until`) all cut the
    principal horizon, and coupon dates are generated independently between
    adjacent cut points. A front stub rolls each window from its end.
    An off-cycle cut can move earlier coupons and fails when stubs are
    prohibited. :meth:`step_up_cf` samples the rate on each raw period
    start, including new starts introduced by payment windows.
    Adjoining windows must resolve their shared boundary to the same actual
    accrual date. A gap or overlap raises ``ValueError`` at build.

    Examples
    --------
    >>> import finstack_quant.cashflows.builder as cfb
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     stub="short_front",
    ...     grid="natural",
    ...     adjust_accrual_dates=False,
    ...     frequency=Tenor.parse("3M"),
    ...     day_count="act_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> from finstack_quant.cashflows.builder import CouponType
    >>> schedule = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(
    ...         Money(1_000_000.0, "USD"),
    ...         datetime.date(2025, 1, 15),
    ...         datetime.date(2025, 1, 15),
    ...         datetime.date(2026, 1, 15),
    ...     )
    ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
    ...     .amortization(cfb.AmortizationSpec.NONE)
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
    ...     .build()
    ... )
    >>> len(schedule.get_flows())
    6
    """

    def principal(
        self,
        initial: Money,
        opening_date: datetime.date,
        issue_date: datetime.date,
        maturity: datetime.date,
    ) -> CashFlowBuilder:
        """
        Set the principal amount and instrument horizon.

        Parameters
        ----------
        initial : Money
            Nonnegative opening balance and principal currency.
        opening_date : datetime.date
            Economic date of the opening balance, on or before the issue date.
        issue_date : datetime.date
            Issue date; also the date of the initial funding cashflow.
        maturity : datetime.date
            Final maturity date of the instrument.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If a date is invalid, the opening balance is negative, the opening date
            follows issue, or maturity is on or before issue.
        """
        ...

    def principal_exchange(self, exchange: PrincipalExchange) -> CashFlowBuilder:
        """
        Select whether issue funding and maturity redemption notionals are emitted.

        Outstanding still starts at the :meth:`principal` initial amount for
        coupon math. Scheduled amortization and explicit principal events
        still emit. Every build requires an explicit selection.

        Parameters
        ----------
        exchange : PrincipalExchange
            ``INITIAL_AND_FINAL`` emits the issue draw and the redemption
            balloon on the lagged payment date. ``NONE`` tracks outstanding
            only (vanilla IRS / basis-swap convention).

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> import finstack_quant.cashflows.builder as cfb
        >>> import datetime
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.builder import (
        ...     CashFlowSchedule,
        ...     FixedCouponSpec,
        ...     PrincipalExchange,
        ...     ScheduleParams,
        ... )
        >>> from finstack_quant.core.cashflow import CFKind
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("6M"),
        ...     day_count="30_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(
        ...         Money(1_000_000.0, "USD"),
        ...         datetime.date(2025, 1, 15),
        ...         datetime.date(2025, 1, 15),
        ...         datetime.date(2026, 1, 15),
        ...     )
        ...     .amortization(cfb.AmortizationSpec.NONE)
        ...     .principal_exchange(PrincipalExchange.NONE)
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
        ...     .build()
        ... )
        >>> all(cf.kind != CFKind.NOTIONAL for cf in schedule.get_flows())
        True
        """
        ...

    def amortization(self, spec: AmortizationSpec) -> CashFlowBuilder:
        """
        Configure amortization for the instrument notional.

        Parameters
        ----------
        spec : AmortizationSpec
            Amortization rule applied to the principal over the schedule.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If the amortization terms are invalid. The build also checks
            currency, horizon and coupon boundary constraints.
        """
        ...

    def prepayment_application_order(self, order: str) -> CashFlowBuilder:
        """
        Configure how unscheduled prepayments reduce future scheduled amortization installments.

        Parameters
        ----------
        order : str
            Application order: ``"inverse_order"`` (default, reduces balloon
            and tail installments first), ``"pro_rata"`` (scales remaining
            installments proportionally), or ``"forward_order"`` (credits
            earliest upcoming scheduled installments first).

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If ``order`` is not a recognized prepayment application order.
        """
        ...

    def add_principal_event(self, spec: PrincipalEventSpec) -> CashFlowBuilder:
        """
        Add a single principal event (draw, repayment, or exchange).

        Parameters
        ----------
        spec : PrincipalEventSpec
            A dict with the economic ``date``, settlement ``payment_date``,
            flow ``kind`` and signed balance change ``delta``. Dates accept
            ``datetime.date`` or ISO strings. Use ``Money`` or its wire dict
            in the principal currency, positive for draws and negative for
            repayments. Supply signed settlement ``cash`` in the same currency,
            positive for receipts and negative for outflows. A zero change
            permits a cash-only exchange. PIK and write-downs require zero
            cash and equal dates. Same-day changes are applied together.
            For ``"pre_payment"``,
            ``application_order`` overrides the builder's order with
            ``"inverse_order"``, ``"pro_rata"`` or ``"forward_order"``.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If fields are missing or unknown, the kind cannot carry principal,
            amounts use different currencies or noncash terms are invalid.
            Building rejects currency and horizon mismatches and negative balances.
        TypeError
            If a field cannot be converted to its wire representation.
        """
        ...

    def fixed_cf(self, spec: FixedCouponSpec) -> CashFlowBuilder:
        """
        Add a full-horizon fixed-rate coupon leg.

        Parameters
        ----------
        spec : FixedCouponSpec
            Fixed coupon rate, settlement, and schedule conventions.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If the coupon terms, dates, split or calendar are invalid.
        """
        ...

    def floating_cf(self, spec: FloatingCouponSpec) -> CashFlowBuilder:
        """
        Add a full-horizon floating-rate coupon leg.

        Parameters
        ----------
        spec : FloatingCouponSpec
            Floating rate index, settlement, and schedule conventions.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If the coupon terms, dates, split or calendar are invalid.
        """
        ...

    def step_up_cf(self, spec: StepUpCouponSpec) -> CashFlowBuilder:
        """
        Add a full-horizon step-up/step-down coupon leg.

        Parameters
        ----------
        spec : StepUpCouponSpec
            Initial rate, step schedule, and schedule conventions.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If the coupon terms, dates, split or calendar are invalid.
        """
        ...

    def fee(self, spec: FeeSpec) -> CashFlowBuilder:
        """
        Add a fee specification (one-time fixed or periodic basis-point).

        Parameters
        ----------
        spec : FeeSpec
            Fixed or periodic basis-point fee specification.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If a periodic fee's schedule cannot be generated.
        """
        ...

    def add_fixed_window(
        self,
        start: datetime.date,
        end: datetime.date,
        spec: FixedCouponSpec,
    ) -> CashFlowBuilder:
        """
        Add a fixed-rate coupon over the half-open window ``[start, end)``.

        ``start`` and ``end`` cut the coupon horizon; see the window-boundary
        rule on :class:`CashFlowBuilder`.

        Parameters
        ----------
        start : datetime.date
            Window start date (inclusive).
        end : datetime.date
            Window end date (exclusive).
        spec : FixedCouponSpec
            Fixed coupon rate, settlement, and schedule conventions applied
            within the window.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If *start* is not strictly before *end*, or the coupon
            schedule cannot be generated over the window.
        """
        ...

    def add_floating_window(
        self,
        start: datetime.date,
        end: datetime.date,
        spec: FloatingCouponSpec,
    ) -> CashFlowBuilder:
        """
        Add a floating-rate coupon over the half-open window ``[start, end)``.

        ``start`` and ``end`` cut the coupon horizon; see the window-boundary
        rule on :class:`CashFlowBuilder`.

        Parameters
        ----------
        start : datetime.date
            Window start date (inclusive).
        end : datetime.date
            Window end date (exclusive).
        spec : FloatingCouponSpec
            Floating rate index, settlement, and schedule conventions
            applied within the window.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If *start* is not strictly before *end*, or the coupon
            schedule cannot be generated over the window.
        """
        ...

    def add_payment_window(
        self,
        start: datetime.date,
        end: datetime.date,
        split: CouponType,
    ) -> CashFlowBuilder:
        """
        Set the payment split (cash/PIK/split) over ``[start, end)``.

        ``start`` and ``end`` also cut the coupon horizon, so an off-cycle
        date moves the coupon dates around it; see the window-boundary rule
        on :class:`CashFlowBuilder`.

        Parameters
        ----------
        start : datetime.date
            Window start date (inclusive).
        end : datetime.date
            Window end date (exclusive).
        split : CouponType
            Settlement split applied to coupons accruing within the window.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If *start* is not strictly before *end*.
        """
        ...

    def payment_splits_until(
        self,
        steps: list[tuple[datetime.date, CouponType]],
    ) -> CashFlowBuilder:
        """
        Configure a payment split program from ordered boundary dates.

        Parameters
        ----------
        steps : list[tuple[datetime.date, CouponType]]
            Each ``(end_date, split)`` pair applies up to its exclusive end
            date. Periods after the last step inherit the base coupon's
            payment type.
            Step dates cut the coupon horizon; see the window-boundary rule
            on :class:`CashFlowBuilder`.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If the step dates are not strictly increasing.
        """
        ...

    def fixed_to_float(
        self,
        switch: datetime.date,
        fixed: FixedCouponSpec,
        floating: FloatingCouponSpec,
    ) -> CashFlowBuilder:
        """
        Switch from a fixed coupon to a floating coupon at ``switch``.

        ``switch`` cuts the coupon horizon, so each leg gets its own schedule;
        see the window-boundary rule on :class:`CashFlowBuilder`.

        Parameters
        ----------
        switch : datetime.date
            Date on which the floating leg begins (exclusive end of the
            fixed window).
        fixed : FixedCouponSpec
            Fixed rate, settlement type, and schedule for the pre-switch window.
        floating : FloatingCouponSpec
            Floating coupon spec for the post-switch window.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If ``switch`` is outside the principal horizon or a coupon
            schedule cannot be generated.
        """
        ...

    def float_margin_steps(
        self,
        steps: list[tuple[datetime.date, Decimal]],
        base_spec: FloatingCouponSpec,
    ) -> CashFlowBuilder:
        """
        Floating coupons whose margin changes on effective-from ``steps``.

        Parameters
        ----------
        steps : list[tuple[datetime.date, decimal.Decimal]]
            ``(effective_from, spread_bp)`` pairs in strictly increasing date
            order. Each spread (bp over the index, ``250`` = 2.50%) replaces
            the base spread from its date until the next step; the last runs
            to maturity. An off-cycle date regenerates the coupon dates on
            both sides of it; see the window-boundary rule on
            :class:`CashFlowBuilder`.
        base_spec : FloatingCouponSpec
            Base floating spec; its ``spread_bp`` applies from issue until
            the first step.

        Returns
        -------
        CashFlowBuilder
            This same builder, for chaining.

        Raises
        ------
        ValueError
            If step dates are not strictly increasing, a step lies outside
            the principal horizon, or a coupon schedule cannot be generated.

        """
        ...

    def build(
        self,
        market: MarketContext | None = None,
        as_of: datetime.date | str | None = None,
    ) -> CashFlowSchedule:
        """
        Compile the configured legs into a canonical cashflow schedule.

        Parameters
        ----------
        market : MarketContext, optional
            Market context supplying observed fixings and forward curves for
            floating coupons. Fixed coupons and deterministic fees do not
            require a market context.
        as_of : datetime.date | str, optional
            Valuation date, required with a floating coupon. Releases before it
            need exact historical fixings. On this date the market snapshot
            identifies which indices have published. Later releases are
            projected from their forward curves.

        Returns
        -------
        CashFlowSchedule
            The compiled, deterministically ordered cashflow schedule.

        Raises
        ------
        KeyError
            If required inputs are missing, such as an unset principal or a
            forward curve needed for projection.
        ValueError
            If the program is incomplete, contains overlapping coupons, or fails date validation.
            Invalid accrual grids include end-of-month rolling with either
            IMM rule, ACT/ACT ICMA with third-Wednesday IMM, and a plain
            ACT/ACT ICMA end-of-month grid whose regular anchor is not month-end.
            Published observations require exact value-date fixings, and a
            floating coupon requires ``market`` and ``as_of``.
        RuntimeError
            If an operational or numerical computation failure occurs during
            construction.
        """
        ...

    def __repr__(self) -> str: ...
