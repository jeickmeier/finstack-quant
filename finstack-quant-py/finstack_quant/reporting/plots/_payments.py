"""Inspect settlement timing, raw fixing projections, coupon terms and accrued interest.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.cashflows.builder import CashFlowSchedule
>>> from finstack_quant.core.dates import build_periods
>>> from finstack_quant.core.money import Money
>>> from finstack_quant.reporting import plots
>>> schedule = CashFlowSchedule.builder().principal(Money(500, "USD"), "2025-01-15", "2025-10-15").build()
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.cashflow_buckets(schedule, build_periods("2025Q1..Q4").periods, ax=left)
>>> _ = plots.outstanding_balance(schedule, ax=right)
"""

from __future__ import annotations

from datetime import date
from itertools import pairwise
from math import nan
from typing import TYPE_CHECKING

from ._style import _INK, _MUTED, _axes, _format_path, _legend, _money_axis, _money_axis_drawn, _period_ticks, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.cashflows.accrual import AccrualIndex
    from finstack_quant.cashflows.builder import CashFlowSchedule
    from finstack_quant.cashflows.fixings import ProjectedFixing
    from finstack_quant.core.dates import Period
    from finstack_quant.core.money import Money
    from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope


def _currency(codes: set[str], currency: str | None) -> str:
    if currency is None and len(codes) == 1:
        return next(iter(codes))
    if currency is None or currency not in codes:
        raise ValueError(f"Select one currency. Available currencies: {sorted(codes)}")
    return currency


def _settlements(
    cashflows: InstrumentCashflowEnvelope | CashFlowSchedule, currency: str | None
) -> tuple[str, list[tuple[date, str, Money]]]:
    """Retain kind labels under the same settlement filter as CashFlowSchedule.dated_flows."""
    from finstack_quant.cashflows.builder import CashFlowSchedule
    from finstack_quant.core.cashflow import CFKind
    from finstack_quant.core.money import Money

    if isinstance(cashflows, CashFlowSchedule):
        rows = [
            (f.date, str(f.kind), f.amount)
            for f in cashflows.get_flows()
            if f.kind.is_cash_settlement()
            and (f.amount.amount or not f.principal_delta or not f.principal_delta.amount)
        ]
    else:
        rows = [
            (date.fromisoformat(r["date"]), r["kind"], Money(r["amount"], r["currency"]))
            for r in cashflows.flows
            if CFKind.from_name(r["kind"]).is_cash_settlement() and (r["amount"] or not r.get("principal_delta"))
        ]
    if not rows:
        raise ValueError("No cash settlements in this schedule.")
    code = _currency({str(amount.currency) for _, _, amount in rows}, currency)
    return code, [row for row in rows if str(row[2].currency) == code]


def cashflow_buckets(
    cashflows: InstrumentCashflowEnvelope | CashFlowSchedule,
    periods: Sequence[Period],
    *,
    currency: str | None = None,
    kinds: Sequence[str] | None = None,
    pv: bool = False,
    ax: Axes | None = None,
) -> Axes:
    """Compare gross receipts and payments with net cash over a reporting calendar.

    Parameters
    ----------
    cashflows : InstrumentCashflowEnvelope or CashFlowSchedule
        Priced rows or a contractual schedule. Undiscounted amounts include
        all settlements in the selected periods, even before the valuation
        date. PIK, write-downs and noncash principal markers are excluded.
    periods : sequence of Period
        Sorted, disjoint periods with unique IDs, for example from build_periods.
        Include each start and exclude each end. Empty periods remain blank.
    currency : str or None
        Exact ISO currency to display. Required when several are present.
        No currency conversion is applied.
    kinds : sequence of str or None
        Exact settlement kinds, such as ["floating", "commitment_fee"].
        Omit for all kinds. The net covers only the selected kinds.
    pv : bool
        False shows signed cash by kind with a net marker. True shows only
        native PV from an envelope, before FX and scenario price shocks.
        This includes model recovery at interval end and requires all kinds.
    ax : Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    Axes
        Period bars in whole currency units. Cash stacks separate the two
        directions even when receipts and payments share a flow kind.

    Raises:
    ------
    ValueError
        If periods or amounts are invalid, a currency or kind is unavailable
        or ambiguous, no data matches, or a PV request lacks an unfiltered envelope.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule
    >>> from finstack_quant.core.dates import build_periods
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.reporting import plots
    >>> schedule = CashFlowSchedule.builder().principal(Money(100, "USD"), "2025-01-01", "2025-10-01").build()
    >>> periods = build_periods("2025Q1..Q4").periods
    >>> plots.cashflow_buckets(schedule, periods, ax=Figure().subplots()).get_ylabel()
    'Cash (USD)'
    """
    from finstack_quant.cashflows.aggregation import aggregate_by_period
    from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope

    grid = list(periods)
    if not grid:
        raise ValueError("Provide at least one reporting period.")
    labels = [str(p.id) for p in grid]
    groups: dict[tuple[str, bool], list[tuple[date, Money]]] = {}
    if pv:
        if not isinstance(cashflows, InstrumentCashflowEnvelope) or kinds is not None:
            raise ValueError("Native PV requires an unfiltered instrument cashflow envelope.")
        totals = cashflows.native_pv_by_period(grid).to_dict()
        if not totals:
            raise ValueError("No native PV contributions in the supplied periods.")
        code = _currency({c for amounts in totals.values() for c in amounts}, currency)
    else:
        code, rows = _settlements(cashflows, currency)
        available = {key for _, key, _ in rows}
        if kinds is not None and (not kinds or isinstance(kinds, str) or not set(kinds) <= available):
            raise ValueError(f"Choose settlement kinds from {sorted(available)}.")
        for day, key, amount in rows:
            if kinds is None or key in kinds:
                groups.setdefault((key, amount.amount < 0), []).append((day, amount))
        totals = aggregate_by_period([pair for group in groups.values() for pair in group], grid).to_dict()
    net = {i: totals[label][code].amount for i, label in enumerate(labels) if code in totals.get(label, {})}
    if not net:
        raise ValueError("No matching cashflows in the supplied periods.")
    title = "Native present value" if pv else "Receipts and payments"
    ylabel = f"{'PV' if pv else 'Cash'} ({code})"
    ax = _axes(ax, title=title, xlabel="Period", ylabel=ylabel)
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    if pv:
        ax.bar(list(net), list(net.values()))
    else:
        # Only the stack offsets are graphical. Rust calculates each segment and the net independently.
        offsets: dict[tuple[int, bool], float] = {}
        colors: dict[str, tuple[float, float, float, float]] = {}
        for (key, negative), group in groups.items():
            amounts = aggregate_by_period(group, grid).to_dict()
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
    _period_ticks(ax, labels)
    ax.set_xlim(-0.6, len(labels) - 0.4)
    ax.margins(y=0.25 if len(groups) > 2 else 0.18)
    _money_axis_drawn(ax, ylabel)
    return ax


def coupon_rates(
    cashflows: InstrumentCashflowEnvelope | CashFlowSchedule,
    *,
    currency: str | None = None,
    on_reset: bool = False,
    ax: Axes | None = None,
) -> Axes:
    """Compare contractual coupon rates with the underlying index where reported.

    Parameters
    ----------
    cashflows : InstrumentCashflowEnvelope or CashFlowSchedule
        Priced or scheduled coupons. Floating coupon rates include contractual
        adjustments. Index rates precede spreads, gearing, caps and floors.
        Rates retain their quoted sign regardless of payment direction.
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
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
    >>> bond = Bond.example()
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    >>> flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
    >>> plots.coupon_rates(flows, ax=Figure().subplots()).get_xlabel()
    'Payment date'
    """
    from finstack_quant.cashflows.builder import CashFlowSchedule
    from finstack_quant.core.cashflow import CFKind

    if isinstance(cashflows, CashFlowSchedule):
        rows = [
            (
                f.reset_date if on_reset else f.date,
                str(f.amount.currency),
                str(f.kind),
                f.rate,
                f.accrual.projected_index_rate if f.accrual else None,
            )
            for f in cashflows.coupons()
        ]
    else:
        rows = [
            (
                date.fromisoformat(r["reset_date" if on_reset else "date"]),
                r["currency"],
                r["kind"],
                r.get("rate"),
                r.get("index_rate"),
            )
            for r in cashflows.flows
            if CFKind.from_name(r["kind"]).is_coupon() and (not on_reset or r.get("reset_date"))
        ]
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


def projected_fixings(
    observations: Sequence[ProjectedFixing],
    *,
    series_id: str | None = None,
    rate: bool = False,
    ax: Axes | None = None,
) -> Axes:
    """Show the raw observations a schedule retains for future fixing dates.

    Parameters
    ----------
    observations : sequence of ProjectedFixing
        The schedule metadata's projected_fixings. Each observation uses its
        contractual fixing date and precedes any coupon adjustment.
    series_id : str or None
        Exact series key, including the FIXING: prefix. Required when several
        indices or FX quote orientations are present.
    rate : bool
        False displays native quote units, including quote currency per base
        currency for FX. True formats an annual decimal interest rate as percent.
    ax : Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    Axes
        Raw observations in date order. Gaps mark unavailable projections.

    Raises:
    ------
    ValueError
        If the selected series is ambiguous, absent or has no projected values.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.fixings import ProjectedFixing
    >>> from finstack_quant.reporting import plots
    >>> fixing = ProjectedFixing("FIXING:USD-SOFR", "2025-01-03", 0.03)
    >>> ax = plots.projected_fixings([fixing], rate=True, ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0])
    0.03
    """
    keys = {f.series_id for f in observations}
    if series_id is None and len(keys) == 1:
        series_id = next(iter(keys))
    if series_id is None or series_id not in keys:
        raise ValueError(f"Choose one fixing series from {sorted(keys)}.")
    points = sorted((f for f in observations if f.series_id == series_id), key=lambda f: f.date)
    if not any(f.value is not None for f in points):
        raise ValueError(f"No projected values for {series_id}.")
    ax = _axes(ax, title="Projected fixings", xlabel="Observation date", ylabel="Annual rate" if rate else "Raw quote")
    ax.plot(
        [f.date for f in points], [f.value if f.value is not None else nan for f in points], marker="o", label=series_id
    )
    ax.margins(y=0.2)
    return _format_path(ax, percent=rate)


def accrued_interest(
    index: AccrualIndex, dates: Sequence[date], *, label: str | None = None, ax: Axes | None = None
) -> Axes:
    """Trace signed accrued interest across settlement dates and ex-coupon windows.

    Parameters
    ----------
    index : AccrualIndex
        Prebuilt schedule accrual state with its contractual day count and
        ex-coupon rule. Negative accrual represents a rebate to the buyer.
    dates : sequence of datetime.date
        Strictly increasing settlement dates. Include coupon and ex-coupon
        dates to locate discontinuities. No extra dates are sampled.
    label : str or None
        Legend label when comparing conventions. Omit for no series label.
    ax : Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    Axes
        Interest accrued at each supplied date in whole native currency units.

    Raises:
    ------
    ValueError
        If dates are empty or unordered, or the index cannot compute a finite accrual.
    KeyError
        If the ex-coupon calendar cannot be resolved.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from datetime import date
    >>> from decimal import Decimal
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.accrual import AccrualIndex
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     frequency=Tenor.parse("6M"),
    ...     day_count="30_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> coupon = FixedCouponSpec(rate=Decimal("0.05"), schedule=params)
    >>> builder = CashFlowSchedule.builder().principal(Money(1000, "USD"), "2025-01-15", "2026-01-15")
    >>> index = AccrualIndex.build(builder.fixed_cf(coupon).build())
    >>> ax = plots.accrued_interest(index, [date(2025, 4, 15)], ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0])
    12.5
    """
    if len(dates) == 0 or any(day >= following for day, following in pairwise(dates)):
        raise ValueError("Provide strictly increasing settlement dates.")
    amounts = [index.accrued_at(day).amount for day in dates]
    factor, suffix = _scale(amounts)
    ylabel = f"Interest ({index.get_currency()}{suffix})"
    ax = _axes(ax, title="Accrued interest", xlabel="Settlement date", ylabel=ylabel)
    _money_axis(ax, factor)
    ax.plot([*dates], amounts, marker="o" if len(dates) < 20 else None, markersize=4, label=label)
    if min(amounts) < 0 and max(amounts) >= 0:
        ax.axhline(0, color=_MUTED, linewidth=0.8)
    return _format_path(ax, percent=False)
