"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/capital_structure.rs``."""

from __future__ import annotations

import datetime
from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import CapitalStructureSummaryPlots
from finstack_quant.statements import FinancialModelSpec, StatementResult
from finstack_quant._wire.statements_analytics import CapitalStructureSummaryConfig

class CapitalStructureTranche(_FactoryOnly):
    """
    One debt instrument's row in a :class:`CapitalStructureSummary`.

    Tranches in one payment class are pari passu, so the figures through a class
    are the same on every tranche of the class: they count the whole class and
    every class senior to it.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CapitalStructureTranche
    >>> tranche = CapitalStructureTranche.from_json(
    ...     '{"id": "TLB", "kind": "term_loan", "rank": 0, "payment_class": "1L",'
    ...     ' "native_balance": {"amount": "400", "currency": "USD"},'
    ...     ' "balance": {"amount": "400", "currency": "USD"}, "share_of_debt": 0.5,'
    ...     ' "maturity": "2029-06-30", "cumulative_debt": {"amount": "800", "currency": "USD"},'
    ...     ' "leverage": 2.0, "interest_coverage": 10.0,'
    ...     ' "ltm_interest": {"amount": "20", "currency": "USD"}}'
    ... )
    >>> tranche.id, tranche.kind, tranche.rank, tranche.payment_class
    ('TLB', 'term_loan', 0, '1L')
    >>> tranche.balance.amount, tranche.share_of_debt, tranche.maturity.isoformat()
    (400.0, 0.5, '2029-06-30')
    >>> tranche.cumulative_debt.amount, tranche.leverage, tranche.interest_coverage, tranche.ltm_interest.amount
    (800.0, 2.0, 10.0, 20.0)
    """

    @staticmethod
    def from_json(json: str) -> CapitalStructureTranche:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``CapitalStructureTranche`` (the shape ``to_json`` writes).

        Returns
        -------
        CapitalStructureTranche
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CapitalStructureTranche
        >>> try:
        ...     CapitalStructureTranche.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            The tranche as canonical JSON.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Return ``repr(self)``.

        Returns
        -------
        str
            A one-line summary of the tranche.
        """
        ...

    @property
    def id(self) -> str:
        """
        Instrument identifier in the capital structure.

        Returns
        -------
        str
            The identifier.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def kind(
        self,
    ) -> Literal[
        "bond",
        "convertible_bond",
        "term_loan",
        "revolving_credit",
        "operating_lease",
        "finance_lease",
        "preferred_equity",
        "other_debt_like",
    ]:
        """
        Instrument or claim type.

        Returns
        -------
        Literal["bond", "convertible_bond", "term_loan", "revolving_credit", "operating_lease", "finance_lease", "preferred_equity", "other_debt_like"]
            Debt instrument or debt-like claim classification; hedges never appear.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rank(self) -> int:
        """
        Seniority rank of the payment class; ``0`` is most senior.

        Returns
        -------
        int
            The rank, ``0`` on every tranche when the waterfall declares no payment classes.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def payment_class(self) -> str | None:
        """
        Identifier of the payment class.

        Returns
        -------
        str | None
            The class id, or ``None`` when the waterfall declares no payment classes.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def native_balance(self) -> Money:
        """
        Debt balance at the reporting period in the tranche's native currency.

        Returns
        -------
        Money
            Native-currency balance before any reporting-currency FX conversion.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def balance(self) -> Money:
        """
        Debt balance at the end of the reporting period.

        Returns
        -------
        Money
            The balance; for a revolver this is the drawn balance, not the commitment.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def share_of_debt(self) -> float | None:
        """
        Balance over total debt, as a decimal (``0.25`` means 25%).

        Returns
        -------
        float | None
            The share, or ``None`` when total debt is not positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def maturity(self) -> datetime.date | None:
        """
        Final contractual maturity of the instrument, or ``None`` for perpetual/undated claims.

        Returns
        -------
        datetime.date | None
            The maturity date, or ``None`` when the claim has no fixed maturity.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cumulative_debt(self) -> Money:
        """
        Total balance of this payment class and every class senior to it.

        Returns
        -------
        Money
            The balance through this class.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def leverage(self) -> float | None:
        """
        Cumulative debt over LTM EBITDA, in turns (``3.5`` means 3.5x).

        Returns
        -------
        float | None
            The multiple, or ``None`` when LTM EBITDA is partial or not positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def net_leverage(self) -> float | None:
        """
        Cumulative debt minus cash over LTM EBITDA, in turns.

        Returns
        -------
        float | None
            Net leverage through this class, or ``None`` without ``cash_node``
            or positive LTM EBITDA.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def interest_coverage(self) -> float | None:
        """
        LTM EBITDA over the LTM interest of this class and every class senior to it, in turns.

        Returns
        -------
        float | None
            The multiple, or ``None`` when LTM EBITDA is partial or not positive, or that interest is unavailable or not positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cash_interest_coverage(self) -> float | None:
        """
        LTM EBITDA over cumulative LTM cash interest (excluding PIK) through this class.

        Returns
        -------
        float | None
            Cash interest coverage in turns, or ``None`` when LTM EBITDA or
            cumulative cash interest is unavailable or non-positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ltm_interest(self) -> Money | None:
        """
        This tranche's cash plus PIK interest expense over the LTM window.

        Returns
        -------
        Money | None
            The sum, or ``None`` when the window is short or the instrument has no cashflows in one of its periods.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ltm_cash_interest(self) -> Money | None:
        """
        This tranche's LTM cash interest expense (excluding PIK) in reporting currency.

        Returns
        -------
        Money | None
            LTM cash interest, or ``None`` when LTM interest is unavailable.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ltm_pik_interest(self) -> Money | None:
        """
        This tranche's LTM PIK interest expense in reporting currency.

        Returns
        -------
        Money | None
            LTM PIK accrual, or ``None`` when LTM interest is unavailable.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def commitment(self) -> Money | None:
        """
        Revolving-credit total commitment in reporting currency, or ``None`` for non-revolvers.

        Returns
        -------
        Money | None
            Total facility commitment at the reporting period.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def lc_outstanding(self) -> Money | None:
        """
        Revolving-credit letters of credit outstanding in reporting currency.

        Returns
        -------
        Money | None
            Outstanding LC balance reducing revolver availability, or ``None``.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def undrawn_capacity(self) -> Money | None:
        """
        Revolving-credit undrawn cash availability in reporting currency.

        Returns
        -------
        Money | None
            Undrawn availability ``commitment - drawn - lc_outstanding``, or ``None``.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def utilization(self) -> float | None:
        """
        Revolver utilization ``(balance + lc_outstanding) / commitment`` as a decimal.

        Returns
        -------
        float | None
            Decimal utilization share in ``[0, 1]``, or ``None`` when commitment
            is absent or non-positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rate_kind(self) -> Literal["fixed", "floating"] | None:
        """
        Fixed versus floating coupon rate classification.

        Returns
        -------
        Literal["fixed", "floating"] | None
            ``"fixed"``, ``"floating"``, or ``None`` when unclassified.
        Raises
        ------
        ValueError
            If the stored variant cannot be converted to its canonical label.
        """
        ...

    @property
    def effective_rate(self) -> float | None:
        """
        Realized annual effective cost of debt (``ltm_interest / balance``) as a decimal.

        Returns
        -------
        float | None
            Decimal annualized rate (``0.065`` means 6.5%), or ``None`` when
            LTM interest is unavailable or balance is non-positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class MaturityWallBucket(_FactoryOnly):
    """
    Outstanding balance falling due in one calendar year, a bar of the maturity wall.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import MaturityWallBucket
    >>> bucket = MaturityWallBucket.from_json(
    ...     '{"year": 2029, "amount": {"amount": "500", "currency": "USD"}, "share_of_debt": 0.5}'
    ... )
    >>> bucket.year, bucket.amount.amount, bucket.share_of_debt
    (2029, 500.0, 0.5)
    """

    @staticmethod
    def from_json(json: str) -> MaturityWallBucket:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``MaturityWallBucket`` (the shape ``to_json`` writes).

        Returns
        -------
        MaturityWallBucket
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import MaturityWallBucket
        >>> try:
        ...     MaturityWallBucket.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            The bucket as canonical JSON.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Return ``repr(self)``.

        Returns
        -------
        str
            A one-line summary of the bucket.
        """
        ...

    @property
    def year(self) -> int:
        """
        Calendar year of the final maturities in this bucket.

        Returns
        -------
        int
            The four-digit calendar year, such as ``2029``.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def amount(self) -> Money:
        """
        Balance at the reporting period of the tranches maturing in :attr:`year`.

        Returns
        -------
        Money
            The amount.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def share_of_debt(self) -> float | None:
        """
        Amount over total debt, as a decimal.

        Returns
        -------
        float | None
            The share, or ``None`` when total debt is not positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class CapitalStructureSummary(_FactoryOnly):
    """
    Debt stack by seniority at one period, returned by :func:`capital_structure_summary`.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import capital_structure_summary
    >>> quarters = ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q4", None)
    >>> _ = builder.value("ebitda", [(quarter, 50_000.0) for quarter in quarters])
    >>> _ = builder.value("cash", [(quarter, 100_000.0) for quarter in quarters])
    >>> usd = Currency("USD")
    >>> from finstack_quant.valuations.instruments import Bond
    >>> spec = {
    ...     "fixed": {
    ...         "coupon_type": "cash",
    ...         "rate": "0.05",
    ...         "schedule": {
    ...             "frequency": {"count": 6, "unit": "months"},
    ...             "day_count": "30_360",
    ...             "business_day_convention": "following",
    ...             "calendar_id": "weekends_only",
    ...             "stub": "short_front",
    ...             "grid": "natural",
    ...             "payment_lag_days": 0,
    ...             "adjust_accrual_dates": False,
    ...         },
    ...     }
    ... }
    >>> senior = (
    ...     Bond
    ...     .builder()
    ...     .id("SENIOR")
    ...     .notional(Money(1_000_000.0, usd))
    ...     .issue_date(date(2024, 1, 1))
    ...     .maturity(date(2029, 6, 1))
    ...     .cashflow_spec(spec)
    ...     .quote_compounding("semi_annual")
    ...     .discount_curve_id("USD-OIS")
    ...     .build()
    ... )
    >>> _ = builder.add_debt("SENIOR", senior)
    >>> model = builder.build()
    >>> summary = capital_structure_summary(
    ...     Evaluator().evaluate(model), model, {"period": "2025Q4", "ebitda_node": "ebitda", "cash_node": "cash"}
    ... )
    >>> summary.as_of, summary.currency, summary.total_debt.amount
    ('2025Q4', 'USD', 1000000.0)
    >>> summary.cash.amount, summary.net_debt.amount, summary.ltm_ebitda.amount
    (100000.0, 900000.0, 200000.0)
    >>> summary.ltm_periods_required, summary.ltm_periods_found
    (4, 4)
    >>> summary.total_leverage, summary.net_leverage, summary.total_coverage
    (5.0, 4.5, 4.0)
    >>> [tranche.id for tranche in summary.tranches], [bucket.year for bucket in summary.maturity_wall]
    (['SENIOR'], [2029])
    """

    @staticmethod
    def from_json(json: str) -> CapitalStructureSummary:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``CapitalStructureSummary`` (the shape ``to_json`` writes).

        Returns
        -------
        CapitalStructureSummary
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CapitalStructureSummary
        >>> try:
        ...     CapitalStructureSummary.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            The summary as canonical JSON.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            :meth:`from_json` and the ``to_json`` text.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Return ``repr(self)``.

        Returns
        -------
        str
            A one-line summary of the summary.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        One row per tranche as an ``ArrowTable``, by rank then model declaration order.

        Returns
        -------
        ArrowTable
            Columns ``id``, ``kind``, ``rank``, ``payment_class``, ``balance``,
            ``share_of_debt``, ``maturity`` (ISO string), ``cumulative_debt``,
            ``leverage``, ``interest_coverage`` and ``ltm_interest``, with amounts in
            :attr:`currency` as floats and undefined figures as null.

        Raises
        ------
        ValueError
            If the table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        One row per tranche, by rank then model declaration order.

        Returns
        -------
        pd.DataFrame
            Columns ``id``, ``kind``, ``rank``, ``payment_class``, ``balance``,
            ``share_of_debt``, ``maturity`` (ISO string), ``cumulative_debt``,
            ``leverage``, ``interest_coverage`` and ``ltm_interest``, with amounts in
            :attr:`currency` as floats and undefined figures as ``NaN``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the frame cannot be constructed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        One row per tranche as a Polars ``DataFrame``, by rank then model declaration order.

        Returns
        -------
        polars.DataFrame
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the frame cannot be constructed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        One row per tranche as a ``pyarrow.Table``, by rank then model declaration order.

        Returns
        -------
        pyarrow.Table
            Columns match :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the table cannot be constructed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @property
    def plot(self) -> CapitalStructureSummaryPlots:
        """
        Charts of this summary.

        ``summary.plot()`` shows debt outstanding by maturity year, and
        ``summary.plot(scheduled=True)`` the scheduled principal payments.
        See :class:`~finstack_quant.reporting.accessors.CapitalStructureSummaryPlots`.

        Returns
        -------
        CapitalStructureSummaryPlots
            Chart helper bound to this summary.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def as_of(self) -> str:
        """
        Reporting period identifier, such as ``2025Q4``.

        Returns
        -------
        str
            The period the balances are read at and the LTM window ends at.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def currency(self) -> str:
        """
        ISO-4217 code of the currency every tranche and monetary node is in.

        Returns
        -------
        str
            The currency code.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_debt(self) -> Money:
        """
        Sum of tranche balances at the reporting period.

        Returns
        -------
        Money
            The total, with revolvers at their drawn balance and hedges excluded.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cash(self) -> Money | None:
        """
        Cash balance at the reporting period.

        Returns
        -------
        Money | None
            The balance, or ``None`` without a ``cash_node``.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def net_debt(self) -> Money | None:
        """
        Total debt less cash.

        Returns
        -------
        Money | None
            The amount, negative when cash exceeds debt, or ``None`` without a ``cash_node``.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_commitment(self) -> Money:
        """
        Sum of revolving-credit commitments at the reporting period.

        Returns
        -------
        Money
            Total commitment in reporting currency (zero when no revolvers exist).
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_undrawn_capacity(self) -> Money:
        """
        Sum of revolving-credit undrawn cash availability at the reporting period.

        Returns
        -------
        Money
            Total undrawn capacity in reporting currency (zero when none exists).
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_liquidity(self) -> Money | None:
        """
        Cash plus total undrawn revolver capacity at the reporting period.

        Returns
        -------
        Money | None
            Total liquidity in reporting currency, or ``None`` without ``cash_node``.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ltm_ebitda(self) -> Money | None:
        """
        EBITDA summed over the LTM window.

        Returns
        -------
        Money | None
            The sum, reported when zero or negative, or ``None`` when the window is short.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ltm_periods_required(self) -> int:
        """
        Periods a full LTM window holds at the reporting period's frequency.

        Returns
        -------
        int
            4 for quarters, 12 for months; for a daily model, the model's days in the
            trailing twelve months plus any calendar days of that year before its first day.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ltm_periods_found(self) -> int:
        """
        Periods of the LTM window that are in the model and hold an EBITDA value.

        Returns
        -------
        int
            The count; below :attr:`ltm_periods_required` the ratios are ``None``.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_leverage(self) -> float | None:
        """
        Total debt over LTM EBITDA, in turns.

        Returns
        -------
        float | None
            The multiple, or ``None`` when LTM EBITDA is partial or not positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def net_leverage(self) -> float | None:
        """
        Net debt over LTM EBITDA, in turns.

        Returns
        -------
        float | None
            The multiple, negative when cash exceeds debt, or ``None`` without a ``cash_node`` or when LTM EBITDA is partial or not positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_coverage(self) -> float | None:
        """
        LTM EBITDA over the LTM interest of every tranche, in turns.

        Returns
        -------
        float | None
            The multiple, or ``None`` when LTM EBITDA is partial or not positive, or that interest is unavailable or not positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_cash_coverage(self) -> float | None:
        """
        LTM EBITDA over total LTM cash interest (excluding PIK), in turns.

        Returns
        -------
        float | None
            Cash interest coverage, or ``None`` when EBITDA or cash interest is
            unavailable or non-positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ebitda_less_capex_coverage(self) -> float | None:
        """
        ``(LTM EBITDA - LTM CapEx) / LTM cash interest`` across all tranches.

        Returns
        -------
        float | None
            Coverage multiple in turns, or ``None`` without ``capex_node`` or
            when inputs are unavailable or non-positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def weighted_average_maturity_years(self) -> float | None:
        """
        Balance-weighted average remaining maturity in years (ACT/365.25).

        Returns
        -------
        float | None
            Weighted average maturity in years across dated positive-balance tranches,
            or ``None`` when none exist.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def weighted_average_cost_of_debt(self) -> float | None:
        """
        Balance-weighted average effective annual cost of debt as a decimal.

        Returns
        -------
        float | None
            Decimal rate (``0.075`` means 7.5%), or ``None`` when effective rates
            are unavailable or total debt is non-positive.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rate_mix(self) -> dict[str, Any]:
        """
        Fixed versus floating debt composition and active interest-rate hedge coverage.

        Returns
        -------
        dict[str, Any]
            Serialized ``DebtRateMix`` with ``fixed_debt``, ``floating_debt``,
            ``hedged_notional``, and ``fixed_and_hedged_share``.
        Raises
        ------
        ValueError
            If the stored rate mix cannot be serialized.
        """
        ...

    @property
    def near_term_maturities_12m(self) -> Money:
        """
        Scheduled principal (amortization plus maturities) due within 12 calendar months.

        Returns
        -------
        Money
            Near-term principal due within 12 months in reporting currency.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def near_term_maturities_24m(self) -> Money:
        """
        Scheduled principal (amortization plus maturities) due within 24 calendar months.

        Returns
        -------
        Money
            Near-term principal due within 24 months in reporting currency.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tranches(self) -> list[CapitalStructureTranche]:
        """
        Tranches by rank, then model declaration order.

        Returns
        -------
        list[CapitalStructureTranche]
            The tranches, zero balances included.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def maturity_wall(self) -> list[MaturityWallBucket]:
        """
        Non-zero balances by calendar year of final maturity, ascending.

        Returns
        -------
        list[MaturityWallBucket]
            The buckets, using the balance at the reporting period and ignoring any scheduled amortization after it.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def scheduled_maturity_wall(self) -> list[MaturityWallBucket]:
        """
        Amortization-aware scheduled principal due by calendar year, ascending.

        Returns
        -------
        list[MaturityWallBucket]
            Yearly scheduled principal amortization plus residual bullet maturities.
        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_conversions(self) -> list[dict[str, Any]]:
        """
        Audited period-end FX conversions applied when consolidating multi-currency debt.

        Returns
        -------
        list[dict[str, Any]]
            Serialized ``FxConversionRecord`` entries applied at ``as_of``.
        Raises
        ------
        ValueError
            If the stored FX records cannot be serialized.
        """
        ...

def capital_structure_summary(
    results: StatementResult,
    model: FinancialModelSpec,
    config: CapitalStructureSummaryConfig,
) -> CapitalStructureSummary:
    """
    Summarize the debt stack by seniority at one period.

    Only bonds, convertible bonds, term loans and revolvers are debt; swaps,
    cap/floors and swaptions are left out of balances and interest, including when a
    payment class names them. Seniority is the rank of the waterfall's payment classes.
    A model with no waterfall or no payment classes has one implicit class: every
    tranche has rank ``0`` and no class id.

    LTM EBITDA and LTM interest sum the twelve calendar months of model periods ending at
    the reporting period (4 quarters, 12 months, and on a daily model every calendar or
    business day of the trailing year), the slots ``ttm()`` reads in a formula. A
    window with a slot missing from the model or a slot where the EBITDA node has no
    value is never annualised or partially summed: LTM EBITDA and every ratio are
    ``None``, and ``ltm_periods_found`` says how many slots held. A zero or negative LTM
    EBITDA also gives ``None`` ratios, not a negative multiple. Interest is cash plus
    PIK. Where an instrument has no cashflows in an earlier slot, its LTM interest and
    the coverage through its class and every class junior to it are ``None``.

    Parameters
    ----------
    results : StatementResult
        Evaluated statement results, holding ``cs_cashflows`` and both
        configured nodes. A scalar EBITDA or cash node is read as an amount in the debt
        currency.
    model : FinancialModelSpec
        Model, whose capital structure gives the instruments, their
        declaration order and the payment classes, and whose periods bound the LTM
        window.
    config : CapitalStructureSummaryConfig
        ``CapitalStructureSummaryConfig`` document, a dict: ``period`` (the
        reporting period, such as ``"2025Q4"``), ``ebitda_node`` (required; the node
        holding EBITDA for each single period, never inferred from a conventional name)
        and ``cash_node`` (optional; the node holding the period-end cash balance,
        omitted means no cash, net debt or net leverage).

    Returns
    -------
    CapitalStructureSummary
        Tranches by rank and declaration order, the ratios through each class and the
        maturity wall.

    Raises
    ------
    ValueError
        If ``config`` is malformed; the model has no capital
        structure, or no debt instruments once hedges are excluded; ``cs_cashflows`` is
        absent; the period is not in the model; a configured node is not in ``results``,
        or the cash node has no value at the period; an instrument has no cashflows at
        the period or is in no class while payment classes are declared; a consumed value
        or ratio is non-finite; tranches are in more than one currency (no FX is applied);
        or the EBITDA or cash node is monetary in a currency other than the debt's.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import capital_structure_summary
    >>> quarters = ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    >>> builder = ModelBuilder("borrower")
    >>> _ = builder.periods("2025Q1..Q4", None)
    >>> _ = builder.value("ebitda", [(quarter, 50_000.0) for quarter in quarters])
    >>> _ = builder.value("cash", [(quarter, 100_000.0) for quarter in quarters])
    >>> usd = Currency("USD")
    >>> from finstack_quant.valuations.instruments import Bond
    >>> spec = {
    ...     "fixed": {
    ...         "coupon_type": "cash",
    ...         "rate": "0.05",
    ...         "schedule": {
    ...             "frequency": {"count": 6, "unit": "months"},
    ...             "day_count": "30_360",
    ...             "business_day_convention": "following",
    ...             "calendar_id": "weekends_only",
    ...             "stub": "short_front",
    ...             "grid": "natural",
    ...             "payment_lag_days": 0,
    ...             "adjust_accrual_dates": False,
    ...         },
    ...     }
    ... }
    >>> senior = (
    ...     Bond
    ...     .builder()
    ...     .id("SENIOR")
    ...     .notional(Money(1_000_000.0, usd))
    ...     .issue_date(date(2024, 1, 1))
    ...     .maturity(date(2029, 6, 1))
    ...     .cashflow_spec(spec)
    ...     .quote_compounding("semi_annual")
    ...     .discount_curve_id("USD-OIS")
    ...     .build()
    ... )
    >>> _ = builder.add_debt("SENIOR", senior)
    >>> model = builder.build()
    >>> results = Evaluator().evaluate(model)
    >>> summary = capital_structure_summary(results, model, {"period": "2025Q4", "ebitda_node": "ebitda"})
    >>> summary.total_leverage
    5.0
    >>> summary.net_leverage is None
    True
    >>> short = capital_structure_summary(results, model, {"period": "2025Q3", "ebitda_node": "ebitda"})
    >>> short.ltm_periods_found, short.total_leverage is None
    (3, True)
    """
    ...
