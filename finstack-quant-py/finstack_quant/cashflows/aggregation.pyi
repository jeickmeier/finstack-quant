"""
Currency-preserving aggregation of dated cashflows into periods and totals.

Typed bindings for ``finstack_quant_cashflows::aggregation``.
:func:`aggregate_by_period` groups dated flows into reporting periods while
preserving currency separation; :func:`cash_total` totals flows in one
currency, rejecting mismatches; and :func:`calendar_year_ladder` totals
principal and other cash by payment year and currency.

Examples
--------
>>> import datetime
>>> from finstack_quant.cashflows.aggregation import aggregate_by_period
>>> from finstack_quant.core.dates import build_periods
>>> from finstack_quant.core.money import Money
>>> flows = [(datetime.date(2025, 1, 1), Money(10.0, "USD")), (datetime.date(2025, 1, 2), Money(5.0, "USD"))]
>>> aggregate_by_period(flows, build_periods("2025M01..M01"))["2025M01"]["USD"].amount
15.0

"""

from __future__ import annotations

import datetime
from typing import Any

import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.cashflow import CashFlow
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import PeriodPlan
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable

__all__ = [
    "PeriodAggregation",
    "aggregate_by_period",
    "calendar_year_ladder",
    "cash_total",
]

class PeriodAggregation(_FactoryOnly):
    """
    Per-period, per-currency totals from :func:`aggregate_by_period` or
    ``InstrumentCashflowEnvelope.native_pv_by_period``.

    Read-only mapping ``{period_id_label: {currency_code: Money}}``
    (``agg["2025Q1"]["USD"]``, ``"2025Q1" in agg``, ``len(agg)``) plus tidy
    ``to_arrow()``, ``to_pandas()``, ``to_polars()``, and ``to_pyarrow()``
    exports with one ``(period, currency, amount)`` row per cell.
    Amounts are never FX-converted. Aggregators omit periods receiving no flows;
    the complete reporting calendar is retained on ``plan``. Tabular amounts
    are exact major-unit decimal strings.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.cashflows.aggregation import aggregate_by_period
    >>> from finstack_quant.core.dates import build_periods
    >>> from finstack_quant.core.money import Money
    >>> agg = aggregate_by_period([(datetime.date(2025, 3, 15), Money(100.0, "USD"))], build_periods("2025Q1..Q4"))
    >>> agg.periods
    ['2025Q1']
    >>> agg.get_period("2025Q1")["USD"].amount
    100.0
    """

    @property
    def plan(self) -> PeriodPlan:
        """Return the full reporting calendar, including periods with no contribution.

        Returns
        -------
        PeriodPlan
            The Gregorian or fiscal plan with actual and forecast flags.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def periods(self) -> list[str]:
        """
        Contributing period labels in reporting order.

        Returns
        -------
        list[str]
            Period labels such as ``"2025Q1"``.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def get_period(self, period: str) -> dict[str, Money] | None:
        """Read the currency totals for one period.

        Parameters
        ----------
        period : str
            Period label that ``PeriodId.parse`` accepts, such as ``"2025Q1"``.

        Returns
        -------
        dict[str, Money] or None
            Independent dictionary of currency totals, with no FX conversion.
            Returns ``None`` for an in-plan period with no flow. Editing the dictionary does not change
            the aggregation.

        Raises
        ------
        ValueError
            If ``period`` is malformed or outside the plan.
        """
        ...

    def get_amount(self, period: str, currency: Currency | str) -> Money | None:
        """
        Total for one ``(period, currency)`` cell.

        Parameters
        ----------
        period : str
            Period label that ``PeriodId.parse`` accepts, such as ``"2025Q1"``.
        currency : Currency or str
            ISO 4217 currency of the requested total.

        Returns
        -------
        Money or None
            Total in ``currency`` for ``period``; ``None`` when absent.

        Raises
        ------
        ValueError
            If ``period`` is malformed or outside the plan or ``currency`` is not a valid
            ISO 4217 code.
        """
        ...

    def __getitem__(self, period: str) -> dict[str, Money]:
        """
        ``{currency_code: Money}`` for one period label.

        Parameters
        ----------
        period : str
            Period label accepted by ``PeriodId.parse``, such as ``"2025Q1"``.

        Returns
        -------
        dict[str, Money]
            Per-currency totals of that period.

        Raises
        ------
        KeyError
            If the period received no contributions.
        ValueError
            If the label is malformed or outside the plan.
        """
        ...

    def __contains__(self, period: str) -> bool:
        """
        Whether an in-plan period has any contributions.

        Parameters
        ----------
        period : str
            Period label accepted by ``PeriodId.parse``, such as ``"2025Q1"``.

        Returns
        -------
        bool
            ``True`` when the period has contributions.

        Raises
        ------
        ValueError
            If the period label is malformed or outside the plan.
        """
        ...

    def __len__(self) -> int:
        """
        Number of periods receiving contributions.

        Returns
        -------
        int
            Count of period entries.

        Notes
        -----
        This method does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the full plan and ordered native Money contributions to JSON.

        Returns
        -------
        str
            JSON document; round-trips through :meth:`from_json`.

        Raises
        ------
        ValueError
            If a total cannot be represented in JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PeriodAggregation:
        """
        Deserialize from the JSON produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document.

        Returns
        -------
        PeriodAggregation
            Reconstructed totals whose currency keys match their monetary amounts.

        Raises
        ------
        ValueError
            If the plan is invalid, a row lies outside it, rows repeat or are unordered,
            a currency disagrees with the amount, or the document is malformed.

        Examples
        --------
        >>> from finstack_quant.cashflows.aggregation import PeriodAggregation
        >>> from finstack_quant.cashflows.aggregation import aggregate_by_period
        >>> from finstack_quant.core.dates import build_periods
        >>> empty = aggregate_by_period([], build_periods("2025Q1..Q4"))
        >>> len(PeriodAggregation.from_json(empty.to_json()))
        0
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form.

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If a total cannot be represented in JSON.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Tidy :class:`~finstack_quant.core.table.ArrowTable` with columns ``period, currency, amount``.

        Returns
        -------
        ArrowTable
            One row per non-empty ``(period, currency)`` cell in
            reporting-period order. ``amount`` is an exact decimal string
            in major units of ``currency``.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Tidy ``pandas.DataFrame`` with columns ``period, currency, amount``.

        Returns
        -------
        pandas.DataFrame
            One row per non-empty ``(period, currency)`` cell in
            reporting-period order. ``amount`` is an exact decimal string
            in major units of ``currency``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Tidy ``polars.DataFrame`` with columns ``period, currency, amount``.

        Returns
        -------
        polars.DataFrame
            Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Tidy ``pyarrow.Table`` with columns ``period, currency, amount``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str: ...

def aggregate_by_period(
    flows: list[tuple[datetime.date, Money]],
    periods: PeriodPlan,
) -> PeriodAggregation:
    """
    Aggregate dated flows into reporting periods (half-open ``[start, end)``).

    Parameters
    ----------
    flows : list[tuple[datetime.date, Money]]
        Dated cashflows; unsorted input is sorted internally.
    periods : PeriodPlan
        One Gregorian or fiscal plan of 1 to 100,000 contiguous periods.

    Returns
    -------
    PeriodAggregation
        Mapping-like ``{period_id_label: {currency_code: nominal_sum}}`` with
        ``to_pandas()`` / ``to_polars()`` / ``to_arrow()``; periods with no flows are omitted.

    Raises
    ------
    ValueError
        If the plan is empty, too long, or contains a gap, or
        if a total would overflow Decimal or lose a minor unit.
    TypeError
        If periods is not a PeriodPlan.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.cashflows.aggregation import aggregate_by_period
    >>> from finstack_quant.core.dates import build_periods
    >>> from finstack_quant.core.money import Money
    >>> flows = [(datetime.date(2025, 3, 15), Money(100.0, "USD"))]
    >>> periods = build_periods("2025Q1..Q4")
    >>> aggregate_by_period(flows, periods)["2025Q1"]["USD"].amount
    100.0
    """
    ...

def cash_total(
    flows: list[tuple[datetime.date, Money]],
    currency: Currency | str,
) -> Money:
    """
    Total dated cash that must all be in one currency.

    Parameters
    ----------
    flows : list[tuple[datetime.date, Money]]
        Dated cashflows; every flow must be in ``currency``. The dates have no
        effect on the total.
    currency : Currency or str
        Required currency for every flow and the returned total.

    Returns
    -------
    Money
        Total in ``currency``. Empty ``flows`` returns a zero total.

    Raises
    ------
    ValueError
        If any flow is in another currency; mismatches are rejected, never
        silently converted.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.cashflows.aggregation import cash_total
    >>> from finstack_quant.core.money import Money
    >>> flows = [(datetime.date(2025, 1, 15), Money(50_000.0, "USD"))]
    >>> cash_total(flows, "USD").amount
    50000.0
    """
    ...

def calendar_year_ladder(flows: list[CashFlow]) -> ArrowTable:
    """
    Total cash rows by payment year and currency.

    :meth:`finstack_quant.cashflows.builder.CashFlowSchedule.calendar_year_ladder`
    gives the same table for the cash rows of a schedule.

    Parameters
    ----------
    flows : list[CashFlow]
        Cash rows in any order and currency. Past and future payment dates are
        both counted.

    Returns
    -------
    ArrowTable
        Columns ``year``, ``currency``, ``principal_cash`` (draws, repayments
        and exchanges) and ``other_cash`` (coupons, fees, recoveries and
        settlements), sorted by year and then currency code. Both cash columns
        hold exact decimal strings in major currency units.

    Raises
    ------
    ValueError
        If a row is not cash (``pik`` capitalization, ``defaulted_notional``
        write-down), or a total cannot be represented.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.cashflows.aggregation import calendar_year_ladder
    >>> from finstack_quant.core.cashflow import CashFlow, CFKind
    >>> from finstack_quant.core.money import Money
    >>> coupon = CashFlow(datetime.date(2027, 3, 15), Money(100.0, "USD"), CFKind.FIXED, 0.5)
    >>> maturity = datetime.date(2034, 3, 15)
    >>> repaid = (Money(-1000.0, "USD"), maturity)
    >>> repayment = CashFlow(maturity, Money(1000.0, "USD"), CFKind.NOTIONAL, 0.0, principal=repaid)
    >>> table = calendar_year_ladder([coupon, repayment]).to_polars()
    >>> table["year"].to_list(), table["other_cash"].to_list()
    ([2027, 2034], ['100', '0'])
    """
    ...
