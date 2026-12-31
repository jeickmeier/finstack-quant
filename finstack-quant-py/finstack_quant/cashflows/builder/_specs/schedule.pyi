"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/specs/schedule.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.dates import BusinessDayConvention, DayCount, GridMode, StubKind, Tenor

class PrincipalExchange(_FactoryOnly):
    """
    Whether the builder emits issue-funding and maturity-redemption notionals.

    Immutable, hashable enum-style type. Outstanding still starts at the
    configured initial principal for coupon math. This is not the
    cross-currency ``NotionalExchange`` policy.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import PrincipalExchange
    >>> PrincipalExchange.NONE != PrincipalExchange.INITIAL_AND_FINAL
    True
    """

    NONE: PrincipalExchange
    """Do not emit issue or redemption ``CFKind.NOTIONAL`` flows."""
    INITIAL_AND_FINAL: PrincipalExchange
    """Emit issue funding and maturity redemption."""

    def __reduce__(self) -> tuple[object, tuple[type[PrincipalExchange], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[PrincipalExchange], str]]
            ``getattr``, followed by ``PrincipalExchange`` and the name of this variant's class constant.
        """
        ...

class ScheduleParams:
    """
    Canonical schedule-generation parameters for coupons and periodic fees.

    Controls how accrual boundaries and payment dates are generated.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import ScheduleParams
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     stub="short_front",
    ...     grid="natural",
    ...     adjust_accrual_dates=False,
    ...     frequency=Tenor.parse("6M"),
    ...     day_count="30_360",
    ...     calendar_id="usny",
    ...     business_day_convention="following",
    ... )
    >>> params.calendar_id
    'usny'
    """

    def __init__(
        self,
        *,
        frequency: Tenor,
        day_count: DayCount | str,
        business_day_convention: BusinessDayConvention | str,
        stub: StubKind | str,
        grid: GridMode | str,
        adjust_accrual_dates: bool,
        calendar_id: str | None = None,
        payment_lag_days: int = 0,
    ) -> None:
        """
        Validate a complete set of contractual schedule conventions.

        Parameters
        ----------
        frequency : Tenor
            Positive nominal coupon interval. Quarterly IMM requires a
            multiple of three months.
        day_count : DayCount | str
            Basis for accrual year fractions. ACT/ACT ICMA requires a
            regular interval dividing twelve months.
        business_day_convention : BusinessDayConvention | str
            Payment adjustment applied before the business-day lag.
        stub : StubKind | str
            Choose which end carries the irregular period and its length.
        grid : GridMode | str
            Anchor dates using "natural", "end_of_month" or "quarterly_imm".
        adjust_accrual_dates : bool
            Apply the payment adjustment to accrual boundaries when true.
        calendar_id : str | None
            Registered holiday calendar, including "weekends_only".
            Required for adjustment, positive payment lag or Bus/252.
            Otherwise omission selects no calendar.
        payment_lag_days : int
            Nonnegative additional business days after adjustment, default zero.

        Raises
        ------
        TypeError
            If a positional argument is passed, or a value is not
            JSON-encodable (neither a wire value nor a typed wrapper).
        ValueError
            If a required field is missing, a keyword is unknown, a label is
            invalid, or *payment_lag_days* is negative or outside the signed
            32-bit range.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import ScheduleParams
        >>> from finstack_quant.core.dates import DayCount, Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("3M"),
        ...     day_count=DayCount.ACT_360,
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> (str(params.stub), params.payment_lag_days)
        ('short_front', 0)
        """
        ...

    @property
    def frequency(self) -> Tenor:
        """
        Accrual and payment frequency.

        Returns
        -------
        Tenor
            The frequency used to generate schedule boundaries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """
        Day-count convention used to accrue this coupon schedule.

        Returns
        -------
        DayCount
            The convention used to convert accrual periods to year
            fractions.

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
            The selected calendar identifier, or None when omitted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def payment_lag_days(self) -> int:
        """
        Payment lag in business days.

        Returns
        -------
        int
            Business days added after the adjusted accrual end date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def adjust_accrual_dates(self) -> bool:
        """
        Whether accrual boundaries are business-day adjusted.

        Returns
        -------
        bool
            ``True`` for the swap/ISDA convention (both boundaries
            adjusted), ``False`` for the bond convention (only payment
            dates adjusted).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def business_day_convention(self) -> BusinessDayConvention:
        """
        Payment-date rolling convention.

        Returns
        -------
        BusinessDayConvention
            Payment-date rolling convention.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def stub(self) -> StubKind:
        """
        Stub-handling rule.

        Returns
        -------
        StubKind
            Stub-handling rule.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def grid(self) -> GridMode:
        """
        Return the contractual anchor rule for nominal coupon dates.

        Returns
        -------
        GridMode
            Natural, month-end or quarterly IMM date generation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def validate(self) -> None:
        """
        Check frequency, grid, calendar and lag before dates are supplied.

        Contract start and maturity determine the remaining anchor checks
        when building the schedule.

        Raises
        ------
        ValueError
            If the calendar is missing when required or unknown, the lag
            is negative or the frequency is incompatible with the grid or day count.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import ScheduleParams
        >>> from finstack_quant.core.dates import Tenor
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("6M"),
        ...     day_count="30_360",
        ...     calendar_id="usny",
        ...     business_day_convention="following",
        ... )
        >>> params.validate()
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
        >>> from finstack_quant.cashflows.builder import ScheduleParams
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
        >>> isinstance(params.to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> ScheduleParams:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        ScheduleParams
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import ScheduleParams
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
        >>> ScheduleParams.from_json(params.to_json()).to_json() == params.to_json()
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
