"""
Schedule-driven accrued interest for cash coupons and ex-coupon settlements.

Cash quotes use each cash coupon's contractual accrual metadata and settlement
date. If a coupon comprises multiple calculation slices, its original parent
defines the quotation period. PIK capitalization is excluded from quoted
interest.

Examples
--------
>>> import finstack_quant.cashflows.builder as cfb
>>> import datetime
>>> from decimal import Decimal
>>> from finstack_quant.cashflows.accrual import accrued_interest
>>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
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
...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
...     .amortization(cfb.AmortizationSpec.NONE)
...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
...     .build(None)
... )
>>> accrued_interest(schedule, datetime.date(2025, 4, 15), "USD", []).amount
12500.0

"""

from __future__ import annotations

import datetime
from collections.abc import Sequence

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.cashflows.builder import CashFlowSchedule
from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.reporting.accessors import AccrualIndexPlots

__all__ = ["AccrualIndex", "accrued_interest"]

class AccrualIndex(_FactoryOnly):
    """
    Precomputed accrual state for repeated ``get_accrued`` queries.

    Freezes original cash coupons and their inclusive first-ex dates for
    repeated settlement quotations. PIK, principal and fees are excluded.

    Examples
    --------
    >>> import finstack_quant.cashflows.builder as cfb
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.accrual import AccrualIndex
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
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
    ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
    ...     .amortization(cfb.AmortizationSpec.NONE)
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
    ...     .build(None)
    ... )
    >>> index = AccrualIndex.build(schedule, "USD", [])
    >>> index.get_accrued(datetime.date(2025, 4, 15))
    Money(12500, 'USD')
    >>> index.get_accrued_after_payments(as_of="2025-04-15", paid_through="2025-07-15")
    Money(0, 'USD')
    """

    @property
    def plot(self) -> AccrualIndexPlots:
        """
        Charts of this index.

        ``index.plot(dates)`` draws accrued interest across settlement dates.
        See :class:`~finstack_quant.reporting.accessors.AccrualIndexPlots`.

        Returns
        -------
        AccrualIndexPlots
            Chart helper bound to this index.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @classmethod
    def build(
        cls,
        schedule: CashFlowSchedule,
        currency: Currency | str,
        first_ex_dates: Sequence[datetime.date | str | None],
    ) -> AccrualIndex:
        """
        Build reusable accrual state for repeated ``get_accrued`` queries.

        Parameters
        ----------
        schedule : CashFlowSchedule
            Canonical cashflow schedule containing coupon, PIK, and notional
            flows.
        currency : Currency or str
            Required ISO-4217 code for every cash coupon and the quotation.
        first_ex_dates : sequence of datetime.date, str or None
            One inclusive ISO first-ex date or None per cash coupon in schedule
            order. An empty sequence keeps all coupons until payment.

        Returns
        -------
        AccrualIndex
            Prebuilt accrual state. Call :meth:`get_accrued` for repeated
            queries against the same schedule and entitlement dates.

        Raises
        ------
        ValueError
            If a cash coupon lacks explicit contractual accrual metadata, the
            schedule fails validation, coupon currencies differ, first-ex dates are invalid, or the exact net
            coupon amount exceeds the precision of Money.

        Examples
        --------
        >>> import finstack_quant.cashflows.builder as cfb
        >>> import datetime
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.accrual import AccrualIndex
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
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
        ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        ...     .amortization(cfb.AmortizationSpec.NONE)
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
        ...     .build(None)
        ... )
        >>> AccrualIndex.build(schedule, "USD", []) is not None
        True
        """
        ...

    def get_currency(self) -> str:
        """
        Return the currency of accrued interest returned by :meth:`get_accrued`.

        Returns
        -------
        str
            ISO-4217 code specified when the index was built.

        Notes
        -----
        This accessor does not raise.

        Examples
        --------
        >>> import finstack_quant.cashflows.builder as cfb
        >>> import datetime
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.accrual import AccrualIndex
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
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
        ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        ...     .amortization(cfb.AmortizationSpec.NONE)
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
        ...     .build(None)
        ... )
        >>> str(AccrualIndex.build(schedule, "USD", []).get_currency())
        'USD'
        """
        ...

    def get_accrued(self, as_of: datetime.date | str) -> Money:
        """
        Accrued interest as of *as_of* using the prebuilt periods.

        Parameters
        ----------
        as_of : datetime.date or str
            Settlement date. Interest accrues through the period end and remains due
            until payment (exclusive), subject to ex-coupon entitlement.

        Returns
        -------
        Money
            Signed quotation in the specified currency, including zero
            when no cash coupons are present.

        Raises
        ------
        ValueError
            If the date cannot be parsed, the period accrual fraction is
            invalid, or the resulting accrued interest is non-finite.
        KeyError
            If the coupon day-count calendar cannot be resolved.
        """
        ...

    def get_accrued_after_payments(self, as_of: datetime.date | str, paid_through: datetime.date | str) -> Money:
        """Quote only cash coupons left after separately booked payments.

        Parameters
        ----------
        as_of : datetime.date or str
            ISO-8601 settlement date used for accrual, detachment and payment reset.
        paid_through : datetime.date or str
            Inclusive ISO-8601 cutoff for separately booked payments. Coupons
            paid by either this date or settlement are excluded.

        Returns
        -------
        Money
            Signed quotation in the selected currency for the remaining cash coupons.

        Raises
        ------
        ValueError
            If a date, day-count fraction or resulting amount is invalid.
        KeyError
            If a coupon day-count calendar cannot be resolved.
        """
        ...

def accrued_interest(
    schedule: CashFlowSchedule,
    as_of: datetime.date | str,
    currency: Currency | str,
    first_ex_dates: Sequence[datetime.date | str | None],
) -> Money:
    """
    Compute accrued interest for a schedule as of *as_of*.

    Parameters
    ----------
    schedule : CashFlowSchedule
        Canonical cashflow schedule containing coupon, PIK, and notional
        flows.
    as_of : datetime.date or str
        Settlement date. Interest accrues through the period end and remains due
        until payment (exclusive), subject to ex-coupon entitlement.
    currency : Currency or str
        Required ISO-4217 code for every cash coupon and the quotation.
    first_ex_dates : sequence of datetime.date, str or None
        One inclusive ISO first-ex date or None per cash coupon in schedule
        order. An empty sequence keeps all coupons until payment.

    Returns
    -------
    Money
        Signed quotation in the specified currency, including zero when
        no cash coupons are present.

    Raises
    ------
    ValueError
        If a cash coupon lacks explicit contractual accrual metadata, the schedule
        fails validation, coupon currencies differ, first-ex dates are invalid, or the exact net coupon amount
        or resulting interest cannot be represented as Money.
    KeyError
        If the coupon day-count calendar cannot be resolved.

    Examples
    --------
    >>> import finstack_quant.cashflows.builder as cfb
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.accrual import accrued_interest
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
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
    ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
    ...     .amortization(cfb.AmortizationSpec.NONE)
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH))
    ...     .build(None)
    ... )
    >>> accrued_interest(schedule, datetime.date(2025, 4, 15), "USD", []).amount
    12500.0
    """
    ...
