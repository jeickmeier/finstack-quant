"""Inspect option values, Greek profiles, volatility buckets and FX forwards.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.models import OptionMarketParams
>>> from finstack_quant.reporting import plots
>>> contract = OptionMarketParams(
...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
... )
>>> ax = plots.option_profile(contract, [80, 100, 120], metric="delta", ax=Figure().subplots())
>>> len(ax.lines[0].get_xdata())
3
"""

from __future__ import annotations

from itertools import pairwise
from math import isfinite, nan
from typing import TYPE_CHECKING, Literal

from ._metrics import _format_measure, _measure, _same_trade
from ._style import _INK, _MUTED, _axes, _heatmap, _legend, _log_axis, _period_ticks

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from matplotlib.axes import Axes
    import numpy as np
    from numpy.typing import NDArray

    from finstack_quant.core.market_data import DateLike, MarketContext
    from finstack_quant.models import DeltaHedgeLedger, OptionMarketParams
    from finstack_quant.valuations import ValuationResult
    from finstack_quant.valuations.instruments import FxForward


def option_profile(
    market: OptionMarketParams | Mapping[str, object],
    spots: Sequence[float] | NDArray[np.float64],
    *,
    metric: Literal["price", "delta", "gamma", "vega", "theta", "rho_r", "rho_q"] = "price",
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Trace a European option price or one Black-Scholes Greek against spot.

    Parameters
    ----------
    market : OptionMarketParams or mapping
        Call or put inputs accepted by the native BSM model. Use annual decimal
        volatility, continuous annual decimal rates and dividend yield, expiry
        in years, and spot and strike in the same quote units.
    spots : Sequence[float] or numpy.ndarray
        Positive strictly increasing spot prices in the contract's quote units.
        Other inputs including strike and volatility remain fixed.
    metric : str
        "price" (default) per long unit, "delta", "gamma", "vega", "theta",
        "rho_r" (rate) or "rho_q" (dividend yield). Vega and rhos use one
        percentage point. Theta uses one day on a 365-day basis.
    label : str or None
        Legend label for overlays. Omit to use the option type and strike.
    ax : Axes or None
        Destination axes. Omit to create one figure.

    Returns:
    -------
    Axes
        Native prices or sensitivities at the requested spot levels.
        An unavailable Greek breaks the line.

    Raises:
    ------
    ValueError
        If the grid, metric or model inputs are invalid or all Greeks are unavailable.
    TypeError
        If a model input or grid value has an incompatible type.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> ax = plots.option_profile(call, [90, 100, 110], ax=Figure().subplots())
    >>> assert abs(ax.lines[0].get_ydata()[1] - 10.450583572185565) < 1e-12
    """
    from finstack_quant.models import OptionMarketParams, bs_greeks_many, bs_price_many

    units = {
        "price": "Price per unit",
        "delta": "Delta per spot unit",
        "gamma": "Gamma per spot unit²",
        "vega": "Vega per vol point",
        "theta": "Theta per day",
        "rho_r": "Rate rho per percentage point",
        "rho_q": "Dividend rho per percentage point",
    }
    if metric not in units:
        raise ValueError(f"Choose a metric from {list(units)}")
    if metric == "price":
        values = bs_price_many(market, spots=spots).tolist()
    else:
        greeks = bs_greeks_many(market, spots=spots)
        if all(g is None for g in greeks):
            raise ValueError("Greeks are unavailable at every requested spot.")
        values = [nan if g is None else getattr(g, metric) for g in greeks]
    if any(a >= b for a, b in pairwise(spots)):
        raise ValueError("Supply strictly increasing spot levels.")
    if label is None:
        if isinstance(market, OptionMarketParams):
            side, strike = market.option_type, market.strike
        else:
            side, strike = market["option_type"], market["strike"]
        label = f"{str(side).title()} · K = {strike}"
    ax = _axes(ax, title=f"Black-Scholes · {metric}", xlabel="Underlying spot", ylabel=units[metric])
    ax.plot(spots, values, label=label, marker="o" if len(spots) <= 12 else None)
    _legend(ax)
    return ax


def hedge_pnl(ledger: DeltaHedgeLedger, *, ax: Axes | None = None) -> Axes:
    """Compare each day's hedged P&L with its gamma-theta estimate.

    Parameters
    ----------
    ledger : DeltaHedgeLedger
        Ledger from ``delta_hedge``. Amounts are for its whole position, in
        the currency of the spot.
    ax : Axes or None
        Destination axes. Omit to create one figure.

    Returns:
    -------
    Axes
        Paired bars per closing date after the opening trade, with the
        cumulative P&L as a line.

    Raises:
    ------
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models import delta_hedge
    >>> from finstack_quant.reporting import plots
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> ledger = delta_hedge(call, -1, "2025-01-15", [("2025-01-16", 101), ("2025-01-17", 100)])
    >>> len(plots.hedge_pnl(ledger, ax=Figure().subplots()).patches)
    4
    """
    rows = ledger.rows[1:]
    ax = _axes(ax, title="Delta hedge · Daily P&L", xlabel="Closing date", ylabel="P&L of the position")
    ax.bar([i - 0.19 for i in range(len(rows))], [row.pnl for row in rows], width=0.38, label="P&L")
    ax.bar(
        [i + 0.19 for i in range(len(rows))],
        [row.gamma_theta_pnl for row in rows],
        width=0.38,
        label="Gamma-theta estimate",
    )
    ax.plot(range(len(rows)), [row.cumulative_pnl for row in rows], color=_INK, marker="o", label="Cumulative P&L")
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    _period_ticks(ax, [row.date.strftime("%a %d %b") for row in rows])
    _legend(ax)
    return ax


def price_profile(
    results: Mapping[float, ValuationResult],
    *,
    xlabel: str,
    metric: str | None = None,
    unit: str | None = None,
    label: str | None = None,
    references: Mapping[str, float] | None = None,
    logx: bool = False,
    ax: Axes | None = None,
) -> Axes:
    """Plot an instrument's repriced PV or metric against one scenario coordinate.

    Parameters
    ----------
    results : Mapping[float, ValuationResult]
        Finite levels mapped to native valuations of the same instrument, on
        one date in one currency. Supply full pricing results, including any
        position quantity. Levels are displayed in increasing order.
    xlabel : str
        Scenario variable and units, such as "Barrier level (USD)".
    metric : str or None
        Exact metric key on each revaluation. Omit for present value.
    unit : str or None
        Optional native axis unit including the sensitivity bump if relevant.
        Required for undeclared metrics. Does not convert or scale values; a
        declared fraction under a supplied unit keeps decimal ticks.
    label : str or None
        Series name. Omit for the instrument ID.
    references : mapping of str to float or None
        Labelled horizontal levels in the same units as the measure, such
        as a closed-form price to compare the repricings with. Omit for none.
    logx : bool
        Draw the scenario coordinate on a logarithmic scale with plain
        number ticks, for coordinates that grow geometrically such as
        fixing or observation counts. Levels must then be positive.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Trade PV or the selected measure in native units at each level.

    Raises:
    ------
    ValueError
        If the mapping is empty, coordinates are nonfinite (or nonpositive
        with ``logx``), or instrument,
        valuation date, currency or metric units differ across marks, or
        the measure is nonfinite or lacks both a known unit and a label.
    KeyError
        A result lacks the requested metric.
    TypeError
        If a coordinate is nonnumeric.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> bond = Bond.example()
    >>> def mark(rate):
    ...     curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, rate, "act_365f")
    ...     return price_instrument(bond, MarketContext().insert(curve), bond.issue_date)
    >>> grid = {rate: mark(rate) for rate in [0.03, 0.04, 0.05]}
    >>> ax = plots.price_profile(grid, xlabel="Continuous rate (decimal)", ax=Figure().subplots())
    >>> ax.get_ylabel()
    'PV (USD)'
    """
    if not results or not all(isfinite(x) for x in results):
        raise ValueError("Supply a nonempty mapping of finite scenario levels to valuations.")
    levels = sorted(results)
    if logx and levels[0] <= 0:
        raise ValueError("A logarithmic axis needs positive levels.")
    marks = [results[x] for x in levels]
    _same_trade(marks, same_date=True)
    values, units, kind = _measure(marks, metric, unit)
    ax = _axes(ax, title=f"Repricing · {marks[0].as_of}", xlabel=xlabel, ylabel=f"{metric or 'PV'} ({units})")
    ax.plot(levels, values, marker="o", markersize=3, label=label or marks[0].instrument_id)
    for name, level in (references or {}).items():
        ax.axhline(level, color=_MUTED, linestyle=":", linewidth=1.2, label=name)
    if logx:
        _log_axis(ax, levels)
    _format_measure(ax, kind, unit)
    _legend(ax)
    return ax


def vega_heatmap(result: ValuationResult, *, surface_id: str | None = None, ax: Axes | None = None) -> Axes:
    """Map signed bucketed vega by source expiry and strike.

    Parameters
    ----------
    result : ValuationResult
        Precomputed instrument valuation requested with "bucketed_vega".
        Each cell is the PV sensitivity per one absolute volatility point
        (0.01) in the result currency. A nonzero residual appears separately
        for the whole instrument, even when selecting just one surface.
    surface_id : str or None
        Exact surface identifier. Required when multiple surfaces are present.
        Omit to select the only surface.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Signed node sensitivities sorted numerically on both axes. Absent
        coordinates are left blank. The color scale is centered on zero.
        A single (1y, 1) bucket can represent a flat surface. Its coordinates
        carry no reliable location, so it is shown without strike or expiry.
        A residual without any nodes is displayed on its own.

    Raises:
    ------
    ValueError
        If neither nodes nor a nonzero residual are present, a selected
        surface is ambiguous or absent, or the coordinates are invalid.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.dates import DayCount, VolatilityClock
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import EquityOption, price_instrument
    >>> option, day = EquityOption.example(), date(2024, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat(option.discount_curve_id, day, 0.04, "act_365f"))
    >>> _ = market.insert_price(option.spot_id, 4600, "USD").insert_price(option.div_yield_id, 0.01)
    >>> _ = market.insert(
    ...     VolSurface(
    ...         option.vol_surface_id,
    ...         [0.25, 1.0],
    ...         [4000, 5000],
    ...         [[0.2, 0.18], [0.22, 0.19]],
    ...         secondary_axis="strike",
    ...         quote_type="black_lognormal",
    ...         interpolation_mode="vol",
    ...         expiry_clock=VolatilityClock(day, DayCount.ACT_365F),
    ...     )
    ... )
    >>> result = price_instrument(option, market, day, metrics=["bucketed_vega"])
    >>> plots.vega_heatmap(result, ax=Figure().subplots()).images[0].get_array().shape
    (2, 2)
    """
    buckets = result.metric_series("bucketed_vega")
    residual = result.get_metric("bucketed_vega_residual")
    units = f"{result.currency} per vol point"
    note = f"Instrument residual {residual:+.5g} {units}" if residual else ""
    if not buckets and note and surface_id is None:
        ax = _axes(ax, title="Vega", xlabel="", ylabel="")
        ax.set_xticks([])
        ax.set_yticks([])
        ax.text(0.5, 0.5, f"No surface nodes\n{note}", transform=ax.transAxes, ha="center", va="center", color=_INK)
        return ax
    if not buckets or any(len(coords) != 3 for coords, _ in buckets):
        raise ValueError("Request bucketed_vega with surface, expiry and strike coordinates.")
    surfaces = {coords[0] for coords, _ in buckets}
    if surface_id is None and len(surfaces) == 1:
        surface_id = next(iter(surfaces))
    if surface_id not in surfaces:
        raise ValueError(f"Choose one surface from {sorted(surfaces)}")
    data = {(expiry, strike): v for (sid, expiry, strike), v in buckets if sid == surface_id}
    expiries = sorted({e for e, _ in data}, key=lambda e: float(e.removesuffix("y")))
    strikes = sorted({s for _, s in data}, key=float)
    values = [[data.get((expiry, strike), nan) for strike in strikes] for expiry in expiries]
    title = f"{surface_id} · Vega ({units})"
    # A flat surface and a one-node observed grid can share this exact key.
    if expiries == ["1y"] and strikes == ["1"]:
        strikes, expiries = [""], [""]
        ax = _axes(ax, title=title, xlabel="Single bucket without expiry or strike allocation", ylabel="")
    else:
        ax = _axes(ax, title=title, xlabel="Strike", ylabel="Expiry")
    _heatmap(ax, values, strikes, expiries, limit=max(map(abs, data.values())), fmt=".3g")
    if note:
        ax.annotate(
            note,
            xy=(0.5, 0),
            xycoords=ax.xaxis.label,
            xytext=(0, -4),
            textcoords="offset points",
            ha="center",
            va="top",
            fontsize="small",
            color=_INK,
        )
    return ax


def fx_forward_curve(
    forwards: Sequence[FxForward],
    market: MarketContext,
    as_of: DateLike,
    *,
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Draw the outright FX forward term structure at contract maturities.

    Parameters
    ----------
    forwards : Sequence[FxForward]
        Contracts for one ordered currency pair at distinct maturities.
        Market rates use each contract's spot basis, any quoted spot and its
        discount curves. Contracted delivery rates do not affect the line.
    market : MarketContext
        Market with the domestic and foreign curves and FX quotes where needed.
    as_of : datetime.date or str
        Valuation date or ISO date used for every forward calculation.
    label : str or None
        Legend label for comparing markets. Defaults to the pair and valuation date.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Outright quote-currency units per base unit in maturity order.

    Raises:
    ------
    ValueError
        If contracts are absent, pairs differ, dates repeat or an input is invalid.
    KeyError
        If a discount curve or required FX quote is missing.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import FxForward
    >>> day = "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
    >>> _ = market.insert(DiscountCurve.flat("EUR-OIS", day, 0.02, "act_365f"))
    >>> strip = [
    ...     FxForward.example().to_builder().quoted_spot(1.10).maturity(d).build() for d in ["2025-03-15", "2025-09-15"]
    ... ]
    >>> ax = plots.fx_forward_curve(strip, market, day, ax=Figure().subplots())
    >>> ax.get_ylabel()
    'USD per EUR'
    """
    pairs = {(f.base_currency, f.quote_currency) for f in forwards}
    if len(pairs) != 1:
        raise ValueError("Specify forwards for one ordered currency pair.")
    base, quote = next(iter(pairs))
    strip = sorted(forwards, key=lambda f: f.maturity)
    dates = [f.maturity for f in strip]
    if len(set(dates)) != len(dates):
        raise ValueError("Supply distinct forward maturities.")
    rates = [f.market_forward_rate(market, as_of) for f in strip]
    ax = _axes(ax, title="Outright forwards", xlabel="Maturity", ylabel=f"{quote} per {base}")
    from matplotlib.dates import AutoDateLocator, ConciseDateFormatter
    import numpy as np

    ax.plot(np.asarray(dates), rates, marker="o", label=label or f"{base}/{quote} · {as_of}")
    locator = AutoDateLocator(minticks=3, maxticks=6)
    ax.xaxis.set_major_locator(locator)
    ax.xaxis.set_major_formatter(ConciseDateFormatter(locator))
    _legend(ax)
    return ax
