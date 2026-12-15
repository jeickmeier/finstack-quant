"""Compare native full-revaluation ladders across spot or basis-point shocks.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
>>> from finstack_quant.reporting import plots
>>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
>>> from finstack_quant.valuations.instruments import Bond, price_instrument, risk_ladder
>>> bond = Bond.example()
>>> day = bond.issue_date
>>> curve = DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f")
>>> market = MarketContext().insert(curve)
>>> def reprice(bp):
...     op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, bp)
...     shifted = apply_scenario(ScenarioSpec("rate", [op]), market, day)
...     return price_instrument(bond, shifted.market, day)
>>> ladder = risk_ladder(reprice, shocks=[-25.0, 0.0, 25.0])
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.delta_ladder(ladder, ax=left)
>>> _ = plots.gamma_ladder(ladder, ax=right)
"""

from __future__ import annotations

from math import isfinite
from typing import TYPE_CHECKING

from ._style import _MUTED, _axes, _legend

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.core.table import ArrowTable


def _ladder(ladder: ArrowTable, field: str, label: str | None, ax: Axes | None) -> Axes:
    """Keep shock coordinates and local risk in the units supplied by the native ladder."""
    columns = ladder.to_dict()
    keys = ("instrument_id", "as_of", "currency", "shock_unit", "step")
    if not ladder.num_rows or not {*keys, "shock", field}.issubset(columns):
        raise ValueError("Provide a nonempty risk_ladder table.")
    if any(len(set(columns[key])) != 1 for key in keys):
        raise ValueError("Use one instrument, valuation date, currency, shock unit and step per ladder.")
    instrument, day, currency, unit, _step = (columns[key][0] for key in keys)
    if unit not in {"bp", "percent"}:
        raise ValueError("The shock unit must be 'bp' or 'percent'.")
    pairs = list(zip(columns["shock"], columns[field], strict=True))
    if any(x is None or y is None or not isfinite(x) or not isfinite(y) for x, y in pairs):
        raise ValueError("Use finite ladder values and shock coordinates.")
    if len(set(columns["shock"])) != len(pairs):
        raise ValueError("Use distinct shocks in a ladder.")
    shocks, values = zip(*sorted(pairs), strict=True)
    denominator = "spot unit" if unit == "percent" else "bp"
    name, units = {
        "delta": ("Delta", f"{currency} / {denominator}"),
        "gamma": ("Gamma", f"{currency} / {denominator}²"),
        "pnl": ("P&L", currency),
    }[field]
    ax = _axes(
        ax,
        title=f"{name} ladder · {day}",
        xlabel="Spot shock (%)" if unit == "percent" else "Shock (bp)",
        ylabel=f"{name} ({units})",
    )
    first = not ax.has_data()
    ax.plot(shocks, values, marker="o", markersize=4, label=label or instrument)
    if first:
        ax.xaxis.set_major_formatter(lambda x, _pos: f"{x:+g}" if x else "0")
        ax.axvline(0, color=_MUTED, linestyle="--", linewidth=0.9, zorder=1)
        if field == "pnl" or min(values) <= 0 <= max(values):
            ax.axhline(0, color=_MUTED, linewidth=0.9, zorder=1)
    _legend(ax)
    return ax


def delta_ladder(ladder: ArrowTable, *, label: str | None = None, ax: Axes | None = None) -> Axes:
    """Show the local slope of position value at each supplied shock.

    Parameters
    ----------
    ladder : ArrowTable
        Output of ``risk_ladder`` for one position and date. With a base spot,
        +5 means a 5% spot increase and delta is currency per spot unit.
        Without spot, +5 means 5 bp and delta is currency per bp, retaining
        the sign of the upward move.
    label : str or None
        Legend entry. Defaults to the instrument identifier.
    ax : Axes or None
        Existing axes or None to create a figure.

    Returns:
    -------
    Axes
        Native delta against ordered numeric shocks with zero marked.

    Raises:
    ------
    ValueError
        If the ladder is empty, lacks required fields, mixes valuation
        contexts, has unknown units, repeats shocks or has nonfinite data.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument, risk_ladder
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f")
    >>> market = MarketContext().insert(curve)
    >>> def reprice(bp):
    ...     op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, bp)
    ...     shifted = apply_scenario(ScenarioSpec("rate", [op]), market, day)
    ...     return price_instrument(bond, shifted.market, day)
    >>> ladder = risk_ladder(reprice, shocks=[-25.0, 0.0, 25.0])
    >>> ax = plots.delta_ladder(ladder, ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Delta (USD / bp)'
    """
    return _ladder(ladder, "delta", label, ax)


def gamma_ladder(ladder: ArrowTable, *, label: str | None = None, ax: Axes | None = None) -> Axes:
    """Show how local curvature of position value varies across shocks.

    Parameters
    ----------
    ladder : ArrowTable
        Output of ``risk_ladder`` for one position and date. With a base spot,
        +5 means a 5% spot increase and gamma is currency per squared spot
        unit. Without spot, +5 means 5 bp and gamma is currency per bp squared.
    label : str or None
        Legend entry. Defaults to the instrument identifier.
    ax : Axes or None
        Existing axes or None to create a figure.

    Returns:
    -------
    Axes
        Native gamma against ordered numeric shocks with zero marked.

    Raises:
    ------
    ValueError
        If the ladder is empty, lacks required fields, mixes valuation
        contexts, has unknown units, repeats shocks or has nonfinite data.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument, risk_ladder
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f")
    >>> market = MarketContext().insert(curve)
    >>> def reprice(bp):
    ...     op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, bp)
    ...     shifted = apply_scenario(ScenarioSpec("rate", [op]), market, day)
    ...     return price_instrument(bond, shifted.market, day)
    >>> ladder = risk_ladder(reprice, shocks=[-25.0, 0.0, 25.0])
    >>> ax = plots.gamma_ladder(ladder, ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Gamma (USD / bp²)'
    """
    return _ladder(ladder, "gamma", label, ax)


def pnl_ladder(ladder: ArrowTable, *, label: str | None = None, ax: Axes | None = None) -> Axes:
    """Trace the change in fully repriced position value from the unshocked mark.

    Parameters
    ----------
    ladder : ArrowTable
        Output of ``risk_ladder`` for one position and date. The shock
        coordinate is in percentage points of base spot when supplied
        (+5 means +5%) or basis points otherwise (+5 means +5 bp).
        P&L retains the valuation currency and position size.
    label : str or None
        Legend entry. Defaults to the instrument identifier.
    ax : Axes or None
        Existing axes or None to create a figure.

    Returns:
    -------
    Axes
        Native P&L against ordered numeric shocks with zero marked on both axes.

    Raises:
    ------
    ValueError
        If the ladder is empty, lacks required fields, mixes valuation
        contexts, has unknown units, repeats shocks or has nonfinite data.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument, risk_ladder
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> curve = DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f")
    >>> market = MarketContext().insert(curve)
    >>> def reprice(bp):
    ...     op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, bp)
    ...     shifted = apply_scenario(ScenarioSpec("rate", [op]), market, day)
    ...     return price_instrument(bond, shifted.market, day)
    >>> ladder = risk_ladder(reprice, shocks=[-25.0, 0.0, 25.0])
    >>> ax = plots.pnl_ladder(ladder, ax=Figure().subplots())
    >>> ax.get_ylabel()
    'P&L (USD)'
    """
    return _ladder(ladder, "pnl", label, ax)
