"""
Schedule-driven accrued interest: methods, ex-coupon rules, accrual index.

Typed bindings for ``finstack_quant_cashflows::accrual``. These read a
``CashFlowSchedule`` only: coupon shape, PIK splits, amortization, and
ex-coupon rules are inferred from ``CFKind``-tagged flows and the schedule's
outstanding path, not from instrument specs.

Example::

    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.accrual import accrued_interest_amount
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
    >>> schedule = (
    ...     CashFlowSchedule.builder()
    ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=ScheduleParams.semiannual_30360()))
    ...     .build(None)
    ... )
    >>> accrued_interest_amount(schedule, datetime.date(2025, 4, 15)).amount
    12500.0

Examples
--------
>>> from finstack_quant.cashflows.accrual import AccrualMethod
>>> repr(AccrualMethod.LINEAR)
'AccrualMethod.LINEAR'

"""

from __future__ import annotations

import datetime
from typing import Any

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.cashflows.builder import CashFlowSchedule
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import Tenor
from finstack_quant.core.money import Money

__all__ = [
    "AccrualConfig",
    "AccrualIndex",
    "AccrualMethod",
    "ExCouponRule",
    "accrued_interest_amount",
]

class AccrualMethod(_FactoryOnly):
    """
    Generic accrual method usable across instruments.

    Immutable, hashable enum-style type with class attributes ``LINEAR``
    and ``COMPOUNDED``. Mirrors the semantics of bond accrual methods but
    is defined at the cashflow layer so it can be reused by any instrument
    that exposes a ``CashFlowSchedule``.

    Examples
    --------
    >>> from finstack_quant.cashflows.accrual import AccrualMethod
    >>> AccrualMethod.LINEAR != AccrualMethod.COMPOUNDED
    True
    """

    LINEAR: AccrualMethod
    """
    Linear accrual (simple interest interpolation), the default.

    ``Accrued = Coupon x (elapsed / period)``. ICMA Rule 251.1 prescribes
    linear accrual for bond accrued-interest calculations; use this method
    for bond-style instruments.
    """

    COMPOUNDED: AccrualMethod
    """
    Compounded accrual.

    ``Accrued = N x [(1 + r)^f - 1]``, where ``r`` is the per-period coupon
    rate and ``f`` is the elapsed fraction of the period. This variant uses
    true exponential compounding and is **not** ICMA-compliant; do not cite
    it as ICMA-style accrual. It is intended for instruments that genuinely
    compound within a coupon period (e.g. some leveraged loans). Use
    ``AccrualMethod.LINEAR`` for bond markets that follow ICMA Rule 251.1.
    """

    @property
    def name(self) -> str:
        """
        Canonical snake_case label (``"linear"`` / ``"compounded"``).

        Returns
        -------
        str
            Canonical snake_case label (``"linear"`` / ``"compounded"``).

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[type[AccrualMethod], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[AccrualMethod], str]]
            ``getattr``, followed by ``AccrualMethod`` and the name of this variant's class constant.
        """
        ...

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
            Number of days from the coupon record date to payment (max 366;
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
        Days from the coupon record date to payment.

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
    Generic configuration for schedule-driven interest accrual.

    Bundles the accrual method, optional ex-coupon rule, whether PIK
    interest is included, and the coupon frequency needed for ACT/ACT ISMA
    day-count calculations.

    Examples
    --------
    >>> from finstack_quant.cashflows.accrual import AccrualConfig, AccrualMethod
    >>> repr(AccrualConfig(method=AccrualMethod.LINEAR)).startswith("AccrualConfig(")
    True
    """

    def __init__(
        self,
        method: AccrualMethod | None = None,
        ex_coupon: ExCouponRule | None = None,
        include_pik: bool = False,
        frequency: Tenor | str | None = None,
    ) -> None:
        """
        Construct an accrual configuration.

        Parameters
        ----------
        method : AccrualMethod, optional
            Linear (default; ICMA 251.1) or compounded accrual (not
            ICMA-compliant — see :class:`AccrualMethod`).
        ex_coupon : ExCouponRule, optional
            Ex-coupon window rule; omit for instruments with no ex-coupon
            convention.
        include_pik : bool
            Whether to include PIK interest in the accrued amount, default
            ``False``.
        frequency : Tenor or str, optional
            Coupon frequency, required only when the schedule uses ACT/ACT
            ISMA day count.

        Raises
        ------
        TypeError
            If ``method`` or ``ex_coupon`` is not its documented wrapper type,
            ``include_pik`` is not boolean, or ``frequency`` is neither a
            ``Tenor`` nor a string.
        ValueError
            If a string ``frequency`` is not a valid tenor.

        Examples
        --------
        >>> from finstack_quant.cashflows.accrual import AccrualConfig
        >>> repr(AccrualConfig()).startswith("AccrualConfig(")
        True
        """
        ...

    @property
    def method(self) -> AccrualMethod:
        """
        Accrual method in force.

        Returns
        -------
        AccrualMethod
            Accrual method in force.

        Notes
        -----
        This accessor does not raise.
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

    @property
    def include_pik(self) -> bool:
        """
        Whether PIK interest is included in the accrued amount.

        Returns
        -------
        bool
            Whether PIK interest is included in the accrued amount.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def frequency(self) -> Tenor | None:
        """
        Coupon frequency used for ACT/ACT ICMA, if set.

        Returns
        -------
        Tenor | None
            Coupon frequency used for ACT/ACT ICMA, if set.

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
    >>> schedule = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=ScheduleParams.semiannual_30360()))
    ...     .build(None)
    ... )
    >>> index = AccrualIndex.build(schedule)
    >>> index.accrued_at(datetime.date(2025, 4, 15))
    Money(12500, 'USD')
    """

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
            Accrual method and ex-coupon configuration bound into the index
            (default linear, PIK excluded). Build a separate index to
            accrue under a different config.

        Returns
        -------
        AccrualIndex
            Prebuilt accrual state; call :meth:`accrued_at` for repeated
            queries against the same schedule and config.

        Raises
        ------
        ValueError
            If the schedule fails validation, mixes currencies across
            coupon flows, or carries a non-finite accrual factor.

        Examples
        --------
        >>> import datetime
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.accrual import AccrualIndex
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
        >>> from finstack_quant.core.money import Money
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=ScheduleParams.semiannual_30360()))
        ...     .build(None)
        ... )
        >>> AccrualIndex.build(schedule) is not None
        True
        """
        ...

    def get_currency(self) -> Currency:
        """
        Return the currency of accrued interest returned by :meth:`accrued_at`.

        Returns
        -------
        Currency
            Currency of the indexed coupon flows (falling back to the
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
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
        ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=ScheduleParams.semiannual_30360()))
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
            invalid, compounded accrual has a non-finite period rate or a rate
            at or below -100%, or the resulting accrued interest is non-finite.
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
        Accrual method and ex-coupon configuration (default linear, PIK
        excluded).

    Returns
    -------
    Money
        Accrued interest in the indexed coupon currency (falling back to the
        schedule's notional currency when no matching coupon flows exist);
        negative inside an active ex-coupon window.

    Raises
    ------
    ValueError
        If the schedule fails validation, mixes currencies across coupon
        flows, carries a non-finite accrual factor, compounded accrual has
        a non-finite period rate or a rate at or below -100%, or the resulting
        accrued interest is non-finite.
    KeyError
        If a configured ex-coupon calendar id cannot be resolved.

    Examples
    --------
    >>> import datetime
    >>> from decimal import Decimal
    >>> from finstack_quant.cashflows.accrual import accrued_interest_amount
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
    >>> schedule = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(Money(1_000_000.0, "USD"), datetime.date(2025, 1, 15), datetime.date(2026, 1, 15))
    ...     .fixed_cf(FixedCouponSpec(rate=Decimal("0.05"), schedule=ScheduleParams.semiannual_30360()))
    ...     .build(None)
    ... )
    >>> accrued_interest_amount(schedule, datetime.date(2025, 4, 15)).amount
    12500.0
    """
    ...
