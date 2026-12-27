"""
Schedule-driven accrued interest for cash coupons and ex-coupon settlements.

Cash quotes use each cash coupon's contractual accrual metadata and settlement
date. If a coupon comprises multiple calculation slices, its original parent
defines the quotation period. PIK capitalization is excluded from quoted
interest.

Examples
--------
>>> import datetime
>>> from decimal import Decimal
>>> from finstack_quant.cashflows.accrual import accrued_interest_amount
>>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
>>> from finstack_quant.core.money import Money
>>> from finstack_quant.core.dates import Tenor
>>> params = ScheduleParams(
...     frequency=Tenor.parse("6M"),
...     day_count="30_360",
...     calendar_id="weekends_only",
...     business_day_convention="modified_following",
... )
>>> schedule = (
...     CashFlowSchedule
...     .builder()
...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params))
...     .build(None)
... )
>>> accrued_interest_amount(schedule, datetime.date(2025, 4, 15)).amount
12500.0

"""

from __future__ import annotations

import datetime
from typing import Any

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.cashflows.builder import CashFlowSchedule
from finstack_quant.core.money import Money
from finstack_quant.reporting.accessors import AccrualIndexPlots

__all__ = [
    "AccrualConfig",
    "AccrualIndex",
    "ExCouponRule",
    "accrued_interest_amount",
]

class ExCouponRule:
    """
    Coupon ex-coupon date convention applied to coupon flows.

    Settlement strictly before the ex-coupon date retains the coupon.
    Settlement on or after it and strictly before payment trades ex-coupon: the
    seller keeps the coupon and accrued interest is the rebate of the remaining
    accrual period.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.cashflows.accrual import ExCouponRule
    >>> rule = ExCouponRule(days_before_coupon=7)
    >>> rule.ex_date(datetime.date(2025, 7, 15))
    datetime.date(2025, 7, 8)
    >>> rule.is_ex_coupon(datetime.date(2025, 7, 15), datetime.date(2025, 7, 7))
    False
    >>> rule.is_ex_coupon(datetime.date(2025, 7, 15), datetime.date(2025, 7, 8))
    True
    """

    def __init__(
        self,
        days_before_coupon: int,
        calendar_id: str | None = None,
    ) -> None:
        """
        Construct an ex-coupon rule.

        Parameters
        ----------
        days_before_coupon : int
            Number of days from the first ex-coupon date to payment (max 366;
            larger values are rejected when calculating entitlement).
        calendar_id : str, optional
            Business-day calendar identifier; when omitted, calendar days
            are used instead of business days.

        Raises
        ------
        TypeError
            If ``days_before_coupon`` is not an integer or ``calendar_id`` is
            neither a string nor ``None``.
        OverflowError
            If ``days_before_coupon`` is outside the unsigned 32-bit integer range.

        Examples
        --------
        >>> from finstack_quant.cashflows.accrual import ExCouponRule
        >>> ExCouponRule(days_before_coupon=7).days_before_coupon
        7
        """
        ...

    @property
    def days_before_coupon(self) -> int:
        """
        Days from the first ex-coupon date to payment.

        Returns
        -------
        int
            The configured number of days before the coupon date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def calendar_id(self) -> str | None:
        """
        Optional business-day calendar identifier.

        Returns
        -------
        str or None
            The calendar id used to count business days, or ``None`` when
            calendar days are used instead.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def ex_date(self, payment_date: datetime.date | str) -> datetime.date:
        """
        Compute the ex-coupon date for a coupon paid on *payment_date*.

        Parameters
        ----------
        payment_date : datetime.date
            Payment date of the coupon this ex-coupon window precedes.

        Returns
        -------
        datetime.date
            First ex-coupon settlement date; settlement strictly before this
            date retains the coupon, and settlement on or after it and strictly
            before *payment_date* trades ex-coupon.

        Raises
        ------
        ValueError
            If ``days_before_coupon`` exceeds 366, the date cannot be parsed,
            or the ex-coupon date is outside the supported date range.
        KeyError
            If the configured calendar id cannot be resolved.
        """
        ...

    def is_ex_coupon(self, payment_date: datetime.date, settlement_date: datetime.date) -> bool:
        """
        Return whether settlement forfeits the imminent coupon.

        Parameters
        ----------
        payment_date : datetime.date
            Coupon payment date used to calculate its ex-coupon date.
        settlement_date : datetime.date
            Ownership-transfer date; convert trade dates to settlement first.

        Returns
        -------
        bool
            True on or after the ex-coupon date and strictly before payment;
            False strictly before the ex-coupon date, when the buyer retains
            the coupon.

        Raises
        ------
        ValueError
            If either date is invalid, the offset exceeds 366, or the ex-coupon
            date is outside the supported date range.
        KeyError
            If the configured calendar identifier cannot be resolved.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Strict-serde JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a field cannot be represented in JSON (non-finite float).

        Examples
        --------
        >>> from finstack_quant.cashflows.accrual import ExCouponRule
        >>> isinstance(ExCouponRule(7).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> ExCouponRule:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        ExCouponRule
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.accrual import ExCouponRule
        >>> value = ExCouponRule(7)
        >>> ExCouponRule.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form (``from_json``, ``(to_json(),)``).

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If the value holds a non-finite float that JSON cannot carry.
        """
        ...

class AccrualConfig:
    """
    Configure ex-coupon settlement for cash-interest quotes.

    The original cash coupon supplies its contractual day-count context,
    including the reference period and frequency for ACT/ACT ICMA.

    Examples
    --------
    >>> from finstack_quant.cashflows.accrual import AccrualConfig
    >>> repr(AccrualConfig()).startswith("AccrualConfig(")
    True
    """

    def __init__(self, ex_coupon: ExCouponRule | None = None) -> None:
        """
        Construct an accrual configuration.

        Parameters
        ----------
        ex_coupon : ExCouponRule, optional
            Optional entitlement rule. Omit to retain the coupon until payment.

        Raises
        ------
        TypeError
            If the argument is neither an ExCouponRule nor None.

        Examples
        --------
        >>> from finstack_quant.cashflows.accrual import AccrualConfig
        >>> repr(AccrualConfig()).startswith("AccrualConfig(")
        True
        """
        ...

    @property
    def ex_coupon(self) -> ExCouponRule | None:
        """
        Ex-coupon rule, if any.

        Returns
        -------
        ExCouponRule | None
            Ex-coupon rule, if any.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            Strict-serde JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a field cannot be represented in JSON (non-finite float).

        Examples
        --------
        >>> from finstack_quant.cashflows.accrual import AccrualConfig
        >>> isinstance(AccrualConfig().to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> AccrualConfig:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        AccrualConfig
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.accrual import AccrualConfig
        >>> value = AccrualConfig()
        >>> AccrualConfig.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form (``from_json``, ``(to_json(),)``).

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If the value holds a non-finite float that JSON cannot carry.
        """
        ...

class AccrualIndex(_FactoryOnly):
    """
    Precomputed accrual state for repeated ``accrued_at`` queries.

    Builds coupon periods and the outstanding path once for a
    ``(schedule, config)`` pair. Prefer this over
    :func:`accrued_interest_amount` when accruing the same schedule on many
    dates.

    Examples
    --------
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.accrual import AccrualIndex
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     frequency=Tenor.parse("6M"),
    ...     day_count="30_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> schedule = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params))
    ...     .build(None)
    ... )
    >>> index = AccrualIndex.build(schedule)
    >>> index.accrued_at(datetime.date(2025, 4, 15))
    Money(12500, 'USD')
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
        config: AccrualConfig | None = None,
    ) -> AccrualIndex:
        """
        Build reusable accrual state for repeated ``accrued_at`` queries.

        Parameters
        ----------
        schedule : CashFlowSchedule
            Canonical cashflow schedule containing coupon, PIK, and notional
            flows.
        config : AccrualConfig, optional
            Ex-coupon rule bound into the index. The default retains entitlement
            until payment. Build a separate index to change the rule.

        Returns
        -------
        AccrualIndex
            Prebuilt accrual state; call :meth:`accrued_at` for repeated
            queries against the same schedule and config.

        Raises
        ------
        ValueError
            If a cash coupon lacks explicit contractual accrual metadata, the
            schedule fails validation, coupon currencies differ, or the exact net
            coupon amount exceeds the precision of Money.

        Examples
        --------
        >>> import datetime
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.accrual import AccrualIndex
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     frequency=Tenor.parse("6M"),
        ...     day_count="30_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params))
        ...     .build(None)
        ... )
        >>> AccrualIndex.build(schedule) is not None
        True
        """
        ...

    def get_currency(self) -> str:
        """
        Return the currency of accrued interest returned by :meth:`accrued_at`.

        Returns
        -------
        str
            ISO-4217 currency code of the indexed coupon flows (falling back to the
            schedule's notional currency when no matching coupon flows exist).

        Notes
        -----
        This accessor does not raise.

        Examples
        --------
        >>> import datetime
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.accrual import AccrualIndex
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     frequency=Tenor.parse("6M"),
        ...     day_count="30_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params))
        ...     .build(None)
        ... )
        >>> str(AccrualIndex.build(schedule).get_currency())
        'USD'
        """
        ...

    def accrued_at(self, as_of: datetime.date | str) -> Money:
        """
        Accrued interest as of *as_of* using the prebuilt periods.

        Parameters
        ----------
        as_of : datetime.date or str
            Snapshot date; interest earns through accrual end and remains accrued
            until payment (exclusive), subject to ex-coupon entitlement.

        Returns
        -------
        Money
            Accrued interest in the indexed coupon currency (falling back to
            the schedule's notional currency when no matching coupon flows
            exist); negative inside an active ex-coupon window.

        Raises
        ------
        ValueError
            If the date cannot be parsed, the period accrual fraction is
            invalid, or the resulting accrued interest is non-finite.
        KeyError
            If a configured ex-coupon calendar id cannot be resolved.
        """
        ...

def accrued_interest_amount(
    schedule: CashFlowSchedule,
    as_of: datetime.date | str,
    config: AccrualConfig | None = None,
) -> Money:
    """
    Compute accrued interest for a schedule as of *as_of*.

    Parameters
    ----------
    schedule : CashFlowSchedule
        Canonical cashflow schedule containing coupon, PIK, and notional
        flows.
    as_of : datetime.date or str
        Snapshot date; interest earns through accrual end and remains accrued
        until payment (exclusive), subject to ex-coupon entitlement.
    config : AccrualConfig, optional
        Ex-coupon rule. The default retains entitlement until payment.

    Returns
    -------
    Money
        Accrued interest in the indexed coupon currency (falling back to the
        schedule's notional currency when no matching coupon flows exist);
        negative inside an active ex-coupon window.

    Raises
    ------
    ValueError
        If a cash coupon lacks explicit contractual accrual metadata, the schedule
        fails validation, coupon currencies differ, or the exact net coupon amount
        or resulting interest cannot be represented as Money.
    KeyError
        If a configured ex-coupon calendar id cannot be resolved.

    Examples
    --------
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.accrual import accrued_interest_amount
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     frequency=Tenor.parse("6M"),
    ...     day_count="30_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> schedule = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=params))
    ...     .build(None)
    ... )
    >>> accrued_interest_amount(schedule, datetime.date(2025, 4, 15)).amount
    12500.0
    """
    ...
