"""
Cashflow primitives: CashFlow, CFKind, settlement classification.

Typed bindings for ``finstack_quant_core::cashflow``, mirroring the
Rust-canonical ``CFKind`` classification enum and the ``CashFlow`` dated
payment record used throughout schedule construction and accrual.

Example::

    >>> import datetime
    >>> from finstack_quant.core.cashflow import CashFlow, CFKind
    >>> from finstack_quant.core.money import Money
    >>> cf = CashFlow(
    ...     date=datetime.date(2025, 6, 15),
    ...     amount=Money(50_000.0, "USD"),
    ...     kind=CFKind.FIXED,
    ...     accrual_factor=0.5,
    ...     rate=0.05,
    ... )
    >>> str(cf.kind)
    'fixed'

Examples
--------
>>> from finstack_quant.core.cashflow import CFKind
>>> CFKind.from_name("fixed") == CFKind.FIXED
True

"""

from __future__ import annotations

from typing import Any

import datetime

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.cashflows import SettlementSource
from finstack_quant.core.money import Money
from finstack_quant.core.dates import DayCount, DayCountContext

__all__ = ["CFKind", "CashFlow", "CashFlowAccrual"]

class CFKind(_FactoryOnly):
    """
    Cashflow classification (mirrors ``finstack_quant_core::cashflow::CFKind``).

    Each class attribute is a singleton instance for one Rust enum variant.
    Instances compare and hash by the underlying kind, and round-trip through
    their snake_case ``Display``/``FromStr`` label (e.g. ``"floating"``).

    Examples
    --------
    >>> from finstack_quant.core.cashflow import CFKind
    >>> str(CFKind.FIXED)
    'fixed'
    >>> CFKind.from_name("amortization") == CFKind.AMORTIZATION
    True
    """

    FIXED: CFKind
    """Fixed-rate coupon cash-flow."""
    FLOATING: CFKind
    """Floating-rate coupon cash-flow (or index fixing event)."""
    INFLATION_COUPON: CFKind
    """Inflation-linked coupon cash-flow."""
    FEE: CFKind
    """Up-front fee or cost paid at inception."""
    COMMITMENT_FEE: CFKind
    """Commitment fee on undrawn balance."""
    USAGE_FEE: CFKind
    """Usage fee on drawn balance."""
    FACILITY_FEE: CFKind
    """Facility fee on total commitment."""
    LC_FEE: CFKind
    """Letter-of-credit fee on the face of issued letters of credit."""
    FRONTING_FEE: CFKind
    """Fronting fee paid to the issuing bank on outstanding letters of credit."""
    DERIVATIVE_SETTLEMENT: CFKind
    """Net contractual derivative payoff without a principal exchange."""
    NOTIONAL: CFKind
    """Principal exchange or notional flow."""
    PIK: CFKind
    """Payment-in-kind interest capitalization."""
    AMORTIZATION: CFKind
    """Scheduled amortization (principal repayment)."""
    PRE_PAYMENT: CFKind
    """Prepayment of principal (unscheduled early repayment)."""
    REVOLVING_DRAW: CFKind
    """Revolving facility draw (borrowing)."""
    REVOLVING_REPAYMENT: CFKind
    """Revolving facility repayment."""
    DEFAULTED_NOTIONAL: CFKind
    """Defaulted notional (principal written down due to credit event)."""
    RECOVERY: CFKind
    """Recovery cashflow from defaulted principal."""
    ACCRUED_ON_DEFAULT: CFKind
    """Accrued-on-default interest (ISDA standard for CDS)."""
    PROTECTION_PAYMENT: CFKind
    """Credit protection payment (cash paid by the protection seller)."""
    STUB: CFKind
    """Irregular stub period interest."""
    INITIAL_MARGIN_POST: CFKind
    """Initial margin posting (collateral transfer out)."""
    INITIAL_MARGIN_RETURN: CFKind
    """Initial margin return (collateral returned)."""
    VARIATION_MARGIN_RECEIVE: CFKind
    """Variation margin received."""
    VARIATION_MARGIN_PAY: CFKind
    """Variation margin paid."""
    MARGIN_INTEREST: CFKind
    """Interest accrued on posted margin collateral."""
    COLLATERAL_SUBSTITUTION_IN: CFKind
    """Collateral substitution inflow."""
    COLLATERAL_SUBSTITUTION_OUT: CFKind
    """Collateral substitution outflow."""

    @classmethod
    def from_name(cls, name: str) -> CFKind:
        """
        Parse a canonical cashflow kind label, ignoring outer whitespace and ASCII case.

        Parameters
        ----------
        name : str
            Snake_case label such as ``"fixed"``, ``"floating"``, or
            ``"pre_payment"``; the same string as ``str(kind)`` and the
            ``kind`` field of serialized cashflows. Surrounding whitespace and
            ASCII case are normalized; aliases are rejected.

        Returns
        -------
        CFKind
            The kind whose label equals *name*.

        Raises
        ------
        ValueError
            If *name* is not a known cashflow kind label.

        Examples
        --------
        >>> from finstack_quant.core.cashflow import CFKind
        >>> CFKind.from_name("fixed") == CFKind.FIXED
        True
        """
        ...

    def is_coupon(self) -> bool:
        """
        Return whether this kind is one of the four ordinary coupon kinds.

        Covers ``FIXED``, ``FLOATING``, ``INFLATION_COUPON``, and ``STUB``;
        all other kinds (principal, fees, credit events, margin) return
        ``False``. A classification, not a measure of all interest: PIK,
        accrued-on-default and margin interest are selected by their owners.

        Returns
        -------
        bool
            ``True`` for interest-bearing coupon kinds, ``False`` otherwise.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.
        """
        ...

    def is_principal_like(self) -> bool:
        """
        Return whether this kind changes principal balance.

        Covers ``NOTIONAL``, ``PIK``, ``AMORTIZATION``, ``PRE_PAYMENT``,
        revolving draws/repayments, and ``DEFAULTED_NOTIONAL``. Interest,
        fees, recovery, and margin kinds return ``False``.

        Returns
        -------
        bool
            ``True`` for principal-balance kinds, ``False`` otherwise.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.
        """
        ...

    def is_cash_settlement(self) -> bool:
        """
        Return whether this kind represents a cash settlement.

        ``PIK`` is a capitalization event and ``DEFAULTED_NOTIONAL`` is a
        write-down; both return ``False``. All other (settlement) kinds return
        ``True``.

        Returns
        -------
        bool
            ``True`` for settlement kinds, ``False`` for ``PIK`` and
            ``DEFAULTED_NOTIONAL``.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[type[CFKind], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[CFKind], str]]
            ``getattr``, followed by ``CFKind`` and the name of this variant's class constant.
        """
        ...

class CashFlowAccrual:
    """Contractual coupon boundaries and conventions, independent of payment timing.

    Examples
    --------
    >>> from finstack_quant.core.cashflow import CashFlowAccrual
    >>> from finstack_quant.core.dates import DayCount, DayCountContext
    >>> context = DayCountContext("weekends_only", end_is_termination_date=False)
    >>> a = CashFlowAccrual("2025-01-01", "2025-04-01", DayCount.BUS_252, context)
    >>> a.context.calendar_id
    'weekends_only'
    """

    @property
    def coupon_period(self) -> CashFlowAccrual | None:
        """Return the original coupon accrual period of a split calculation slice.

        Returns
        -------
        CashFlowAccrual | None
            Parent coupon metadata, or ``None`` for an original period.

        Notes
        -----
        Reading this property does not raise.
        """
        ...

    def with_coupon_period(self, original: CashFlowAccrual) -> CashFlowAccrual:
        """Associate a calculation slice with its original coupon period.

        Parameters
        ----------
        original : CashFlowAccrual
            Unsplit parent with the same day count, enclosing the entire slice.

        Returns
        -------
        CashFlowAccrual
            Copy of this slice carrying the original coupon quotation period.

        Raises
        ------
        ValueError
            If the parent already has a parent, uses a different day count,
            or does not contain this slice.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CashFlowAccrual:
        """Restore contractual cashflow accrual metadata from canonical JSON.

        The Rust loader checks date order, day count, context and nominal dates.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`. Unknown fields are rejected.
            Omit ``nominal_dates`` unless supplying at least three ordered ICMA
            boundaries. An empty array or JSON null is invalid.

        Returns
        -------
        CashFlowAccrual
            Restored contractual cashflow accrual metadata with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.core.cashflow import CashFlowAccrual
        >>> from finstack_quant.core.dates import DayCount, DayCountContext
        >>> context = DayCountContext("weekends_only", end_is_termination_date=False)
        >>> accrual = CashFlowAccrual("2025-01-01", "2025-04-01", DayCount.BUS_252, context)
        >>> CashFlowAccrual.from_json(accrual.to_json()).context.calendar_id
        'weekends_only'
        """
        ...

    def to_json(self) -> str:
        """Serialize contractual cashflow accrual metadata using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __init__(
        self,
        start: datetime.date | str,
        end: datetime.date | str,
        day_count: DayCount,
        context: DayCountContext,
        projected_index_rate: float | None = None,
        nominal_dates: list[datetime.date | str] | None = None,
    ) -> None:
        """Create coupon accrual metadata.

        Parameters
        ----------
        start : datetime.date or str
            Inclusive accrual start, using an ISO date when supplied as text.
        end : datetime.date or str
            Exclusive accrual end, independent of the cash payment date.
        day_count : DayCount
            Convention used to compute year fractions.
        context : DayCountContext
            The complete day-count context the accrual factor was calculated
            with: calendar (required for BUS/252; '+' joint identifiers),
            coupon frequency, business-day basis, regular ACT/ACT ICMA
            reference period or full ACT/365L coupon bounds, and whether end is
            the instrument termination date (the 30E/360 ISDA February
            exception requires it stated, not left as None).
        projected_index_rate : float, optional
            Decimal index rate before spread, gearing, floors and caps.
        nominal_dates : list of dates, optional
            Consecutive unadjusted nominal boundaries covering a multi-period ACT/ACT ICMA coupon.
            Supply at least three boundaries and omit the single reference period from context.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        KeyError
            If ``day_count`` is ``DayCount.BUS_252`` and ``context.calendar_id``
            names an unknown holiday calendar.
        ValueError
            If a supplied date cannot be parsed, ``start`` is not before
            ``end``, ``projected_index_rate`` is not finite, or ``context``
            fails ``day_count`` validation (missing ``BUS_252`` calendar,
            incomplete nominal boundaries for an ``ACT/ACT ICMA`` slice
            extending beyond its reference period, or out-of-bounds
            ``ACT/365L`` period).
        """
        ...

    @property
    def nominal_dates(self) -> list[datetime.date]:
        """Return nominal boundaries used to accrue across multiple ACT/ACT ICMA periods.

        Returns
        -------
        list of datetime.date
            Ordered unadjusted boundaries, empty for a single reference period. Access does not raise domain errors.
        """
        ...

    @property
    def start(self) -> datetime.date:
        """Return the inclusive accrual start.

        Returns
        -------
        datetime.date
            First date earning interest. Access does not raise domain errors.
        """
        ...

    @property
    def end(self) -> datetime.date:
        """Return the exclusive accrual end.

        Returns
        -------
        datetime.date
            Boundary where earning stops; payment may occur later. Access does not raise domain errors.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """Return the coupon day-count convention.

        Returns
        -------
        DayCount
            Year-fraction convention. Access does not raise domain errors.
        """
        ...

    @property
    def projected_index_rate(self) -> float | None:
        """Return the unconstrained decimal index rate.

        Returns
        -------
        float or None
            Rate before spread/gearing/constraints, or None if absent. Access does not raise domain errors.
        """
        ...

    @property
    def context(self) -> DayCountContext:
        """Return the day-count context the accrual factor was calculated with.

        Returns
        -------
        DayCountContext
            Calendar, frequency, business-day basis, reference coupon period
            and termination status. Access does not raise domain errors.
        """
        ...

class CashFlow:
    """
    A single dated cash-flow (payment or reset).

    Represents a monetary flow at a specific date together with the
    classification and accrual metadata needed for downstream schedule
    aggregation, accrual, and risk calculations.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.cashflow import CashFlow, CFKind
    >>> from finstack_quant.core.money import Money
    >>> cf = CashFlow(datetime.date(2025, 6, 15), Money(100.0, "USD"), CFKind.FIXED, 0.0)
    >>> cf.kind == CFKind.FIXED
    True
    """

    def __init__(
        self,
        date: datetime.date,
        amount: Money,
        kind: CFKind | str,
        accrual_factor: float,
        reset_date: datetime.date | None = None,
        rate: float | None = None,
        principal: tuple[Money, datetime.date | str] | None = None,
    ) -> None:
        """
        Construct a validated dated cashflow.

        The row is checked on construction; an invalid row never exists.

        Parameters
        ----------
        date : datetime.date
            Payment date (or reset date for ``CFKind.FLOATING`` fixing
            events).
        amount : Money
            Monetary amount including its currency.
        kind : CFKind | str
            Cashflow classification, either a ``CFKind`` instance or its
            snake_case label string (e.g. ``"fixed"``).
        accrual_factor : float
            Literal nonnegative accrual year fraction used for the coupon
            amount; required, as in the JSON wire form (``0.0`` for
            non-coupon rows).
        reset_date : datetime.date, optional
            Index reset date for floating coupons; must not be after *date*.
        rate : float, optional
            Effective annual rate used to compute this cashflow, when known.
        principal : tuple[Money, datetime.date | str], optional
            ``(delta, date)``: the signed change in outstanding (positive
            increases it) in the cash currency, and its balance-effective
            date. Required on principal kinds and rejected on others; PIK
            and default write-down rows carry zero cash. Attach accrual
            metadata with ``with_accrual``.

        Raises
        ------
        TypeError
            Boolean values, including NumPy booleans, are invalid for real numeric inputs.
        ValueError
            If *kind* is a string that does not match a known label, a date
            cannot be parsed, or the row is invalid: a non-finite or negative
            accrual factor, a non-finite rate, a reset after *date*, a missing
            or extra principal pair, a principal delta in another currency,
            or nonzero cash on a noncash kind.
        """
        ...

    @property
    def date(self) -> datetime.date:
        """
        Payment date for this cashflow.

        Returns
        -------
        datetime.date
            The payment (or reset, for ``FLOATING``) date of this flow.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def reset_date(self) -> datetime.date | None:
        """
        Optional index reset date for floating coupons.

        Returns
        -------
        datetime.date or None
            The reset date, or ``None`` when this flow has no separate
            reset event.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def amount(self) -> Money:
        """
        Monetary amount including its currency.

        Returns
        -------
        Money
            The currency-tagged amount of this cashflow.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def kind(self) -> CFKind:
        """
        Cashflow classification.

        Returns
        -------
        CFKind
            The classification of this flow (interest, principal, fee, etc.).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def accrual_factor(self) -> float:
        """
        Accrual year fraction used for the coupon amount.

        Returns
        -------
        float
            The accrual year fraction, non-negative.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rate(self) -> float | None:
        """
        Effective annual rate used to calculate this cashflow, when known.

        Returns
        -------
        float or None
            The rate used for interest/fee flows, or ``None`` when this flow
            is not rate-based or the rate is unknown.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def accrual(self) -> CashFlowAccrual | None:
        """Return contractual coupon metadata.

        Returns
        -------
        CashFlowAccrual or None
            Boundaries, day count, calendar and index metadata, or None if absent.
            Access does not raise domain errors.
        """
        ...

    @property
    def principal_delta(self) -> Money | None:
        """Return an explicit principal change independent of settlement cash.

        Returns
        -------
        Money or None
            Positive increases outstanding; None means derive from kind and amount.
            Access does not raise domain errors.
        """
        ...

    @property
    def settlement_source(self) -> SettlementSource | None:
        """Read the provenance of a fixed derivative settlement.

        Returns
        -------
        SettlementSource or None
            Contract identifier, observation cutoff and publication authority.
            Absent on rows without settlement evidence.

        Raises
        ------
        ValueError
            If the recorded provenance cannot be serialized.
        """
        ...

    @property
    def balance_date(self) -> datetime.date | None:
        """Return the explicit balance-effective date of a principal row.

        Returns
        -------
        datetime.date or None
            The row's ``principal_date``; None for a row that moves no principal.
            There is no payment-date fallback. Access does not raise.
        """
        ...

    def with_principal(self, delta: Money, date: datetime.date | str) -> CashFlow:
        """Return a copy with a new principal change and balance date.

        The delta and date update together; this row is unchanged.

        Parameters
        ----------
        delta : Money
            Signed principal movement in the cashflow currency; positive increases it.
        date : datetime.date | str
            Balance-effective date, independently of this row's cash settlement date.

        Returns
        -------
        CashFlow
            The updated, validated row.

        Raises
        ------
        ValueError
            If the date cannot be parsed or the updated row is invalid (for
            example a non-principal kind, or a delta in another currency).

        Examples
        --------
        >>> from finstack_quant.core.cashflow import CashFlow, CFKind
        >>> from finstack_quant.core.money import Money
        >>> row = CashFlow(
        ...     "2025-06-15", Money(50, "USD"), CFKind.AMORTIZATION, 0.0, principal=(Money(-50, "USD"), "2025-06-15")
        ... )
        >>> row.with_principal(Money(-40, "USD"), "2025-06-13").principal_delta
        Money(-40, 'USD')
        """
        ...

    def with_accrual(self, accrual: CashFlowAccrual) -> CashFlow:
        """Return a copy carrying new contractual accrual metadata.

        Parameters
        ----------
        accrual : CashFlowAccrual
            One actual accrual calculation slice and its day-count context.

        Returns
        -------
        CashFlow
            The updated, validated row; this row is unchanged.

        Raises
        ------
        ValueError
            If the updated row is invalid.
        """
        ...

    def validate(self) -> None:
        """
        Re-check the row invariants (idempotent).

        Every ``CashFlow`` is validated on construction, update and
        deserialization, so this never raises for a row the library built.
        Monetary amounts are validated by Money construction; zero amounts
        are allowed. Accrual factors and rates must be finite, the accrual
        factor must be nonnegative, reset dates cannot follow payment, and
        principal deltas must share the cashflow currency.

        Raises
        ------
        ValueError
            If an accrual factor or rate is non-finite, the accrual factor
            is negative, reset-date ordering or accrual metadata is invalid,
            or the principal delta has a different currency.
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
            If an optional coupon rate or projected index rate is non-finite,
            or another field cannot be serialized. Invalid rates are rejected
            rather than serialized as absent metadata.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.core.cashflow import CashFlow
        >>> from finstack_quant.core.money import Money
        >>> isinstance(CashFlow(datetime.date(2025, 6, 15), Money(1.0, "USD"), "fixed", 0.0).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> CashFlow:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        CashFlow
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or carries unknown fields.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.core.cashflow import CashFlow
        >>> from finstack_quant.core.money import Money
        >>> value = CashFlow(datetime.date(2025, 6, 15), Money(1.0, "USD"), "fixed", 0.0)
        >>> CashFlow.from_json(value.to_json()).to_json() == value.to_json()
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
            If an optional coupon rate or projected index rate is non-finite,
            or another field cannot be serialized.
        """
        ...
