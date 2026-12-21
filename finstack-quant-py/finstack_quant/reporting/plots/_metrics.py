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
>>> mark = price_instrument(bond, market, day, metrics=["ytm", "bucketed_dv01"])
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.metric_buckets(mark, "bucketed_dv01", ax=left)
>>> _ = plots.metric_history([mark], "ytm", ax=right)
"""

from __future__ import annotations

from math import isfinite, nan
from typing import TYPE_CHECKING

from ._style import _MUTED, _axes, _date_ticks, _heatmap, _legend, _money_axis, _sign_colors, _waterfall

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from datetime import date

    from matplotlib.axes import Axes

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


def metric_grid(
    results: Mapping[tuple[float, float], ValuationResult],
    metric: str | None = None,
    *,
    xlabel: str,
    ylabel: str,
    unit: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Show a two-factor repricing matrix of PV or a single reported metric.

    Parameters
    ----------
    results : mapping of (float, float) to ValuationResult
        Finite (horizontal, vertical) scenario coordinates mapped to native
        valuations for one trade, date and currency. Missing combinations stay
        blank. Each distinct coordinate occupies one column or row.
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
    >>> from finstack_quant.reporting import plots
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> mark = price_instrument(bond, market, day, metrics=["dv01"])
    >>> ax = plots.metric_grid({(0, 0): mark}, "dv01", xlabel="Rate (bp)", ylabel="Spread (bp)", ax=Figure().subplots())
    >>> float(ax.images[0].get_array()[0, 0]) == mark["dv01"]
    True
    """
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


def metric_buckets(result: ValuationResult, metric: str, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
    """Rank signed risk contributions by absolute size across native metric coordinates.

    Parameters
    ----------
    result : ValuationResult
        Instrument result carrying qualified entries such as delta by leg,
        hazard sensitivity by tenor or weight risk by constituent.
    metric : str
        Unqualified canonical base, such as "delta". The scalar total is
        excluded. Use a single family with identical units and bump conventions.
    unit : str or None
        Horizontal axis label including any bump or contract unit. Defaults
        to the declared unit and is required for undeclared units.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Horizontal bars in raw units with every decoded coordinate visible.

    Raises:
    ------
    ValueError
        The base is invalid, has no components, contains nonfinite values or
        lacks a common unit. Unknown units require an explicit axis label.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> from finstack_quant.reporting import plots
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f")
    >>> mark = price_instrument(bond, MarketContext().insert(curve), day, metrics=["bucketed_dv01"])
    >>> ax = plots.metric_buckets(mark, "bucketed_dv01", unit="USD / bp", ax=Figure().subplots())
    >>> len(ax.patches) == len(mark.metric_series("bucketed_dv01"))
    True
    """
    rows = sorted(result.metric_series(metric), key=lambda row: abs(row[1]))
    if not rows or not all(isfinite(value) for _, value in rows):
        raise ValueError("Supply a metric with finite coordinate entries.")
    units = {u for key, u in result.metric_units().items() if key.startswith(f"{metric}::")}
    if len(units) != 1:
        raise ValueError("Select a metric with a common unit for all coordinates.")
    kind = units.pop()
    xlabel = _unit_label(kind, result.currency, unit)
    ax = _axes(ax, title=f"{result.instrument_id} · {metric}", xlabel=xlabel, ylabel="Risk coordinate", grid="x")
    values = [v for _, v in rows]
    ax.barh(range(len(rows)), values, color=_sign_colors(values))
    ax.set_yticks(range(len(rows)), [" / ".join(keys) for keys, _ in rows])
    ax.axvline(0, color=_MUTED, linewidth=0.8)
    _format_measure(ax, kind, unit, horizontal=True)
    return ax


def theta_bridge(result: ValuationResult, *, ax: Axes | None = None) -> Axes:
    """Compare signed carry and roll-down with the instrument's reported theta.

    Parameters
    ----------
    result : ValuationResult
        Request ``theta``, ``theta_carry``, ``theta_roll_down`` and
        ``theta_period_days`` together. Monetary amounts cover the engine's
        actual horizon, which may be fractional or zero. A model that ages
        only the exercise clock can assign all time decay to roll-down.
    ax : Axes or None
        Existing axes or None to create a figure.

    Returns:
    -------
    Axes
        Signed waterfall in valuation currency. The final bar shows native
        theta independently of the components, with no daily rescaling.

    Raises:
    ------
    KeyError
        If a required measure is missing.
    ValueError
        If the horizon is negative or a required measure is nonfinite.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> keys = ["theta", "theta_carry", "theta_roll_down", "theta_period_days"]
    >>> value = price_instrument(bond, market, day, metrics=keys)
    >>> ax = plots.theta_bridge(value, ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == value["theta"]
    True
    """
    days = result["theta_period_days"]
    amounts = [result["theta_carry"], result["theta_roll_down"]]
    total = result["theta"]
    if days < 0 or not all(map(isfinite, (days, *amounts, total))):
        raise ValueError("Theta needs finite amounts and a nonnegative, finite horizon.")
    unit = f"{result.currency} over {days:g} day{'' if days == 1 else 's'}"
    ax = _axes(ax, title=f"{result.instrument_id} · theta", xlabel="", ylabel=unit)
    return _waterfall(ax, ["Carry", "Roll-down"], amounts, ("Theta", total), losses=True, annotate=True)


def carry_bridge(result: ValuationResult, *, ax: Axes | None = None) -> Axes:
    """Reconcile coupon income, pull to par, roll-down and funding to reported carry.

    Parameters
    ----------
    result : ValuationResult
        A priced trade with carry_total, coupon_income, pull_to_par,
        roll_down and funding_cost in the valuation currency. When the engine
        flags an unavailable yield split, roll-down includes pull to par.
    ax : Axes or None
        Target axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Signed waterfall over the reported horizon. Funding cost is displayed
        as a deduction. The last bar is the native carry_total.

    Raises:
    ------
    KeyError
        One of the five required measures was not returned by the engine.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> from finstack_quant.reporting import plots
    >>> bond = Bond.example()
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    >>> keys = ["carry_total", "coupon_income", "pull_to_par", "roll_down", "funding_cost"]
    >>> mark = price_instrument(bond, MarketContext().insert(curve), bond.issue_date, metrics=keys)
    >>> ax = plots.carry_bridge(mark, ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == mark["carry_total"]
    True
    """
    total = result["carry_total"]
    amounts = [result["coupon_income"], result["pull_to_par"], result["roll_down"], -result["funding_cost"]]
    labels = ["Coupon income", "Pull to par", "Roll-down", "Funding"]
    if result.get_metric("carry_decomposition_degenerate"):
        labels[1:3] = ["Unsplit PV change"]
        amounts[1:3] = [result["roll_down"]]
    days = result.get_metric("theta_period_days")
    horizon = "" if days is None else f" · {days:g} calendar day{'' if days == 1 else 's'}"
    ax = _axes(ax, title=f"{result.instrument_id} · carry{horizon}", xlabel="", ylabel=result.currency)
    return _waterfall(ax, labels, amounts, ("Total carry", total), losses=True, annotate=True)


def futures_curve(contracts: Mapping[date, ValuationResult], *, label: str, ax: Axes | None = None) -> Axes:
    """Plot the listed futures strip in contract quote units by expiry.

    Parameters
    ----------
    contracts : mapping of date to ValuationResult
        Contract expiries and marks for one underlying on a common valuation
        date. Request futures_price at pricing. Use one quote convention and
        currency throughout. Missing expiries are not interpolated into the data.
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
    >>> from finstack_quant.reporting import plots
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
    >>> ax = plots.futures_curve({contract.expiry: mark}, label="Iron ore", ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == mark["futures_price"]
    True
    """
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
