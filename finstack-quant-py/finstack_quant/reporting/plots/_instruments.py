"""Compare valuations, inspect credit curves and test sculpted debt service.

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

from itertools import pairwise
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._metrics import _format_measure, _measure
from ._style import _MUTED, _axes, _date_ticks, _legend, _money_axis, _percent, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.cashflows import SculptedDebtResult
    from finstack_quant.core.market_data import BaseCorrelationCurve, HazardCurve
    from finstack_quant.valuations import ValuationResult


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


class SculptedDebtResultPlots(_ObjectPlots):
    """Charts of a ``SculptedDebtResult``, reached as ``debt.plot``.

    ``debt.plot()`` compares cash available with debt service, and
    ``debt.plot(coverage=True)`` the coverage ratio with its target.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows import sculpt_debt
    >>> cash = {"amount": "650000", "currency": "USD"}
    >>> debt = sculpt_debt({
    ...     "issue_date": "2025-01-15",
    ...     "maturity": "2026-01-15",
    ...     "currency": "USD",
    ...     "cfads": [["2025-07-15", cash], ["2026-01-15", cash]],
    ...     "target_dscr": {"type": "constant", "dscr": 1.3},
    ...     "rate": {"fixed": {"rate": "0.06"}},
    ...     "schedule": {
    ...         "frequency": {"count": 6, "unit": "months"},
    ...         "day_count": "30_360",
    ...         "business_day_convention": "unadjusted",
    ...         "calendar_id": "weekends_only",
    ...         "stub": "none",
    ...         "grid": "natural",
    ...         "adjust_accrual_dates": False,
    ...         "payment_lag_days": 0,
    ...     },
    ... })
    >>> debt.plot(coverage=True, ax=Figure().subplots()).get_ylabel()
    'DSCR (x)'
    """

    __slots__ = ()
    _obj: SculptedDebtResult

    def __call__(self, *, coverage: bool = False, ax: Axes | None = None) -> Axes:
        """Compare cash available with scheduled debt service or inspect DSCR against target.

        Periods use accrual end dates to distinguish payments settling together.
        Scheduled service excludes capitalized interest and a separately redeemed
        terminal balloon.

        Parameters
        ----------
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
        """
        result = self._obj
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
