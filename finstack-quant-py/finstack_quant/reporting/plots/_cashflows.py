"""Charts of contractual schedules and priced cashflows: payments, balances, rates and present values.

Examples:
--------
>>> import finstack_quant.cashflows.builder as cfb
>>> from matplotlib.figure import Figure
>>> from finstack_quant.cashflows.builder import CashFlowSchedule
>>> from finstack_quant.core.dates import build_periods
>>> from finstack_quant.core.money import Money
>>> schedule = (
...     CashFlowSchedule
...     .builder()
...     .principal(Money(500, "USD"), "2025-01-15", "2025-01-15", "2025-10-15")
...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
...     .amortization(cfb.AmortizationSpec.NONE)
...     .build()
... )
>>> left, right = Figure().subplots(1, 2)
>>> _ = schedule.plot.buckets(build_periods("2025Q1..Q4"), ax=left)
>>> _ = schedule.plot.outstanding_balance(ax=right)
"""

from __future__ import annotations

from datetime import date
from math import nan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import (
    _INK,
    _MUTED,
    _axes,
    _closing_dates,
    _date_ticks,
    _format_path,
    _legend,
    _money_axis,
    _money_axis_drawn,
    _period_ticks,
    _scale,
    _waterfall,
)

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.cashflows.aggregation import PeriodAggregation
    from finstack_quant.cashflows.builder import CashFlowSchedule
    from finstack_quant.core.dates import PeriodPlan
    from finstack_quant.core.money import Money
    from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope

    # Payment date, flow kind and signed amount of one cash settlement.
    _Settlement = tuple[date, str, Money]
    # Date, currency, flow kind, coupon rate and index rate of one coupon.
    _Coupon = tuple[date | None, str, str, float | None, float | None]


class InstrumentCashflowEnvelopePlots(_ObjectPlots):
    """Charts of an ``InstrumentCashflowEnvelope``, reached as ``flows.plot``.

    ``flows.plot()`` shows each payment by date and kind. The other charts group
    payments by period or year, trace principal and rates, and explain the present
    value.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
    >>> bond = Bond.example()
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    >>> flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
    >>> flows.plot(kind="fixed", ax=Figure().subplots()).get_ylabel()
    'Cash (USD)'
    """

    __slots__ = ()
    _obj: InstrumentCashflowEnvelope

    def __call__(self, *, currency: str | None = None, kind: str | None = None, ax: Axes | None = None) -> Axes:
        """Inspect individual signed contractual settlements by date and flow type.

        Amounts are undiscounted in their native currency. Capitalizations,
        write-downs, noncash balance markers and model recovery PVs are excluded.
        Coincident payments remain separate observations.

        Parameters
        ----------
        currency : str or None
            Select an exact ISO code. Required for multiple settlement currencies.
            A single available currency is selected automatically.
        kind : str or None
            Exact flow kind such as "fixed" or "amortization". Omit for all cash
            settlements. Use a single kind to inspect small coupons beside redemptions.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Stems and markers in whole currency units, grouped by flow kind.

        Raises:
        ------
        ValueError
            If the currency is ambiguous, no settlements match or a kind is invalid.
        ImportError
            If Matplotlib is unavailable.
        """
        return _payments(_envelope_settlements(self._obj), currency, kind, ax)

    def buckets(
        self,
        periods: PeriodPlan,
        *,
        currency: str | None = None,
        kinds: Sequence[str] | None = None,
        pv: bool = False,
        ax: Axes | None = None,
    ) -> Axes:
        """Compare gross receipts and payments with net cash over a reporting calendar.

        Undiscounted amounts include all settlements in the selected periods, even
        before the valuation date. Zero cash settlements remain visible.
        PIK and write-downs are excluded.

        Parameters
        ----------
        periods : PeriodPlan
            A contiguous Gregorian or fiscal plan, for example from build_periods.
            Include each start and exclude each end. Empty periods remain blank.
        currency : str or None
            Exact ISO currency to display. Required when several are present.
            No currency conversion is applied.
        kinds : sequence of str or None
            Exact settlement kinds, such as ["floating", "commitment_fee"].
            Omit for all kinds. The net covers only the selected kinds.
        pv : bool
            False shows signed cash by kind with a net marker. True shows only
            native PV, before FX and scenario price shocks. This includes model
            recovery at interval end and requires all kinds.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Period bars in whole currency units. Cash stacks separate the two
            directions even when receipts and payments share a flow kind.

        Raises:
        ------
        TypeError
            If periods is not a PeriodPlan.
        ValueError
            If periods or amounts are invalid, a currency or kind is unavailable
            or ambiguous, no data matches, or a PV request selects kinds.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.dates import build_periods
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
        >>> bond = Bond.example()
        >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
        >>> flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
        >>> periods = build_periods("2025Q1..Q4")
        >>> flows.plot.buckets(periods, pv=True, ax=Figure().subplots()).get_ylabel()
        'PV (USD)'
        """
        if not pv:
            return _cash_buckets(_envelope_settlements(self._obj), periods, currency, kinds, ax)
        if kinds is not None:
            raise ValueError("Native PV covers all cashflow kinds together. Omit kinds.")
        return _pv_buckets(self._obj, periods, currency, ax)

    def outstanding_balance(self, *, ax: Axes | None = None) -> Axes:
        """Trace outstanding principal on the economic balance dates.

        The date-level close includes every principal movement with the same
        economic date, which may differ from the adjusted payment date. A
        dated opening balance supplies the first point unless a closing
        balance is already recorded on that date.

        Parameters
        ----------
        ax : Axes or None
            Existing panel or None to create a new figure.

        Returns:
        -------
        Axes
            Steps at each balance change in native currency. Balances from one
            million read in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If dated principal balances are missing or span multiple currencies.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
        >>> bond = Bond.example()
        >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
        >>> flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
        >>> flows.plot.outstanding_balance(ax=Figure().subplots()).get_xlabel()
        'Balance date'
        """
        flows = self._obj.flows
        principal = {
            (date.fromisoformat(r["principal_date"]), closing["currency"]): float(closing["amount"])
            for r in flows
            if r.get("principal_date") and (closing := r.get("closing_outstanding")) is not None
        }
        if (opening := self._obj.opening) is not None:
            stock = opening["balance"]
            key = (date.fromisoformat(opening["opening_date"]), stock["currency"])
            principal.setdefault(key, float(stock["amount"]))
        balances = [(day, value, currency) for (day, currency), value in sorted(principal.items())]
        return _balances(balances, ax)

    def coupon_rates(self, *, currency: str | None = None, on_reset: bool = False, ax: Axes | None = None) -> Axes:
        """Compare contractual coupon rates with the underlying index where reported.

        Floating coupon rates include contractual adjustments. Index rates precede
        spreads, gearing, caps and floors. Rates retain their quoted sign regardless
        of payment direction.

        Parameters
        ----------
        currency : str or None
            Exact ISO settlement currency. Omit for a single coupon currency.
        on_reset : bool
            False uses payment dates. True uses only rows with an explicit reset
            date. Neither view infers whether a fixing has become historical.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Annual decimal rates with percentage ticks, grouped by coupon kind.
            Missing rates leave gaps. Coincident coupons use markers alone.

        Raises:
        ------
        ValueError
            If there are no reported rates for the selected dates and currency,
            or if the currency is ambiguous.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
        >>> bond = Bond.example()
        >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
        >>> flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
        >>> flows.plot.coupon_rates(ax=Figure().subplots()).get_xlabel()
        'Payment date'
        """
        from finstack_quant.core.cashflow import CFKind

        rows: list[_Coupon] = [
            (
                date.fromisoformat(r["reset_date" if on_reset else "date"]),
                r["currency"],
                r["kind"],
                r.get("rate"),
                r.get("index_rate"),
            )
            for r in self._obj.flows
            if CFKind.from_name(r["kind"]).is_coupon() and (not on_reset or r.get("reset_date"))
        ]
        return _coupons(rows, currency, on_reset, ax)

    def ladder(self, *, currency: str | None = None, ax: Axes | None = None) -> Axes:
        """Plot annual signed cashflows and native present values for one currency.

        The engine groups cash by calendar year, omitting PIK and write-downs. Native
        PV precedes FX conversion and scenario price shocks and includes model
        recovery.

        Parameters
        ----------
        currency : str or None
            Exact row currency code, such as "USD". Required for multiple currencies.
            A single currency is selected automatically.
        ax : matplotlib.axes.Axes or None
            Destination axes. Omit to create a figure with one panel.

        Returns:
        -------
        matplotlib.axes.Axes
            Principal and other cash stacked by sign, with markers for annual PV.
            All amounts are expressed in whole units of the selected currency.

        Raises:
        ------
        ValueError
            If the choice of currency is ambiguous, no rows match, or a cash amount
            or native PV is nonfinite.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
        >>> bond = Bond.example()
        >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
        >>> flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
        >>> flows.plot.ladder(ax=Figure().subplots()).get_ylabel()
        'Amount (USD m)'
        """
        cashflows = self._obj
        ladders = {item["currency"]: item["rows"] for item in cashflows.calendar_year_ladder_by_currency()}
        if currency is None and len(ladders) == 1:
            currency = next(iter(ladders))
        if currency is None or not (rows := ladders.get(currency)):
            raise ValueError(f"Select one currency with cashflows. Available currencies: {list(ladders)}")
        years = [row["year"] for row in rows]
        other = [row["non_principal"] for row in rows]
        principal = [row["principal"] for row in rows]
        bottom = [v if (v >= 0) == (p >= 0) else 0.0 for v, p in zip(other, principal, strict=True)]
        factor, suffix = _scale([*other, *principal])
        ax = _axes(
            ax,
            title=f"Cashflows · {cashflows.instrument_id}",
            xlabel="Calendar year",
            ylabel=f"Amount ({currency}{suffix})",
        )
        _money_axis(ax, factor)
        ax.set_xticks(years[:: max(1, (len(years) + 7) // 8)])
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        ax.bar(years, other, label="Non-principal")
        ax.bar(years, principal, bottom=bottom, label="Principal")
        ax.scatter(years, [row["pv"] for row in rows], marker="D", s=22, color=_INK, label="Native PV", zorder=3)
        _legend(ax)
        return ax

    def leg_pv(self, *, kind: str | None = None, ax: Axes | None = None) -> Axes:
        """Compare signed payment PVs across currencies and cashflow kinds.

        Each PV is in the reporting currency, after FX and any scenario shock. Rows
        excluded by the pricer and model recovery contributions are omitted.

        Parameters
        ----------
        kind : str or None
            A single native flow kind such as "floating" to isolate coupons
            from principal exchanges. Omit to show all priced flows.
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Stems by payment date in reporting currency. Labels identify the
            original currency and kind. Identical labels share a color, with
            individual payments preserved even on the same date.

        Raises:
        ------
        ValueError
            If no priced payments match the selection.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
        >>> from finstack_quant.valuations.instruments import FxSwap, instrument_cashflows
        >>> day, fx = "2024-01-01", FxMatrix(None)
        >>> fx.set_quotes([("EUR", "USD", 1.10)])
        >>> market = MarketContext().insert_fx(fx)
        >>> for curve, rate in [("USD-OIS", 0.04), ("EUR-OIS", 0.03)]:
        ...     _ = market.insert(DiscountCurve.flat(curve, day, rate, "act_365f"))
        >>> flows = instrument_cashflows(FxSwap.example(), market, day, "discounting")
        >>> flows.plot.leg_pv(ax=Figure().subplots()).get_ylabel()
        'Payment PV (USD m)'
        """
        cashflows = self._obj
        import numpy as np

        groups: dict[tuple[str, str], list[tuple[str, float]]] = {}
        for row in cashflows.flows:
            if row["native_pv"] is not None and (kind is None or row["kind"] == kind):
                groups.setdefault((row["currency"], row["kind"]), []).append((row["date"], row["pv"]))
        if not groups:
            raise ValueError("No priced payments match the selected cashflow kind.")
        factor, suffix = _scale(v for rows in groups.values() for _, v in rows)
        ax = _axes(
            ax,
            title=f"Leg PVs · {cashflows.instrument_id}",
            xlabel="Payment date",
            ylabel=f"Payment PV ({cashflows.currency}{suffix})",
        )
        _money_axis(ax, factor)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        for (currency, flow_kind), rows in groups.items():
            dates = np.asarray([d for d, _ in rows], dtype="datetime64[D]")
            amounts = [v for _, v in rows]
            (points,) = ax.plot(dates, amounts, "o", markersize=4, label=f"{currency} · {flow_kind.replace('_', ' ')}")
            ax.vlines(dates, 0, amounts, color=points.get_color(), alpha=0.75)
        _closing_dates(
            ax, np.unique(np.asarray([d for rows in groups.values() for d, _ in rows], dtype="datetime64[D]"))
        )
        _legend(ax)
        return ax

    def pv_bridge(self, *, ax: Axes | None = None) -> Axes:
        """Reconcile signed reporting-currency payment and recovery PVs to the engine total.

        Each payment PV already reflects its native discount curve, FX conversion and
        any scenario shock. Model recoveries enter on their interval end dates.
        Excluded rows are omitted.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Chronological waterfall. The labels show native currency and flow
            kind, while bar heights use reporting units. Long schedules thin tick
            labels only. The final bar is total_pv supplied by the engine.

        Raises:
        ------
        ValueError
            If the envelope flags a reconciliation failure or contains no priced rows.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
        >>> bond = Bond.example()
        >>> market = MarketContext().insert(
        ...     DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
        ... )
        >>> flows = instrument_cashflows(bond, market, bond.issue_date, "discounting")
        >>> ax = flows.plot.pv_bridge(ax=Figure().subplots())
        >>> float(ax.patches[-1].get_height()) == flows.total_pv
        True
        """
        cashflows = self._obj
        if not cashflows.reconciles_with_base_value:
            raise ValueError("The envelope does not reconcile to the base value.")
        rows = [(r["date"], r["currency"], r["kind"], r["pv"]) for r in cashflows.flows if r["native_pv"] is not None]
        rows.extend((r["date"], r["native_pv"]["currency"], "recovery", r["pv"]) for r in cashflows.recovery)
        if not rows:
            raise ValueError("No priced payments or recoveries.")
        rows.sort(key=lambda r: r[0])
        labels = [f"{d}\n{code} {kind.replace('_', ' ')}" for d, code, kind, _ in rows]
        amounts = [v for _, _, _, v in rows]
        factor, suffix = _scale([*amounts, cashflows.total_pv])
        ax = _axes(
            ax,
            title=f"PV reconciliation · {cashflows.instrument_id}",
            xlabel="",
            ylabel=f"Present value ({cashflows.currency}{suffix})",
        )
        _money_axis(ax, factor)
        _waterfall(ax, labels, amounts, ("Total PV", cashflows.total_pv))
        if len(labels) > 6:
            selected = list(range(0, len(labels), (len(labels) + 5) // 6))
            ax.set_xticks(
                [*selected, len(labels)], [*(labels[i] for i in selected), "Total PV"], rotation=40, ha="right"
            )
        ax.text(
            0.5,
            0.97,
            f"Total {cashflows.currency} {cashflows.total_pv:,.2f}",
            transform=ax.transAxes,
            color=_INK,
            ha="center",
            va="top",
            fontsize=9,
        )
        ax.margins(y=0.16)
        return ax

    def inflation_index_ratio(self, *, ax: Axes | None = None) -> Axes:
        """Inspect the index multipliers applied to inflation-linked payments.

        Each marked row supplies its own ratio based on the contract's lag and
        interpolation. Rows with no ratio are omitted.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Dimensionless index ratios by payment date, with a reference at one.
            Simultaneous coupon and principal payments retain their own observations.

        Raises:
        ------
        ValueError
            If no cashflow carries a ratio.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from datetime import date
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import (
        ...     DiscountCurve,
        ...     InflationCurve,
        ...     InflationExpectedRelease,
        ...     InflationIndex,
        ...     InflationObservation,
        ...     MarketContext,
        ... )
        >>> from finstack_quant.valuations.instruments import InflationLinkedBond, instrument_cashflows
        >>> day = "2023-09-29"
        >>> bond = InflationLinkedBond.example().to_builder().deflation_protection("none").build()
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
        >>> curve = InflationCurve(
        ...     "US-CPI",
        ...     day,
        ...     [(0, 100), (12, 130)],
        ...     series=bond.inflation_series,
        ...     day_count="act_365f",
        ...     interp="linear",
        ...     extrapolation="extend",
        ... )
        >>> index = InflationIndex(
        ...     "US-CPI", [InflationObservation("2023-08-01", 99.8, "2023-09-15")], bond.inflation_series, day
        ... )
        >>> months = [date(y, m, 1) for y in range(2023, 2035) for m in range(1, 13)]
        >>> releases = [
        ...     InflationExpectedRelease(d, date(d.year + (d.month == 12), d.month % 12 + 1, 15), day) for d in months
        ... ]
        >>> _ = market.insert(curve).insert_inflation_index(index.with_expected_releases(releases))
        >>> flows = instrument_cashflows(bond, market, day, "discounting")
        >>> flows.plot.inflation_index_ratio(ax=Figure().subplots()).get_ylabel()
        'Index ratio'
        """
        cashflows = self._obj
        import numpy as np

        rows = [
            (r["date"], r["inflation_index_ratio"])
            for r in cashflows.flows
            if r.get("inflation_index_ratio") is not None
        ]
        if not rows:
            raise ValueError("No cashflow carries an inflation index ratio.")
        dates = np.asarray([d for d, _ in rows], dtype="datetime64[D]")
        ax = _axes(ax, title="Inflation indexation", xlabel="Payment date", ylabel="Index ratio")
        ax.axhline(1, color=_MUTED, linestyle="--", linewidth=0.9)
        ax.plot(dates, [v for _, v in rows], ".-", label=cashflows.instrument_id)
        _closing_dates(ax, np.unique(dates))
        _legend(ax)
        return ax

    def prepayment_speed(self, *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Trace projected single monthly mortality (SMM) for an agency mortgage pool.

        Coupons and principal rows share one monthly observation. Dates without a
        reported speed leave gaps.

        Parameters
        ----------
        label : str or None
            Legend label, defaulting to the instrument ID. Distinguish scenarios
            by labelling each path when comparing assumptions for the same pool.
        ax : Axes or None
            Existing panel. Omit for a new figure.

        Returns:
        -------
        Axes
            Payment dates against monthly decimal speeds displayed as percentages.

        Raises:
        ------
        ValueError
            If no speed is reported or a date has conflicting speeds.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import AgencyMbsPassthrough, instrument_cashflows
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.04, "act_365f"))
        >>> flows = instrument_cashflows(AgencyMbsPassthrough.example(), market, "2024-01-01", "discounting")
        >>> ax = flows.plot.prepayment_speed(ax=Figure().subplots())
        >>> len(ax.lines[0].get_xdata()) == len({row["date"] for row in flows.flows})
        True
        """
        cashflows = self._obj
        import numpy as np

        speeds: dict[str, float | None] = {}
        for row in cashflows.flows:
            day, speed = row["date"], row.get("prepayment_smm")
            previous = speeds.setdefault(day, speed)
            if speed is not None:
                if previous is not None and speed != previous:
                    raise ValueError(f"Conflicting monthly prepayment speeds on {day}.")
                speeds[day] = speed
        if not any(v is not None for v in speeds.values()):
            raise ValueError("No prepayment_smm observations. Supply agency MBS cashflows.")
        dates = np.asarray(list(speeds), dtype="datetime64[D]")
        values = [v if v is not None else nan for v in speeds.values()]
        ax = _axes(ax, title="Mortgage prepayment speed", xlabel="Payment date", ylabel="Single monthly mortality")
        ax.plot(dates, values, ".-", markersize=3, label=label or cashflows.instrument_id)
        return _format_path(ax)


class CashFlowSchedulePlots(_ObjectPlots):
    """Charts of a ``CashFlowSchedule``, reached as ``schedule.plot``.

    ``schedule.plot()`` shows each payment by date and kind. The other charts group
    payments by period and trace principal, coupon rates and projected fixings.

    Examples:
    --------
    >>> import finstack_quant.cashflows.builder as cfb
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule
    >>> from finstack_quant.core.money import Money
    >>> schedule = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(Money(1000, "USD"), "2025-01-01", "2025-01-01", "2026-01-01")
    ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
    ...     .amortization(cfb.AmortizationSpec.NONE)
    ...     .build()
    ... )
    >>> schedule.plot(ax=Figure().subplots()).get_ylabel()
    'Cash (USD)'
    """

    __slots__ = ()
    _obj: CashFlowSchedule

    def __call__(self, *, currency: str | None = None, kind: str | None = None, ax: Axes | None = None) -> Axes:
        """Inspect individual signed contractual settlements by date and flow type.

        Amounts are undiscounted in their native currency. Capitalizations,
        write-downs and noncash balance markers are excluded. Coincident payments
        remain separate observations.

        Parameters
        ----------
        currency : str or None
            Select an exact ISO code. Required for multiple settlement currencies.
            A single available currency is selected automatically.
        kind : str or None
            Exact flow kind such as "fixed" or "amortization". Omit for all cash
            settlements. Use a single kind to inspect small coupons beside redemptions.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Stems and markers in whole currency units, grouped by flow kind.

        Raises:
        ------
        ValueError
            If the currency is ambiguous, no settlements match or a kind is invalid.
        ImportError
            If Matplotlib is unavailable.
        """
        return _payments(_schedule_settlements(self._obj), currency, kind, ax)

    def buckets(
        self,
        periods: PeriodPlan,
        *,
        currency: str | None = None,
        kinds: Sequence[str] | None = None,
        ax: Axes | None = None,
    ) -> Axes:
        """Compare gross receipts and payments with net cash over a reporting calendar.

        Undiscounted amounts include zero settlements in the selected periods.
        PIK and write-downs are excluded. For present values,
        price the instrument with ``instrument_cashflows`` and use its ``plot.buckets``.

        Parameters
        ----------
        periods : PeriodPlan
            A contiguous Gregorian or fiscal plan, for example from build_periods.
            Include each start and exclude each end. Empty periods remain blank.
        currency : str or None
            Exact ISO currency to display. Required when several are present.
            No currency conversion is applied.
        kinds : sequence of str or None
            Exact settlement kinds, such as ["floating", "commitment_fee"].
            Omit for all kinds. The net covers only the selected kinds.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Period bars in whole currency units. Stacks separate the two directions
            even when receipts and payments share a flow kind.

        Raises:
        ------
        TypeError
            If periods is not a PeriodPlan.
        ValueError
            If periods or amounts are invalid, a currency or kind is unavailable
            or ambiguous, or no data matches.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import finstack_quant.cashflows.builder as cfb
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule
        >>> from finstack_quant.core.dates import build_periods
        >>> from finstack_quant.core.money import Money
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(Money(100, "USD"), "2025-01-01", "2025-01-01", "2025-10-01")
        ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        ...     .amortization(cfb.AmortizationSpec.NONE)
        ...     .build()
        ... )
        >>> periods = build_periods("2025Q1..Q4")
        >>> schedule.plot.buckets(periods, ax=Figure().subplots()).get_ylabel()
        'Cash (USD)'
        """
        return _cash_buckets(_schedule_settlements(self._obj), periods, currency, kinds, ax)

    def outstanding_balance(self, *, ax: Axes | None = None) -> Axes:
        """Trace outstanding principal on the schedule's economic balance dates.

        Parameters
        ----------
        ax : Axes or None
            Existing panel or None to create a new figure.

        Returns:
        -------
        Axes
            Steps at each balance change in native currency. Balances from one
            million read in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If dated principal balances are missing or span multiple currencies.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import finstack_quant.cashflows.builder as cfb
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule
        >>> from finstack_quant.core.money import Money
        >>> schedule = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(Money(1000, "USD"), "2025-01-01", "2025-01-01", "2026-01-01")
        ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        ...     .amortization(cfb.AmortizationSpec.NONE)
        ...     .build()
        ... )
        >>> schedule.plot.outstanding_balance(ax=Figure().subplots()).get_ylabel()
        'Principal (USD)'
        """
        return _balances([(d, v.amount, str(v.currency)) for d, v in self._obj.outstanding_by_date()], ax)

    def coupon_rates(self, *, currency: str | None = None, on_reset: bool = False, ax: Axes | None = None) -> Axes:
        """Compare contractual coupon rates with the underlying index where reported.

        Floating coupon rates include contractual adjustments. Index rates precede
        spreads, gearing, caps and floors. Rates retain their quoted sign regardless
        of payment direction.

        Parameters
        ----------
        currency : str or None
            Exact ISO settlement currency. Omit for a single coupon currency.
        on_reset : bool
            False uses payment dates. True uses only coupons with an explicit reset
            date. Neither view infers whether a fixing has become historical.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Annual decimal rates with percentage ticks, grouped by coupon kind.
            Missing rates leave gaps. Coincident coupons use markers alone.

        Raises:
        ------
        ValueError
            If there are no reported rates for the selected dates and currency,
            or if the currency is ambiguous.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import finstack_quant.cashflows.builder as cfb
        >>> from decimal import Decimal
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
        >>> from finstack_quant.core.dates import Tenor
        >>> from finstack_quant.core.money import Money
        >>> params = ScheduleParams(
        ...     stub="short_front",
        ...     grid="natural",
        ...     adjust_accrual_dates=False,
        ...     frequency=Tenor.parse("6M"),
        ...     day_count="30_360",
        ...     calendar_id="weekends_only",
        ...     business_day_convention="modified_following",
        ... )
        >>> builder = (
        ...     CashFlowSchedule
        ...     .builder()
        ...     .principal(Money(1000, "USD"), "2025-01-15", "2025-01-15", "2026-01-15")
        ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        ...     .amortization(cfb.AmortizationSpec.NONE)
        ... )
        >>> from finstack_quant.cashflows.builder import CouponType
        >>> schedule = builder.fixed_cf(
        ...     FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH)
        ... ).build()
        >>> schedule.plot.coupon_rates(ax=Figure().subplots()).lines[0].get_ydata().tolist()
        [0.05, 0.05]
        """
        rows: list[_Coupon] = [
            (
                f.reset_date if on_reset else f.date,
                str(f.amount.currency),
                str(f.kind),
                f.rate,
                f.accrual.projected_index_rate if f.accrual else None,
            )
            for f in self._obj.coupons()
        ]
        return _coupons(rows, currency, on_reset, ax)

    def projected_fixings(
        self,
        *,
        index_id: str | None = None,
        rate: bool = False,
        ax: Axes | None = None,
    ) -> Axes:
        """Show projected observations on their contractual fixing dates.

        Read the schedule's raw index or FX values before coupon adjustments.

        Parameters
        ----------
        index_id : str or None
            Exact contractual index identifier without the FIXING: prefix. Required when several
            indices or FX quote orientations are present.
        rate : bool
            False displays native quote units, including quote currency per base
            currency for FX. True formats an annual decimal interest rate as percent.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Successful raw projections in observation date order.

        Raises:
        ------
        ValueError
            If the selected series is ambiguous, absent or has no projected values.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule, Notional
        >>> from finstack_quant.cashflows.fixings import ProjectedFixing
        >>> from finstack_quant.core.dates import DayCount
        >>> fixing = ProjectedFixing("USD-SOFR", "2025-01-03", 0.03, "2025-01-02", "USD-OIS")
        >>> meta = CashFlowMeta(representation="projected", projected_fixings=[fixing])
        >>> schedule = CashFlowSchedule.from_flows([], None, meta)
        >>> ax = schedule.plot.projected_fixings(rate=True, ax=Figure().subplots())
        >>> float(ax.lines[0].get_ydata()[0])
        0.03
        """
        observations = self._obj.get_meta().projected_fixings
        keys = {f.index_id for f in observations}
        if index_id is None and len(keys) == 1:
            index_id = next(iter(keys))
        if index_id is None or index_id not in keys:
            raise ValueError(f"Choose one fixing series from {sorted(keys)}.")
        points = sorted((f for f in observations if f.index_id == index_id), key=lambda f: f.date)
        ax = _axes(
            ax, title="Projected fixings", xlabel="Observation date", ylabel="Annual rate" if rate else "Raw quote"
        )
        ax.plot(
            [f.date for f in points],
            [f.value for f in points],
            marker="o",
            label=index_id,
        )
        ax.margins(y=0.2)
        return _format_path(ax, percent=rate)


def _envelope_settlements(envelope: InstrumentCashflowEnvelope) -> list[_Settlement]:
    """Keep kind labels under the same settlement filter as ``CashFlowSchedule.get_settlements``."""
    from decimal import Decimal

    from finstack_quant.core.cashflow import CFKind
    from finstack_quant.core.money import Money

    return [
        (
            date.fromisoformat(r["date"]),
            r["kind"],
            Money.from_decimal(Decimal(r["native_amount"]["amount"]), r["currency"]),
        )
        for r in envelope.flows
        if CFKind.from_name(r["kind"]).is_cash_settlement()
    ]


def _schedule_settlements(schedule: CashFlowSchedule) -> list[_Settlement]:
    """Keep kind labels under the same settlement filter as ``CashFlowSchedule.get_settlements``."""
    return [(f.date, str(f.kind), f.amount) for f in schedule.get_flows() if f.kind.is_cash_settlement()]


def _currency(codes: set[str], currency: str | None) -> str:
    if currency is None and len(codes) == 1:
        return next(iter(codes))
    if currency is None or currency not in codes:
        raise ValueError(f"Select one currency. Available currencies: {sorted(codes)}")
    return currency


def _in_currency(rows: list[_Settlement], currency: str | None) -> tuple[str, list[_Settlement]]:
    if not rows:
        raise ValueError("No cash settlements in this schedule.")
    code = _currency({str(amount.currency) for _, _, amount in rows}, currency)
    return code, [row for row in rows if str(row[2].currency) == code]


def _payments(rows: list[_Settlement], currency: str | None, kind: str | None, ax: Axes | None) -> Axes:
    currency, rows = _in_currency(rows, currency)
    by_kind: dict[str, list[tuple[date, float]]] = {}
    for day, key, amount in rows:
        if kind is None or key == kind:
            by_kind.setdefault(key, []).append((day, amount.amount))
    if not by_kind:
        raise ValueError(f"No matching cash settlements for {kind!r} in {currency}.")
    factor, suffix = _scale(amount for points in by_kind.values() for _, amount in points)
    ax = _axes(ax, title="Contractual cashflows", xlabel="Payment date", ylabel=f"Cash ({currency}{suffix})")
    _money_axis(ax, factor)
    for key, points in by_kind.items():
        dates, amounts = zip(*points, strict=True)
        (line,) = ax.plot(dates, amounts, "o", markersize=4, label=key.replace("_", " ").title())
        ax.vlines(dates, 0, amounts, linewidth=1, color=line.get_color())
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    ax.margins(y=0.18)
    _date_ticks(ax)
    _legend(ax)
    return ax


def _cash_buckets(
    rows: list[_Settlement],
    periods: PeriodPlan,
    currency: str | None,
    kinds: Sequence[str] | None,
    ax: Axes | None,
) -> Axes:
    from finstack_quant.cashflows.aggregation import aggregate_by_period

    grid, labels = _period_grid(periods)
    code, rows = _in_currency(rows, currency)
    available = {key for _, key, _ in rows}
    if kinds is not None and (not kinds or isinstance(kinds, str) or not set(kinds) <= available):
        raise ValueError(f"Choose settlement kinds from {sorted(available)}.")
    groups: dict[tuple[str, bool], list[tuple[date, Money]]] = {}
    for day, key, amount in rows:
        if kinds is None or key in kinds:
            groups.setdefault((key, amount.amount < 0), []).append((day, amount))
    totals = aggregate_by_period([pair for group in groups.values() for pair in group], grid)
    net = _period_amounts(totals, labels, code)
    ylabel = f"Cash ({code})"
    ax = _axes(ax, title="Receipts and payments", xlabel="Period", ylabel=ylabel)
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    # Only the stack offsets are graphical. Rust calculates each segment and the net independently.
    offsets: dict[tuple[int, bool], float] = {}
    colors: dict[str, tuple[float, float, float, float]] = {}
    for (key, negative), group in groups.items():
        amounts = aggregate_by_period(group, grid)
        positions = [i for i, label in enumerate(labels) if label in amounts]
        if not positions:
            continue
        heights = [amounts[labels[i]][code].amount for i in positions]
        bottoms = [offsets.get((i, negative), 0.0) for i in positions]
        bars = ax.bar(
            positions,
            heights,
            bottom=bottoms,
            color=colors.get(key),
            label=key.replace("_", " ").title() if key not in colors else None,
        )
        colors[key] = bars[0].get_facecolor()
        for i, bar in zip(positions, bars, strict=True):
            offsets[i, negative] = bar.get_y() + bar.get_height()
    ax.plot(list(net), list(net.values()), "D", color=_INK, markeredgecolor="white", markersize=6, label="Net cash")
    _legend(ax)
    return _format_periods(ax, labels, ylabel, margin=0.25 if len(groups) > 2 else 0.18)


def _pv_buckets(
    envelope: InstrumentCashflowEnvelope, periods: PeriodPlan, currency: str | None, ax: Axes | None
) -> Axes:
    grid, labels = _period_grid(periods)
    totals = envelope.native_pv_by_period(grid)
    if not totals:
        raise ValueError("No native PV contributions in the supplied periods.")
    code = _currency({c for period in totals.periods for c in totals[period]}, currency)
    net = _period_amounts(totals, labels, code)
    ylabel = f"PV ({code})"
    ax = _axes(ax, title="Native present value", xlabel="Period", ylabel=ylabel)
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    ax.bar(list(net), list(net.values()))
    return _format_periods(ax, labels, ylabel, margin=0.18)


def _period_grid(periods: PeriodPlan) -> tuple[PeriodPlan, list[str]]:
    from finstack_quant.core.dates import PeriodPlan

    if not isinstance(periods, PeriodPlan):
        raise TypeError("Provide a PeriodPlan with its reporting calendar.")
    return periods, [str(p.id) for p in periods]


def _period_amounts(totals: PeriodAggregation, labels: list[str], code: str) -> dict[int, float]:
    """Return each period's amount in one currency, by position on the axis."""
    amounts = {
        i: value.amount for i, label in enumerate(labels) if (value := totals.get_amount(label, code)) is not None
    }
    if not amounts:
        raise ValueError("No matching cashflows in the supplied periods.")
    return amounts


def _format_periods(ax: Axes, labels: list[str], ylabel: str, *, margin: float) -> Axes:
    _period_ticks(ax, labels)
    ax.set_xlim(-0.6, len(labels) - 0.4)
    ax.margins(y=margin)
    _money_axis_drawn(ax, ylabel)
    return ax


def _balances(balances: list[tuple[date, float, str]], ax: Axes | None) -> Axes:
    if not balances:
        raise ValueError("The schedule has no principal balance dates.")
    days, amounts, currencies = zip(*balances, strict=True)
    code = _currency(set(currencies), None)
    factor, suffix = _scale(amounts)
    ax = _axes(ax, title="Outstanding principal", xlabel="Balance date", ylabel=f"Principal ({code}{suffix})")
    _money_axis(ax, factor)
    ax.step(days, amounts, where="post", marker="o", markersize=4)
    _date_ticks(ax)
    return ax


def _coupons(rows: list[_Coupon], currency: str | None, on_reset: bool, ax: Axes | None) -> Axes:
    currencies = {c for day, c, *_ in rows if day is not None}
    if not currencies:
        raise ValueError("No coupons with reset dates." if on_reset else "No coupons with payment dates.")
    code = _currency(currencies, currency)
    series: dict[str, list[tuple[date, float | None]]] = {}
    for day, c, kind, rate, index in rows:
        if day is None or c != code:
            continue
        series.setdefault(kind.replace("_", " ").title(), []).append((day, rate))
        if kind == "floating":
            series.setdefault("Index", []).append((day, index))
    series = {key: pts for key, pts in series.items() if any(value is not None for _, value in pts)}
    if not series:
        raise ValueError("No coupon or index rates for the selected rows.")
    ax = _axes(
        ax, title=f"Coupon rates · {code}", xlabel="Reset date" if on_reset else "Payment date", ylabel="Annual rate"
    )
    for key, points in series.items():
        points.sort(key=lambda pair: pair[0])
        dates = {day for day, _ in points}
        values = [v if v is not None else nan for _, v in points]
        style = "--" if key == "Index" else "-"
        ax.plot(
            [day for day, _ in points],
            values,
            marker="x" if key == "Index" else "o",
            markersize=5,
            linestyle=style if len(dates) == len(points) else "none",
            label=key,
        )
    ax.margins(y=0.16)
    return _format_path(ax)
