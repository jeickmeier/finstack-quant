"""Inspect raw fixing projections and accrued interest.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.cashflows.fixings import ProjectedFixing
>>> from finstack_quant.reporting import plots
>>> fixings = [ProjectedFixing("SOFR", "2025-01-01", 0.04), ProjectedFixing("SOFR", "2025-04-01", 0.038)]
>>> ax = Figure().subplots()
>>> plots.projected_fixings(fixings, rate=True, ax=ax) is ax
True
"""

from __future__ import annotations

from datetime import date
from itertools import pairwise
from math import nan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _MUTED, _axes, _format_path, _money_axis, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.cashflows.accrual import AccrualIndex
    from finstack_quant.cashflows.fixings import ProjectedFixing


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


class AccrualIndexPlots(_ObjectPlots):
    """Charts of an ``AccrualIndex``, reached as ``index.plot``.

    ``index.plot(dates)`` traces accrued interest across settlement dates.

    Examples:
    --------
    >>> from datetime import date
    >>> from decimal import Decimal
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.accrual import AccrualIndex
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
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
    >>> ax = index.plot([date(2025, 4, 15)], ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0])
    12.5
    """

    __slots__ = ()
    _obj: AccrualIndex

    def __call__(self, dates: Sequence[date], *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Trace signed accrued interest across settlement dates and ex-coupon windows.

        The index carries the contractual day count and ex-coupon rule. A negative
        accrual is a rebate to the buyer.

        Parameters
        ----------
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
        """
        index = self._obj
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
