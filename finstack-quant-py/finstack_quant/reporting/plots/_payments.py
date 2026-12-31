"""Trace accrued interest over a set of settlement dates.

Examples:
--------
>>> import finstack_quant.cashflows.builder as cfb
>>> from finstack_quant.cashflows.accrual import AccrualIndex
>>> from finstack_quant.cashflows.builder import CashFlowSchedule
>>> from finstack_quant.core.money import Money
>>> schedule = (
...     CashFlowSchedule
...     .builder()
...     .principal(Money(1000, "USD"), "2025-01-15", "2025-01-15", "2026-01-15")
...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
...     .amortization(cfb.AmortizationSpec.NONE)
...     .build()
... )
>>> callable(AccrualIndex.build(schedule, "USD", []).plot)
True
"""

from __future__ import annotations

from datetime import date
from itertools import pairwise
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _MUTED, _axes, _format_path, _money_axis, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.cashflows.accrual import AccrualIndex


class AccrualIndexPlots(_ObjectPlots):
    """Charts of an ``AccrualIndex``, reached as ``index.plot``.

    ``index.plot(dates)`` traces accrued interest across settlement dates.

    Examples:
    --------
    >>> import finstack_quant.cashflows.builder as cfb
    >>> from datetime import date
    >>> from decimal import Decimal
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.accrual import AccrualIndex
    >>> from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec, ScheduleParams
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.dates import Tenor
    >>> params = ScheduleParams(
    ...     stub="short_front",
    ...     grid="natural",
    ...     adjust_accrual_dates=False,
    ...     frequency=Tenor.parse("6M"),
    ...     day_count="30_360",
    ...     calendar_id="weekends_only",
    ...     business_day_convention="modified_following",
    ... )
    >>> from finstack_quant.cashflows.builder import CouponType
    >>> coupon = FixedCouponSpec(rate=Decimal("0.05"), schedule=params, coupon_type=CouponType.CASH)
    >>> builder = (
    ...     CashFlowSchedule
    ...     .builder()
    ...     .principal(Money(1000, "USD"), "2025-01-15", "2025-01-15", "2026-01-15")
    ...     .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
    ...     .amortization(cfb.AmortizationSpec.NONE)
    ... )
    >>> index = AccrualIndex.build(builder.fixed_cf(coupon).build(), "USD", [])
    >>> ax = index.plot([date(2025, 4, 15)], ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0])
    12.5
    """

    __slots__ = ()
    _obj: AccrualIndex

    def __call__(self, dates: Sequence[date], *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Trace signed accrued interest across settlement dates and ex-coupon windows.

        The index carries the contractual day count and explicit first-ex dates. A negative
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
        amounts = [index.get_accrued(day).amount for day in dates]
        factor, suffix = _scale(amounts)
        ylabel = f"Interest ({index.get_currency()}{suffix})"
        ax = _axes(ax, title="Accrued interest", xlabel="Settlement date", ylabel=ylabel)
        _money_axis(ax, factor)
        ax.plot([*dates], amounts, marker="o" if len(dates) < 20 else None, markersize=4, label=label)
        if min(amounts) < 0 and max(amounts) >= 0:
            ax.axhline(0, color=_MUTED, linewidth=0.8)
        return _format_path(ax, percent=False)
