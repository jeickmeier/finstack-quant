"""Stub declarations mirroring ``finstack-quant-py/src/bindings/cashflows/builder/specs/amortization.rs``."""

from __future__ import annotations

import datetime
from decimal import Decimal
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money

class AmortizationSpec(_FactoryOnly):
    """
    Amortization rule for principal over the life of a cashflow leg.

    Immutable, hashable value type. ``NONE`` is a class-attribute singleton
    for the fieldless variant; the remaining factory functions each
    construct a data-carrying Rust ``AmortizationSpec`` variant.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import AmortizationSpec
    >>> AmortizationSpec.NONE is not None
    True
    """

    NONE: AmortizationSpec
    """No scheduled reduction. Draws, PIK, other movements and redemption remain independent."""

    @staticmethod
    def linear_to(final_notional: Money) -> AmortizationSpec:
        """
        Linear principal paydown towards a target final notional.

        Parameters
        ----------
        final_notional : Money
            Nonnegative target in the leg currency at the last coupon
            boundary, at most the opening principal before any draws.
            The final installment leaves this balance before redemption.

        Returns
        -------
        AmortizationSpec
            A linear-paydown amortization rule.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> from finstack_quant.core.money import Money
        >>> AmortizationSpec.linear_to(Money(0.0, "USD")) is not None
        True
        """
        ...

    @staticmethod
    def step_remaining(
        schedule: list[tuple[datetime.date, Money]],
    ) -> AmortizationSpec:
        """
        Principal after scheduled reductions and before any redemption on each listed date.

        Parameters
        ----------
        schedule : list[tuple[datetime.date, Money]]
            Ordered ``(date, remaining_principal_after_amortization)`` pairs; dates
            must be strictly increasing and targets finite, nonnegative, and
            in the notional currency. A target may exceed an earlier target
            or the initial notional when prior draws or PIK fund it. Building
            the schedule rejects targets above the live balance on that date.

        Returns
        -------
        AmortizationSpec
            A step-schedule amortization rule.

        Raises
        ------
        TypeError
            If a schedule date does not expose integer ``year``, ``month``,
            and ``day`` attributes.
        ValueError
            If a schedule entry contains an invalid calendar date.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> from finstack_quant.core.money import Money
        >>> spec = AmortizationSpec.step_remaining([(datetime.date(2026, 1, 1), Money(500_000.0, "USD"))])
        >>> spec is not None
        True
        """
        ...

    @staticmethod
    def percent_of_original_per_period(fraction: Decimal | int | str) -> AmortizationSpec:
        """
        Repay a fixed share of opening stock before any draws at each coupon accrual boundary.

        Parameters
        ----------
        fraction : decimal.Decimal | int | str
            Exact share in ``[0, 1]``. Use ``"0.05"`` for 5% per boundary.
            The share is independent of the length of the accrual period.

        Returns
        -------
        AmortizationSpec
            A fixed installment capped by the outstanding balance.

        Raises
        ------
        TypeError
            If the input is a float, boolean or another unsupported type.
        ValueError
            If the fraction is malformed, outside ``[0, 1]`` or cannot be
            represented exactly as a Rust decimal.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> rule = AmortizationSpec.percent_of_original_per_period(fraction="0.05")
        >>> rule.fraction == Decimal("0.05")
        True
        """
        ...

    @staticmethod
    def percent_of_remaining_per_period(fraction: Decimal | int | str) -> AmortizationSpec:
        """
        Repay a fixed share of the remaining balance at each coupon accrual boundary.

        Parameters
        ----------
        fraction : decimal.Decimal | int | str
            Exact share in ``[0, 1]``. Use ``"0.05"`` for 5% per boundary.
            The share is independent of the length of the accrual period.

        Returns
        -------
        AmortizationSpec
            A declining-balance rule whose payments decrease as principal falls.

        Raises
        ------
        TypeError
            If the input is a float, boolean or another unsupported type.
        ValueError
            If the fraction is malformed, outside ``[0, 1]`` or cannot be
            represented exactly as a Rust decimal.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> rule = AmortizationSpec.percent_of_remaining_per_period(fraction="0.05")
        >>> rule.fraction == Decimal("0.05")
        True
        """
        ...

    @staticmethod
    def linear_between(start: datetime.date | str, end: datetime.date | str) -> AmortizationSpec:
        """
        Equal principal installments on coupon accrual boundaries in ``(start, end]``.

        Each installment divides current principal after same-day PIK and
        other movements by the remaining number of selected boundaries.
        The final installment clears the live remaining balance.
        Cash settles on each boundary's adjusted, lagged payment date.

        Parameters
        ----------
        start : datetime.date | str
            Economic amortization start, on or after issue; installments apply
            strictly after it.
        end : datetime.date | str
            Final economic repayment date, which must be a coupon accrual
            boundary no later than the terminal accrual date; validated at build.

        Returns
        -------
        AmortizationSpec
            Dated amortization rule; cash payment can follow the economic end.

        Raises
        ------
        ValueError
            If either date cannot be parsed.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> AmortizationSpec.linear_between(datetime.date(2025, 1, 1), datetime.date(2029, 1, 1)).kind
        'linear_between'
        """
        ...

    @staticmethod
    def custom_principal(
        items: list[tuple[datetime.date, Money]],
    ) -> AmortizationSpec:
        """
        Custom principal exchanges on specific dates (absolute cash amounts).

        Parameters
        ----------
        items : list[tuple[datetime.date, Money]]
            ``(date, principal_amount)`` exchanges with finite, nonnegative
            amounts in the notional currency; positive amounts reduce
            outstanding principal. Cumulative repayments may exceed the
            initial notional when prior draws or PIK fund them. Building the
            schedule rejects repayments above the live balance on each date.

        Returns
        -------
        AmortizationSpec
            A custom-principal-exchange amortization rule.

        Raises
        ------
        TypeError
            If an item date does not expose integer ``year``, ``month``,
            and ``day`` attributes.
        ValueError
            If an item contains an invalid calendar date.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> from finstack_quant.core.money import Money
        >>> spec = AmortizationSpec.custom_principal([(datetime.date(2026, 1, 1), Money(50_000.0, "USD"))])
        >>> spec is not None
        True
        """
        ...

    @staticmethod
    def sculpted(
        items: list[tuple[datetime.date, Money]],
    ) -> AmortizationSpec:
        """
        Replay signed installments that can capitalize unpaid coupon interest.

        Parameters
        ----------
        items : list[tuple[datetime.date, Money]]
            Chronological pairs of coupon accrual end dates and signed installments
            in the loan currency. Positive amounts repay principal. A negative
            amount reduces cash interest and adds its magnitude to principal
            as payment in kind (PIK). The schedule builder checks each repayment
            against outstanding principal and each PIK amount against cash interest.

        Returns
        -------
        AmortizationSpec
            A sculpted schedule with the supplied dates and signed amounts.

        Raises
        ------
        TypeError
            If an item lacks a date-like value or a Money amount.
        ValueError
            If an item contains an invalid calendar date.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> from finstack_quant.core.money import Money
        >>> terms = AmortizationSpec.sculpted([(datetime.date(2026, 1, 1), Money(-10, "USD"))])
        >>> terms.kind
        'sculpted'
        """
        ...

    @staticmethod
    def level_payment(
        start: datetime.date | str | None = None,
        end: datetime.date | str | None = None,
        final_notional: Money | None = None,
        amortization_periods: int | None = None,
        reset_policy: str = "reamortize_on_reset",
    ) -> AmortizationSpec:
        """
        Annuity / level total debt service (principal plus cash interest) over active coupon boundaries.

        Parameters
        ----------
        start : datetime.date | str | None, default None
            Optional economic grace/IO end date; level-payment installments
            occur on coupon accrual boundaries strictly after ``start``.
        end : datetime.date | str | None, default None
            Optional economic end of level-payment amortization (defaults to
            the terminal coupon accrual boundary).
        final_notional : Money | None, default None
            Optional target balloon principal at ``end``; mutually exclusive
            with ``amortization_periods``.
        amortization_periods : int | None, default None
            Optional total amortization period count (may exceed remaining
            loan periods to imply a natural balloon); mutually exclusive with
            ``final_notional``.
        reset_policy : str, default "reamortize_on_reset"
            Reset behavior on floating or step-up rate changes:
            ``"reamortize_on_reset"``, ``"fixed_payment_cap_zero"``, or
            ``"fixed_payment_negative_amort"``.

        Returns
        -------
        AmortizationSpec
            A level-payment amortization rule.

        Raises
        ------
        ValueError
            If ``reset_policy`` is unrecognized or either date cannot be parsed.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> AmortizationSpec.level_payment(amortization_periods=360).kind
        'level_payment'
        """
        ...

    @staticmethod
    def weighted_schedule(
        weights: list[float],
        start: datetime.date | str | None = None,
        end: datetime.date | str | None = None,
        final_notional: Money | None = None,
    ) -> AmortizationSpec:
        """
        Period-weighted scheduled amortization across active coupon boundaries in ``(start, end]``.

        Parameters
        ----------
        weights : list[float]
            Non-negative period weights aligned 1-to-1 with active coupon
            boundaries; normalized by their sum to distribute
            ``funded_principal - final_notional``.
        start : datetime.date | str | None, default None
            Optional economic grace/IO end date; weights apply to boundaries
            strictly after ``start``.
        end : datetime.date | str | None, default None
            Optional economic end date (defaults to the terminal coupon
            accrual boundary).
        final_notional : Money | None, default None
            Optional target remaining principal after the weighted schedule
            completes (defaults to zero).

        Returns
        -------
        AmortizationSpec
            A period-weighted amortization rule.

        Raises
        ------
        ValueError
            If either date cannot be parsed.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> AmortizationSpec.weighted_schedule([1.0, 2.0, 2.0, 1.0]).kind
        'weighted_schedule'
        """
        ...

    @property
    def kind(self) -> str:
        """
        Return the snake-case name of the active amortization rule.

        Returns
        -------
        str
            One of ``none``, ``linear_to``, ``step_remaining``,
            ``percent_of_original_per_period``, ``percent_of_remaining_per_period``,
            ``linear_between``, ``custom_principal``, ``sculpted``, ``level_payment``
            or ``weighted_schedule``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def final_notional(self) -> Money | None:
        """
        Target notional for ``linear_to``, ``level_payment``, or ``weighted_schedule``, else ``None``.

        Returns
        -------
        Money | None
            Target remaining notional if configured on the variant, else ``None``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def schedule(self) -> list[tuple[datetime.date, Money]] | None:
        """
        ``(date, remaining)`` pairs for ``step_remaining``, else ``None``.

        Returns
        -------
        list[tuple[datetime.date, Money]] | None
            ``(date, remaining)`` pairs for ``step_remaining``, else ``None``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fraction(self) -> Decimal | None:
        """
        Exact share of original or remaining principal repaid at each coupon boundary.

        Returns
        -------
        decimal.Decimal | None
            Fraction in ``[0, 1]`` for either per-period percentage rule.
            Other rules return ``None``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def window(self) -> tuple[datetime.date, datetime.date] | None:
        """
        ``(start, end)`` dates for ``linear_between``, else ``None``.

        Returns
        -------
        tuple[datetime.date, datetime.date] | None
            ``(start, end)`` dates for ``linear_between``, else ``None``.

        Raises
        ------
        ValueError
            If a date cannot be converted.
        """
        ...

    @property
    def items(self) -> list[tuple[datetime.date, Money]] | None:
        """
        Read dated principal installments for ``custom_principal`` or ``sculpted``.

        Returns
        -------
        list[tuple[datetime.date, Money]] | None
            Pairs of economic dates and loan-currency amounts. Negative sculpted
            installments capitalize unpaid interest. Other rules return ``None``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def amortization_periods(self) -> int | None:
        """
        Total amortization period count for ``level_payment``, else ``None``.

        Returns
        -------
        int | None
            Configured amortization periods when ``kind == "level_payment"``, else ``None``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def reset_policy(self) -> str | None:
        """
        Rate-reset policy label for ``level_payment``, else ``None``.

        Returns
        -------
        str | None
            ``"reamortize_on_reset"``, ``"fixed_payment_cap_zero"``, or
            ``"fixed_payment_negative_amort"`` when ``kind == "level_payment"``,
            else ``None``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def weights(self) -> list[float] | None:
        """
        Period weights for ``weighted_schedule``, else ``None``.

        Returns
        -------
        list[float] | None
            List of non-negative period weights when ``kind == "weighted_schedule"``, else ``None``.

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
            If the rule has invalid amounts, dates or weights, including non-finite weights.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> isinstance(AmortizationSpec.NONE.to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> AmortizationSpec:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        AmortizationSpec
            Reconstructed value.

        Raises
        ------
        ValueError
            If the JSON is malformed, carries unknown fields, has invalid
            amounts, dates or weights, or supplies a per-period fraction other than an exact decimal string in ``[0, 1]``.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import AmortizationSpec
        >>> value = AmortizationSpec.NONE
        >>> AmortizationSpec.from_json(value.to_json()).to_json() == value.to_json()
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

class Notional:
    """
    Dated opening balance and explicit amortization rule.

    Combines an initial principal amount with an :class:`AmortizationSpec`
    describing how it evolves over the life of the leg.

    Examples
    --------
    >>> from finstack_quant.cashflows.builder import AmortizationSpec, Notional
    >>> from finstack_quant.core.money import Money
    >>> n = Notional(Money(1_000_000.0, "USD"), "2025-01-15", AmortizationSpec.NONE)
    >>> n.initial.amount
    1000000.0
    """

    def __init__(
        self,
        initial: Money,
        opening_date: datetime.date | str,
        amort: AmortizationSpec,
    ) -> None:
        """
        Construct a notional and check its terms independently of future funding.

        Parameters
        ----------
        initial : Money
            Initial principal amount outstanding at leg inception.
        opening_date : datetime.date | str
            Economic date before any same-day principal activity, as a date or ISO date string.
        amort : AmortizationSpec
            Scheduled repayment rule. Choose ``AmortizationSpec.NONE`` for no scheduled reductions.

        Raises
        ------
        TypeError
            If the opening date or rule is omitted, or supplied with an unsupported type.
        ValueError
            If the opening date is invalid, *initial* is negative, or the rule
            contains invalid amounts, currencies, weights or dates. A linear
            target cannot exceed the opening balance. Schedule construction
            checks the live stock on each economic date.
        """
        ...

    @property
    def opening_date(self) -> datetime.date:
        """
        Economic date of the opening balance.

        Returns
        -------
        datetime.date
            The date before whose movements the opening balance applies.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def initial(self) -> Money:
        """
        Initial principal amount.

        Returns
        -------
        Money
            The principal amount outstanding at leg inception.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def currency(self) -> str:
        """
        Currency of the notional.

        Returns
        -------
        str
            ISO-4217 currency code of the initial notional amount.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def validate(self) -> None:
        """
        Validate a standalone notional assuming no extra funding for its balloon.

        Step targets and custom repayments are checked for finite,
        nonnegative amounts in the notional currency. Step dates must be
        strictly increasing. The builder checks each event against the live
        balance after prior draws and PIK; these rules have no initial-notional
        cap or requirement for successive step targets to decrease.

        Raises
        ------
        ValueError
            If the notional or amortization parameters are invalid, including
            a currency mismatch, a negative amount, unordered step dates, or
            a linear, level-payment or weighted balloon above the opening
            balance. For a funded schedule use the schedule's own validation.
        """
        ...

    @property
    def amort(self) -> AmortizationSpec:
        """
        Amortization rule.

        Returns
        -------
        AmortizationSpec
            Amortization rule.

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
        >>> from finstack_quant.cashflows.builder import AmortizationSpec, Notional
        >>> from finstack_quant.core.money import Money
        >>> isinstance(Notional(Money(1.0, "USD"), "2025-01-15", AmortizationSpec.NONE).to_json(), str)
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> Notional:
        """
        Deserialize from the canonical JSON wire form (strict field names).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        Notional
            Reconstructed notional. Draws and capitalized interest are
            checked against its targets when a schedule is built.

        Raises
        ------
        ValueError
            If the JSON is malformed, carries unknown fields, or contains
            a negative opening balance or an invalid amortization rule.

        Examples
        --------
        >>> from finstack_quant.cashflows.builder import AmortizationSpec, Notional
        >>> from finstack_quant.core.money import Money
        >>> value = Notional(Money(1.0, "USD"), "2025-01-15", AmortizationSpec.NONE)
        >>> Notional.from_json(value.to_json()).to_json() == value.to_json()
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
