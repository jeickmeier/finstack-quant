"""Display instrument metrics on dates, risk coordinates and full repricing grids.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
>>> from finstack_quant.valuations.instruments import Bond, price_instrument
>>> from finstack_quant.reporting import plots
>>> bond = Bond.example()
>>> day = bond.issue_date
>>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
>>> mark = price_instrument(bond, market, day, metrics=["ytm"])
>>> plots.metric_history([mark], "ytm", ax=Figure().subplots()).get_ylabel()
'Percentage'
"""

from __future__ import annotations

from math import isfinite, nan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _axes, _date_ticks, _heatmap, _legend, _money_axis

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes

    from finstack_quant.reporting import FuturesCurve, MetricGrid
    from finstack_quant.valuations import ValuationResult


def _measure(
    results: Sequence[ValuationResult], metric: str | None, unit: str | None = None
) -> tuple[list[float], str, str]:
    """Read exact measures and use the producer's unit, including futures quote conventions."""
    values = [r.price if metric is None else r[metric] for r in results]
    if not values or not all(map(isfinite, values)):
        raise ValueError("Supply at least one valuation with finite measures.")
    units = {"currency"} if metric is None else {r.metric_units()[metric] for r in results}
    if len(units) != 1:
        raise ValueError("Select measures with a common declared unit.")
    kind = units.pop()
    if kind in {"currency", "currency_per_unit", "fx_rate", "unknown"} and len({r.currency for r in results}) != 1:
        raise ValueError("Select monetary results in a single currency.")
    return values, _unit_label(kind, results[0].currency, unit), kind


def _unit_label(kind: str, currency: str, unit: str | None) -> str:
    if kind == "unknown" and (not unit or not unit.strip()):
        raise ValueError("Supply unit= for a measure without a declared unit.")
    if unit:
        return unit
    return {
        "currency": currency,
        "currency_per_unit": f"{currency} / unit",
        "decimal": "Percentage",
        "percent": "Percent",
        "basis_points": "bp",
    }.get(kind, kind.replace("_", " "))


def _format_measure(ax: Axes, kind: str, unit: str | None, *, horizontal: bool = False) -> None:
    """Percent ticks for a declared fraction the caller did not relabel; thousands separators otherwise."""
    if kind in {"decimal", "percent"} and not unit:
        from matplotlib.ticker import PercentFormatter

        axis = ax.xaxis if horizontal else ax.yaxis
        axis.set_major_formatter(PercentFormatter(xmax=1 if kind == "decimal" else 100))
    else:
        _money_axis(ax, 1.0, axis="x" if horizontal else "y")


def _same_trade(results: Sequence[ValuationResult], *, same_date: bool) -> None:
    if not results or len({(r.instrument_id, r.currency) for r in results}) != 1:
        raise ValueError("Use one instrument and currency per series.")
    if same_date and len({r.as_of for r in results}) != 1:
        raise ValueError("Use one valuation date per scenario grid.")


def metric_history(
    results: Sequence[ValuationResult],
    metric: str | None = None,
    *,
    label: str | None = None,
    unit: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Trace one instrument's PV, quoted price, yield or sensitivity through valuation dates.

    Parameters
    ----------
    results : sequence of ValuationResult
        One mark per date for the same instrument and currency. Observations are
        sorted by the engine's effective valuation date. No dates are synthesized.
    metric : str or None
        Exact scalar or qualified key. Omit for native PV. Decimal rates and
        per-hundred quotes retain their distinct coordinates.
    label : str or None
        Legend entry. Defaults to the instrument ID and selected measure.
    unit : str or None
        Axis wording in the native units. Required for an undeclared unit.
        Setting a label never converts or scales the data, and a declared
        fraction under a supplied label (such as "variance") keeps its
        decimal ticks instead of percentages.
    ax : Axes or None
        Existing axes for overlays. Omit to start a new figure.

    Returns:
    -------
    Axes
        The marked time series in native units with percentage tick formatting where applicable.

    Raises:
    ------
    ValueError
        For empty input, repeated dates, mismatched instruments, currencies or
        units, nonfinite measures or an undeclared unit without a label.
    KeyError
        A result lacks the requested metric.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> from finstack_quant.reporting import plots
    >>> bond = Bond.example()
    >>> def mark(day):
    ...     curve = DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f")
    ...     return price_instrument(bond, MarketContext().insert(curve), day, metrics=["clean_price_pct"])
    >>> history = [mark("2025-01-15"), mark("2025-02-15")]
    >>> ax = plots.metric_history(history, "clean_price_pct", ax=Figure().subplots())
    >>> ax.yaxis.get_major_formatter().xmax
    100.0
    """
    import numpy as np

    ordered = sorted(results, key=lambda r: r.as_of)
    _same_trade(ordered, same_date=False)
    dates = [r.as_of for r in ordered]
    if len(set(dates)) != len(dates):
        raise ValueError("Provide one mark per valuation date.")
    values, ylabel, kind = _measure(ordered, metric, unit)
    name = ordered[0].instrument_id
    ax = _axes(ax, title=name, xlabel="Valuation date", ylabel=ylabel)
    ax.plot(
        np.asarray(dates, dtype="datetime64[D]"),
        values,
        marker="o" if len(dates) <= 24 else None,
        label=label or f"{name} · {metric or 'PV'}",
    )
    _date_ticks(ax)
    _format_measure(ax, kind, unit)
    _legend(ax)
    return ax


class MetricGridPlots(_ObjectPlots):
    """Show a two-factor repricing matrix of PV or a single reported metric.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> from finstack_quant import reporting
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> mark = price_instrument(bond, market, day, metrics=["dv01"])
    >>> ax = reporting.MetricGrid({(0, 0): mark}).plot(
    ...     "dv01", xlabel="Rate (bp)", ylabel="Spread (bp)", ax=Figure().subplots()
    ... )
    >>> float(ax.images[0].get_array()[0, 0]) == mark["dv01"]
    True
    """

    __slots__ = ()
    _obj: MetricGrid

    def __call__(
        self, metric: str | None = None, *, xlabel: str, ylabel: str, unit: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Show a two-factor repricing matrix of PV or a single reported metric.

        Parameters
        ----------
        metric : str or None
            Exact key such as "delta" or "cs01::ACME-HZD". Omit for PV.
            Cells show levels, without subtracting a reference case.
        xlabel : str
            Horizontal shock or market variable and its units.
        ylabel : str
            Vertical shock or market variable and its units.
        unit : str or None
            Display unit for the cell values. Defaults to the engine convention.
            Required when the engine reports an unknown unit. No rescaling occurs.
        ax : Axes or None
            Existing panel. Omit for a new figure.

        Returns:
        -------
        Axes
            Heatmap with ascending x and descending y labels and a symmetric
            color range for values of both signs. Add a colorbar via ax.images[-1].

        Raises:
        ------
        ValueError
            The grid is empty, coordinates or marks are nonfinite, observations
            are incompatible or the metric has no declared or supplied unit.
        TypeError
            Coordinates are not numerical pairs.
        KeyError
            A supplied valuation lacks the requested measure.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> from finstack_quant import reporting
        >>> bond = Bond.example()
        >>> day = bond.issue_date
        >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
        >>> mark = price_instrument(bond, market, day, metrics=["dv01"])
        >>> ax = reporting.MetricGrid({(0, 0): mark}).plot(
        ...     "dv01", xlabel="Rate (bp)", ylabel="Spread (bp)", ax=Figure().subplots()
        ... )
        >>> float(ax.images[0].get_array()[0, 0]) == mark["dv01"]
        True
        """
        results = self._obj.results
        marks = list(results.values())
        _same_trade(marks, same_date=True)
        if not all(isfinite(x) and isfinite(y) for x, y in results):
            raise ValueError("Supply finite scenario coordinates.")
        values, units, kind = _measure(marks, metric, unit)
        grid = dict(zip(results, values, strict=True))
        xs = sorted({x for x, _ in grid})
        ys = sorted({y for _, y in grid}, reverse=True)
        rows = [[grid.get((x, y), nan) for x in xs] for y in ys]
        limit = max(map(abs, values)) if min(values) < 0 < max(values) else None
        title = f"{marks[0].instrument_id} · {metric or 'PV'} ({units})"
        ax = _axes(ax, title=title, xlabel=xlabel, ylabel=ylabel)
        fmt = ".2%" if kind == "decimal" else ",.4g"
        if kind == "currency" and all(v == 0 or abs(v) >= 100 for v in values):
            fmt = ",.0f"
        return _heatmap(ax, rows, [str(x) for x in xs], [str(y) for y in ys], limit=limit, fmt=fmt)


class FuturesCurvePlots(_ObjectPlots):
    """Plot the listed futures strip in contract quote units by expiry.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext, PriceCurve
    >>> from finstack_quant.valuations.instruments import CommodityFuture, price_instrument
    >>> from finstack_quant import reporting
    >>> contract = CommodityFuture.example()
    >>> curve = PriceCurve(
    ...     contract.forward_curve_id,
    ...     "2025-01-02",
    ...     [(0, 100), (2, 98)],
    ...     kind="price",
    ...     day_count="act_365f",
    ...     interp="linear",
    ...     extrapolation="flat",
    ... )
    >>> mark = price_instrument(contract, MarketContext().insert(curve), "2025-01-02", metrics=["futures_price"])
    >>> ax = reporting.FuturesCurve({contract.expiry: mark}).plot(label="Iron ore", ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == mark["futures_price"]
    True
    """

    __slots__ = ()
    _obj: FuturesCurve

    def __call__(self, *, label: str, ax: Axes | None = None) -> Axes:
        """Plot the listed futures strip in contract quote units by expiry.

        Parameters
        ----------
        label : str
            Market and quote convention for the legend, such as "WTI · USD/bbl".
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Expiry-ordered contract quotes. These are exchange levels independent
            of position size and the contract's mark-to-market PV.

        Raises:
        ------
        ValueError
            If the strip is empty, dates or currencies differ, instrument IDs
            repeat, or marks have incompatible, nonfinite or unknown quote units.
        KeyError
            A contract lacks the futures_price metric.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import MarketContext, PriceCurve
        >>> from finstack_quant.valuations.instruments import CommodityFuture, price_instrument
        >>> from finstack_quant import reporting
        >>> contract = CommodityFuture.example()
        >>> curve = PriceCurve(
        ...     contract.forward_curve_id,
        ...     "2025-01-02",
        ...     [(0, 100), (2, 98)],
        ...     kind="price",
        ...     day_count="act_365f",
        ...     interp="linear",
        ...     extrapolation="flat",
        ... )
        >>> mark = price_instrument(contract, MarketContext().insert(curve), "2025-01-02", metrics=["futures_price"])
        >>> ax = reporting.FuturesCurve({contract.expiry: mark}).plot(label="Iron ore", ax=Figure().subplots())
        >>> float(ax.lines[0].get_ydata()[0]) == mark["futures_price"]
        True
        """
        contracts = self._obj.contracts
        import numpy as np

        dates = sorted(contracts)
        marks = [contracts[d] for d in dates]
        if len({(r.as_of, r.currency) for r in marks}) != 1:
            raise ValueError("Supply futures on one valuation date in one currency.")
        if len({r.instrument_id for r in marks}) != len(marks):
            raise ValueError("Supply distinct futures contracts.")
        values, units, _ = _measure(marks, "futures_price")
        ax = _axes(ax, title=f"Futures strip · {marks[0].as_of}", xlabel="Contract expiry", ylabel=units)
        ax.plot(np.asarray(dates, dtype="datetime64[D]"), values, marker="o", label=label)
        _date_ticks(ax)
        _legend(ax)
        return ax
