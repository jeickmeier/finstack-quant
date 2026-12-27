"""Compare valuations, inspect credit curves and trace contractual cashflows.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import HazardCurve
>>> curve = HazardCurve.flat("Issuer", "2025-01-15", 0.02, 0.4, "act_365f")
>>> left, right = Figure().subplots(1, 2)
>>> _ = curve.plot(ax=left)
>>> _ = curve.plot.survival(ax=right)
"""

from __future__ import annotations

from datetime import date
from itertools import pairwise
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._metrics import _format_measure, _measure
from ._payments import _currency, _settlements
from ._style import _MUTED, _axes, _date_ticks, _legend, _money_axis, _percent, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.cashflows import SculptedDebtResult
    from finstack_quant.cashflows.builder import CashFlowSchedule
    from finstack_quant.core.market_data import BaseCorrelationCurve, HazardCurve
    from finstack_quant.valuations import ValuationResult
    from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope


def metric_comparison(
    results: Sequence[ValuationResult], metric: str | None = None, *, unit: str | None = None, ax: Axes | None = None
) -> Axes:
    """Compare one reported measure across instruments on the same valuation date.

    Parameters
    ----------
    results : sequence of ValuationResult
        One valuation per instrument ID, in display order. Monetary measures
        require a common currency. No FX conversion or notional scaling is applied.
    metric : str or None
        Exact key such as "duration_mod", "ytm" or "dv01", including any
        coordinate suffix. None selects the instrument value in native currency.
    unit : str or None
        Optional native unit label, for example "USD / bp". An undeclared
        metric is marked as such on a single bar. To compare such measures
        across instruments, supply their common unit explicitly. No scaling
        occurs; a declared fraction under a supplied unit keeps decimal ticks.
    ax : Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    Axes
        Bars at the raw engine values. Decimal rates have percentage labels.
        Currency sensitivity values retain the metric's own bump convention.

    Raises:
    ------
    ValueError
        If results are empty, IDs repeat, dates or units differ, the metric
        is nonfinite, an unknown unit is ambiguous across instruments, or
        monetary measures span multiple currencies.
    KeyError
        If an instrument lacks the requested measure.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> bond = Bond.example()
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    >>> value = price_instrument(bond, MarketContext().insert(curve), bond.issue_date, metrics=["ytm"])
    >>> ax = plots.metric_comparison([value], "ytm", ax=Figure().subplots())
    >>> float(ax.patches[0].get_height()) == value["ytm"]
    True
    """
    if not results:
        raise ValueError("Provide at least one valuation.")
    names = [r.instrument_id for r in results]
    if len(set(names)) != len(names):
        raise ValueError("Provide a single valuation per instrument ID.")
    if len({r.as_of for r in results}) > 1:
        raise ValueError("Select valuations on a common date.")
    if len(results) == 1 and metric is not None and results[0].metric_units().get(metric) == "unknown":
        unit = unit or "Raw value (unit unspecified)"
    values, label, kind = _measure(results, metric, unit)
    title = f"{metric or 'Instrument value'} · {results[0].as_of}"
    ax = _axes(ax, title=title, xlabel="Instrument", ylabel=label)
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    ax.bar(names, values)
    if len(names) > 4 or any(len(name) > 12 for name in names):
        ax.set_xticks(range(len(names)), names, rotation=35, ha="right", rotation_mode="anchor")
    _format_measure(ax, kind, unit)
    return ax


class HazardCurvePlots(_ObjectPlots):
    """Charts of a ``HazardCurve``, reached as ``curve.plot``.

    ``curve.plot()`` shows the default intensity of each interval.
    ``curve.plot.survival()`` shows survival probabilities.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import HazardCurve
    >>> curve = HazardCurve("A", "2025-01-01", [(1, 0.02), (3, 0.03)], recovery_rate=0.4, day_count="act_365f")
    >>> ax = curve.plot(ax=Figure().subplots())
    >>> list(ax.lines[0].get_ydata()[1:]) == curve.hazard_rates
    True
    """

    __slots__ = ()
    _obj: HazardCurve

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Plot the annual default intensity applying to each interval of a hazard curve.

        The curve is piecewise constant. Its first segment starts on the base date,
        and knot times are in years.

        Parameters
        ----------
        ax : Axes or None
            Existing panel for overlays or None for a new figure.

        Returns:
        -------
        Axes
            Step function through the final knot. Markers denote interval ends.
            Annual intensities are decimals displayed as percentages.

        Raises:
        ------
        ImportError
            If Matplotlib is unavailable.
        """
        curve = self._obj
        ax = _axes(ax, title="Default intensity", xlabel="Maturity (years)", ylabel="Annual hazard rate")
        rates = curve.hazard_rates
        ax.step(
            [0.0, *curve.knots],
            [rates[0], *rates],
            where="pre",
            marker="o",
            markevery=(1, 1),
            label=f"{curve.id} · {curve.base_date}",
        )
        _percent(ax)
        _legend(ax)
        return ax

    def survival(
        self, *, times: Sequence[float] | None = None, label: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Plot credit survival probabilities on the hazard curve's year-fraction clock.

        Parameters
        ----------
        times : Sequence[float] or None
            Strictly increasing nonnegative years from the base date. Defaults to a
            regular grid from zero through the final knot, including all source
            knots. Markers identify the knots or the explicit time grid.
        label : str or None
            Legend entry for this line, such as a scenario name when overlaying
            stressed curves. Defaults to the curve ID.
        ax : matplotlib.axes.Axes or None
            Destination axes. Omit to create a figure with one panel.

        Returns:
        -------
        matplotlib.axes.Axes
            Survival probabilities in decimal coordinates with percentage labels.

        Raises:
        ------
        ValueError
            If the time grid is empty, nonfinite, negative or out of order.
        TypeError
            If a time has an incompatible type.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import HazardCurve
        >>> credit = HazardCurve.flat("Issuer", "2025-01-01", 0.02, 0.4, "act_365f")
        >>> ax = credit.plot.survival(times=[0, 1, 5], ax=Figure().subplots())
        >>> float(ax.lines[0].get_ydata()[-1]) == credit.sp(5.0)
        True
        >>> credit.plot.survival(label="Base", ax=Figure().subplots()).get_legend_handles_labels()[1]
        ['Base']
        """
        curve = self._obj
        if times is None:
            import numpy as np

            knots = curve.knots
            grid = np.union1d(np.linspace(0, knots[-1], 201), knots)
            years = grid.tolist()
            markers = grid.searchsorted(knots).tolist()
        else:
            years = list(times)
            markers = None
        if not years or any(left >= right for left, right in pairwise(years)):
            raise ValueError("Select at least one maturity in strictly increasing order.")
        probabilities = [curve.sp(t) for t in years]
        ax = _axes(ax, title="Credit survival", xlabel="Maturity (years)", ylabel="Survival probability")
        ax.plot(years, probabilities, marker="o", markersize=3, markevery=markers, label=label or curve.id)
        _percent(ax)
        _legend(ax)
        return ax


class BaseCorrelationCurvePlots(_ObjectPlots):
    """Charts of a ``BaseCorrelationCurve``, reached as ``curve.plot``.

    ``curve.plot()`` shows base correlation by tranche detachment.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import BaseCorrelationCurve
    >>> curve = BaseCorrelationCurve("Index 5y", [(3.0, 0.26), (7.0, 0.35)])
    >>> ax = curve.plot(ax=Figure().subplots())
    >>> list(ax.lines[0].get_xdata()) == curve.detachment_points
    True
    """

    __slots__ = ()
    _obj: BaseCorrelationCurve

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show the quoted credit index base correlations across tranche detachments.

        Detachments are percentage points of index notional: a coordinate of 3
        means 3%.

        Parameters
        ----------
        ax : Axes or None
            Destination for this series. Omit for a new figure.

        Returns:
        -------
        Axes
            Both axes display percentages. Lines join the supplied knots only.

        Raises:
        ------
        ImportError
            If Matplotlib is unavailable.
        """
        curve = self._obj
        ax = _axes(ax, title="Tranche base correlation", xlabel="Detachment", ylabel="Base correlation")
        from matplotlib.ticker import PercentFormatter

        ax.plot(curve.detachment_points, curve.correlations, marker="o", label=curve.id)
        ax.xaxis.set_major_formatter(PercentFormatter(xmax=100))
        _percent(ax)
        _legend(ax)
        return ax


def cashflow_profile(
    cashflows: InstrumentCashflowEnvelope | CashFlowSchedule,
    *,
    currency: str | None = None,
    kind: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Inspect individual signed contractual settlements by date and flow type.

    Parameters
    ----------
    cashflows : InstrumentCashflowEnvelope or CashFlowSchedule
        Priced cashflow rows or a contractual schedule. Amounts are undiscounted
        in their native currency. Capitalizations, write-downs, noncash balance
        markers and model recovery PVs are excluded. Coincident payments remain
        separate observations.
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

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, instrument_cashflows
    >>> bond = Bond.example()
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    >>> flows = instrument_cashflows(bond, MarketContext().insert(curve), bond.issue_date, "discounting")
    >>> plots.cashflow_profile(flows, kind="fixed", ax=Figure().subplots()).get_ylabel()
    'Cash (USD)'
    """
    currency, rows = _settlements(cashflows, currency)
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


def outstanding_balance(schedule: CashFlowSchedule | InstrumentCashflowEnvelope, *, ax: Axes | None = None) -> Axes:
    """Trace outstanding principal on the schedule's economic balance dates.

    Parameters
    ----------
    schedule : CashFlowSchedule or InstrumentCashflowEnvelope
        Contractual schedule or priced rows with tracked principal. Envelopes
        use each principal event's closing balance on its economic date,
        which may differ from its adjusted payment date. Same-day movements
        retain their order within the envelope. A balance already
        outstanding before the first principal event, such as a revolver's
        opening drawn amount, starts the line at the earliest accrual start
        with that event's recorded beginning balance.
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
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.reporting import plots
    >>> schedule = CashFlowSchedule.builder().principal(Money(1000, "USD"), "2025-01-01", "2026-01-01").build()
    >>> ax = plots.outstanding_balance(schedule, ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Principal (USD)'
    """
    from finstack_quant.cashflows.builder import CashFlowSchedule

    if isinstance(schedule, CashFlowSchedule):
        balances = [(day, value.amount, str(value.currency)) for day, value in schedule.outstanding_by_date()]
    else:
        principal = [r for r in schedule.flows if r.get("principal_date") and r.get("ending_balance") is not None]
        balances = [(date.fromisoformat(r["principal_date"]), r["ending_balance"], r["currency"]) for r in principal]
        balances.sort(key=lambda row: row[0])
        # A balance outstanding before the first principal event is the beginning balance the
        # envelope records on that event, effective from the earliest accrual start it carries.
        starts = [r["accrual_start"] for r in schedule.flows if r.get("accrual_start") and r.get("beginning_balance")]
        if balances and starts:
            first = min(principal, key=lambda r: r["principal_date"])
            opening = date.fromisoformat(min(starts))
            if first.get("beginning_balance") and opening < balances[0][0]:
                balances.insert(0, (opening, first["beginning_balance"], first["currency"]))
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


def debt_service(result: SculptedDebtResult, *, coverage: bool = False, ax: Axes | None = None) -> Axes:
    """Compare cash available with scheduled debt service or inspect DSCR against target.

    Parameters
    ----------
    result : SculptedDebtResult
        Debt sizing output of sculpt_debt. Periods use accrual end dates to
        distinguish payments settling together. Scheduled service excludes
        capitalized interest and a separately redeemed terminal balloon.
    coverage : bool
        False plots period cash available for debt service (CFADS) and cash
        debt service in the loan currency. True shows actual and target debt
        service coverage ratios in multiples. Absent ratios leave gaps.
    ax : Axes or None
        Destination panel or None for a new figure.

    Returns:
    -------
    Axes
        The two selected series by contractual period end.

    Raises:
    ------
    ValueError
        If period data is empty or cannot be exported.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows import sculpt_debt
    >>> from finstack_quant.reporting import plots
    >>> cash = {"amount": "650000", "currency": "USD"}
    >>> debt = sculpt_debt({
    ...     "issue_date": "2025-01-15",
    ...     "maturity": "2026-01-15",
    ...     "currency": "USD",
    ...     "cfads": [["2025-07-15", cash], ["2026-01-15", cash]],
    ...     "target_dscr": {"type": "constant", "dscr": 1.3},
    ...     "rate": {"fixed": {"rate": 0.06}},
    ...     "schedule": {
    ...         "frequency": {"count": 6, "unit": "months"},
    ...         "day_count": "30_360",
    ...         "business_day_convention": "unadjusted",
    ...         "calendar_id": "weekends_only",
    ...         "stub": "none",
    ...         "end_of_month": False,
    ...         "payment_lag_days": 0,
    ...     },
    ... })
    >>> plots.debt_service(debt, coverage=True, ax=Figure().subplots()).get_ylabel()
    'DSCR (x)'
    """
    data = result.to_arrow().to_dict()
    dates = data["accrual_end"]
    if not dates:
        raise ValueError("The debt schedule contains no periods.")
    if coverage:
        ax = _axes(ax, title="Debt service coverage", xlabel="Period end", ylabel="DSCR (x)")
        ax.plot(dates, data["actual_dscr"], "o-", label="Actual")
        ax.plot(dates, data["target_dscr"], "x--", label="Target")
    else:
        factor, suffix = _scale(v for key in ("cfads", "total_debt_service") for v in data[key] if v is not None)
        currency = result.sized_principal.currency
        ax = _axes(ax, title="Debt service", xlabel="Period end", ylabel=f"Amount ({currency}{suffix})")
        _money_axis(ax, factor)
        ax.plot(dates, data["cfads"], "o-", label="CFADS")
        ax.plot(dates, data["total_debt_service"], "o-", label="Scheduled debt service")
        ax.margins(y=0.20)
    _date_ticks(ax)
    _legend(ax)
    return ax
