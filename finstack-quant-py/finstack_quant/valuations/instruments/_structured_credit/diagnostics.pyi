"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/structured_credit/diagnostics.rs``."""

from __future__ import annotations

import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import SimulationDiagnosticsPlots

class SimulationDiagnostics(_FactoryOnly):
    """
    Deal-level accounting of one deterministic simulation
    (the diagnostics member of :meth:`StructuredCredit.run_simulation`'s result):
    the per-period pool, collections, cash-account and coverage-test record
    plus the reserve-account and draw-funding totals.

    Examples
    --------
    >>> import datetime
    >>> import json
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import DayCount
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import (
    ...     AssetPool,
    ...     RepLine,
    ...     StandardDealParams,
    ...     StructuredCredit,
    ...     Tranche,
    ...     TrancheStructure,
    ... )
    >>> as_of, maturity = datetime.date(2024, 1, 15), datetime.date(2031, 1, 15)
    >>> pool = AssetPool("POOL-1", "abs", Currency("USD")).with_rep_lines([
    ...     RepLine(
    ...         id="LINE-1",
    ...         balance=Money(80_000_000.0, Currency("USD")),
    ...         rate=0.07,
    ...         maturity=maturity,
    ...         seasoning_months=12,
    ...         day_count=DayCount.ACT_360,
    ...         asset_type={"type": "first_lien_loan"},
    ...     )
    ... ])
    >>> note = (
    ...     Tranche
    ...     .builder()
    ...     .id("A")
    ...     .attach_pct(0.0)
    ...     .detach_pct(100.0)
    ...     .seniority("senior")
    ...     .balance(Money(80_000_000.0, Currency("USD")))
    ...     .coupon({"fixed": {"rate": "0.05"}})
    ...     .maturity(maturity)
    ...     .build()
    ... )
    >>> deal = StructuredCredit.new_standard(
    ...     "abs",
    ...     StandardDealParams(
    ...         id="ABS-1",
    ...         pool=pool,
    ...         tranches=TrancheStructure([note]),
    ...         closing_date=as_of,
    ...         maturity=maturity,
    ...         discount_curve_id="USD-SOFR-DISC",
    ...     ),
    ... )
    >>> envelope = json.loads(deal.to_json())
    >>> envelope["instrument"]["spec"]["calendar_id"] = "nyse"
    >>> deal = StructuredCredit.from_json(json.dumps(envelope))
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-SOFR-DISC", as_of, 0.03, "act_365f"))
    >>> diagnostics = deal.run_simulation(market, as_of).diagnostics
    >>> diagnostics.unfunded_draws.amount
    0.0
    >>> list(diagnostics.to_pandas().columns)[:3]
    ['date', 'pool_balance', 'pool_factor']
    >>> len(diagnostics.periods) == len(diagnostics.to_pandas())
    True
    """

    @staticmethod
    def from_json(json: str) -> SimulationDiagnostics:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``SimulationDiagnostics`` (the shape ``to_json`` writes).

        Returns
        -------
        SimulationDiagnostics
            The decoded diagnostics.

        Raises
        ------
        ValueError
            If ``json`` is not valid JSON for the diagnostics shape.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import SimulationDiagnostics
        >>> try:
        ...     SimulationDiagnostics.from_json("{}")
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
            JSON-encoded diagnostics.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(SimulationDiagnostics.from_json, (json,))``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    @property
    def plot(self) -> SimulationDiagnosticsPlots:
        """
        Charts of this simulation.

        Choose a chart by name, such as ``diagnostics.plot.pool_balances()``. There
        is no main chart, so ``diagnostics.plot()`` raises ``TypeError``.
        See :class:`~finstack_quant.reporting.accessors.SimulationDiagnosticsPlots`.

        Returns
        -------
        SimulationDiagnosticsPlots
            Chart helper bound to this simulation.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def first_breaches(self) -> list[dict[str, Any]]:
        """
        First failure of each coverage test, sorted by ``test_id``.

        Lists every test the waterfall carries (``OC_<tranche>``) and every
        tranche ``oc_trigger`` / ``ic_trigger`` (``OC_<tranche>_trigger``),
        whatever its consequence. A later cure does not clear a date. A deal
        with no coverage test returns an empty list, and a test the waterfall
        carries is listed only if a period evaluated it, so a settlement with no
        waterfall run lists none of those.

        Returns
        -------
        list[dict[str, Any]]
            ``test_id`` and ``first_breach``: an ISO 8601 payment date, or
            ``None`` when the test never failed.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    @property
    def periods(self) -> list[dict[str, Any]]:
        """
        Per-period deal record as ``PeriodDiagnostics`` serde dicts.

        Returns
        -------
        list[dict[str, Any]]
            ``payment_date``, ``pool_balance``, ``pool_factor``, ``wac``, ``weighted_avg_spread_bp``, ``warf`` (each ``None`` where its population is empty, WARF also ``None`` without a selected table covering every performing rating), the period's collections, defaults, recoveries, reinvested par, fees paid, the cash-account balances, ``delinquent_balance``, ``servicer_advances_outstanding``, ``excess_spread`` (realized this period, annualized, as a decimal of the opening pool balance: pool interest less debt coupons due, service-provider and manager fees paid through the waterfall and net charge-offs; zero on a settlement record), the ``coverage_tests`` the executor evaluated (``ratio`` and ``cushion`` are ``None`` when the test has no claim outstanding: the notes it covers are retired or owe no interest, and the test passes), ``waterfall`` (how the period's waterfall ran: ``payment_date``, ``total_available``, ``tier_allocations``, ``payment_records`` with each recipient's requested and paid amounts and an ``is_principal`` flag, ``coverage_tests`` as ``[test_id, ratio, passed]`` triples with a ``None`` ratio where no claim is outstanding, ``diverted_cash``, ``remaining_cash``, ``remaining_interest``, ``remaining_principal``, ``principal_used_for_interest``, ``had_diversions``, ``diverted_amounts``, ``recovery_proceeds``) and ``non_waterfall_payments`` (cash paid to a tranche outside the waterfall: ``payment_date``, ``tranche_id``, ``source``, ``interest``, ``principal``, ``incentive_fee``; a recovery settling after the last period sits on that period with its own later date). Per tranche and date, ``payment_records`` plus ``non_waterfall_payments`` sum to the tranche's cash flows. ``credit_enhancement`` lists each tranche's ``tranche_id`` and ``credit_enhancement`` at period end: the decimal share of collateral beneath it, ``(C - N) / C`` with ``C`` the collateral plus the funding account and ``N`` the balances of the tranche and every tranche paid ahead of it. Amounts are in the deal currency.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        One row per simulated period as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``date`` (ISO 8601 string), ``pool_balance``, ``pool_factor``,
        ``wac`` (decimal), ``weighted_avg_spread_bp``, ``warf`` (nullable),
        ``interest_collections``, ``principal_collections``, ``defaults``,
        ``recoveries``, ``reinvested_par``, ``fees_paid``, ``reserve_balance``,
        ``reserve_interest``, ``spread_account``, ``funding_account``,
        ``delinquent_balance``, ``servicer_advances_outstanding`` and
        ``excess_spread`` (annualized decimal).

        Returns
        -------
        ArrowTable
            The period record.

        Raises
        ------
        ValueError
            If the canonical table cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        One row per simulated period as a pandas ``DataFrame``.

        Columns: ``date`` (ISO 8601 string), ``pool_balance``, ``pool_factor``,
        ``wac`` (decimal), ``weighted_avg_spread_bp``, ``warf`` (nullable
        float64, ``NaN`` where its population is empty),
        ``interest_collections``, ``principal_collections``, ``defaults``,
        ``recoveries``, ``reinvested_par``, ``fees_paid``, ``reserve_balance``,
        ``reserve_interest``, ``spread_account``, ``funding_account``,
        ``delinquent_balance``, ``servicer_advances_outstanding`` and
        ``excess_spread`` (annualized decimal);
        amounts in their stored currency units without FX conversion. Rows keep
        stored period order and duplicate dates. Reserve interest uses the first
        matching date in ``reserve_interest_paid``; missing matches are zero.
        An empty result retains all nineteen columns with a string date and
        float64 for all numeric columns.

        Returns
        -------
        pd.DataFrame
            The period record.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the canonical table cannot be built or converted.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        One row per simulated period as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            The period record with the columns documented on :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the canonical table cannot be built or converted.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        One row per simulated period as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            The period record with the columns documented on :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the canonical table cannot be built or converted.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def coverage_tests_table(self) -> ArrowTable:
        """
        Coverage-test evaluations as a long :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``date`` (ISO 8601 string), ``test_id``, ``ratio``,
        ``trigger_level``, ``cushion`` (ratio minus trigger) and ``passing``.
        ``ratio`` and ``cushion`` are null when the test has no claim
        outstanding: the notes it covers are retired or owe no interest.

        Returns
        -------
        ArrowTable
            One row per test per period.

        Raises
        ------
        ValueError
            If the rows cannot be serialized.
        """
        ...
    @property
    def reserve_balance_path(self) -> list[tuple[datetime.date, Money]]:
        """
        Reserve-account balance at the end of each simulated period.

        Returns
        -------
        list[tuple[datetime.date, Money]]
            ``(date, balance)`` pairs in period order.

        Raises
        ------
        ValueError
            If a date cannot be converted.
        """
        ...
    @property
    def reserve_interest_paid(self) -> list[tuple[datetime.date, Money]]:
        """
        Reserve interest earned each period, before routing.

        Returns
        -------
        list[tuple[datetime.date, Money]]
            ``(date, interest)`` pairs in period order.

        Raises
        ------
        ValueError
            If a date cannot be converted.
        """
        ...
    @property
    def draws_from_reserve(self) -> Money:
        """
        Collateral draws funded from the reserve account over the simulation.

        Returns
        -------
        Money
            Currency-tagged amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def draws_from_principal(self) -> Money:
        """
        Collateral draws funded from principal collections over the simulation.

        Returns
        -------
        Money
            Currency-tagged amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def unfunded_draws(self) -> Money:
        """
        Collateral draws that could not be funded over the simulation.

        Returns
        -------
        Money
            Currency-tagged amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def reserve_replenished(self) -> Money:
        """
        Revolver repayments diverted to replenish the reserve over the simulation.

        Returns
        -------
        Money
            Currency-tagged amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def early_amortization_date(self) -> datetime.date | None:
        """
        Payment date of the early-amortization event (or coverage-test
        acceleration) that ended the revolving period.

        Returns
        -------
        datetime.date | None
            ``None`` when no event fired.

        Raises
        ------
        ValueError
            If the date cannot be converted.
        """
        ...

    @property
    def early_amortization_reason(self) -> str | None:
        """
        Diagnostic reason identifying the early-amortization event or latched
        breach that ended the revolving period.

        Returns
        -------
        str | None
            Human-readable breach reason, or ``None`` when no early-amortization
            event fired or no reason was recorded.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tranche_draws(self) -> list[tuple[str, datetime.date, Money]]:
        """
        Lender draws applied to notes.

        Returns
        -------
        list[tuple[str, datetime.date, Money]]
            ``(tranche_id, payment date, amount)`` triples in date order.

        Raises
        ------
        ValueError
            If a date cannot be converted.
        """
        ...
