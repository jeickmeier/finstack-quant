"""Inspect signed contributions to P&L or single-period returns.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.attribution import attribute_return_contribution
>>> from finstack_quant.reporting import plots
>>> result = attribute_return_contribution({"positions": [{"id": "A", "weight": 1.0, "return": 0.02}]})
>>> ax = plots.return_contributions(result, ax=Figure().subplots())
>>> float(ax.patches[0].get_width()) == result.portfolio_return
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from finstack_quant.reporting._theme import _ADVERSE_TEXT

from ._style import _MUTED, _axes, _money_axis, _scale, _sign_colors

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.attribution import PnlAttribution, ReturnContributionResult


def _contributions(ax: Axes, rows: list[tuple[str, float]]) -> Axes:
    labels, values = zip(*rows, strict=True)
    ax.barh(range(len(rows)), values, color=_sign_colors(values, losses=True), height=0.65)
    ax.set_yticks(range(len(rows)), labels)
    ax.yaxis.set_inverted(True)
    ax.axvline(0, color=_MUTED, linewidth=0.9)
    return ax


def pnl_detail(
    attribution: PnlAttribution,
    *,
    component: Literal["carry", "credit_factor", "credit_carry", "cross_factor"] = "carry",
    ax: Axes | None = None,
) -> Axes:
    """Drill into one family of instrument P&L contributions without mixing hierarchy levels.

    Parameters
    ----------
    attribution : PnlAttribution
        Instrument attribution with detailed rows for the requested family.
        The credit hierarchy requires credit factor attribution to be enabled.
    component : str
        "carry" (default) shows the available coupon, pull-to-par, roll-down and
        funding lines. "credit_factor" shows generic, hierarchy levels, adder and
        curve shape. "credit_carry" shows the rates and credit split of carry.
        "cross_factor" shows interaction pairs. Deeper splits remain available
        in attribution.to_long_table().
    ax : Axes or None
        Destination axes. Omit for a new panel.

    Returns:
    -------
    Axes
        Signed component amounts in the attribution currency, in engine order.

    Raises:
    ------
    ValueError
        If the component is unknown or unavailable, currencies disagree, or
        the result cannot be exported as detailed rows.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.attribution import AttributionInputs, attribute_pnl
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond = Bond.example()
    >>> def market(day, rate):
    ...     return MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, rate, "act_365f"))
    >>> t0, t1 = "2025-01-15", "2025-02-18"
    >>> inputs = AttributionInputs(
    ...     market_t0=market(t0, 0.04), market_t1=market(t1, 0.041), as_of_t0=t0, as_of_t1=t1, method="parallel"
    ... )
    >>> attr = attribute_pnl(bond, inputs)
    >>> plots.pnl_detail(attr, component="carry", ax=Figure().subplots()).get_xlabel()
    'P&L (USD)'
    """
    sublines = {
        "carry": ("coupon_income", "pull_to_par", "roll_down", "funding_cost"),
        "credit_factor": ("generic", "level", "adder", "curve_shape"),
        "credit_carry": ("rates_total", "credit_total"),
        "cross_factor": ("by_pair",),
    }
    if component not in sublines:
        raise ValueError(f"Select one of {list(sublines)}.")
    attribution.validate_currencies()
    data = attribution.to_long_table().to_dict()
    rows = []
    for factor, sub, key, amount in zip(data["factor"], data["sub"], data["key_a"], data["amount"], strict=True):
        if factor == component and sub in sublines[component]:
            label = key if sub in {"level", "by_pair"} else sub.replace("_", " ").title()
            rows.append((label, amount))
    if not rows:
        raise ValueError(f"No {component} detail for this attribution.")
    title = f"{component.replace('_', ' ').title()} · {attribution.instrument_id}"
    factor, suffix = _scale(amount for _, amount in rows)
    ax = _axes(ax, title=title, xlabel=f"P&L ({attribution.currency}{suffix})", ylabel="", grid="x")
    _money_axis(ax, factor, axis="x")
    if attribution.result_invalid:
        ax.text(0.5, 0.98, "Invalid result", transform=ax.transAxes, ha="center", va="top", color=_ADVERSE_TEXT)
    return _contributions(ax, rows)


def return_contributions(result: ReturnContributionResult, *, by: str = "instrument", ax: Axes | None = None) -> Axes:
    """Compare contributions to single-period portfolio return by instrument, group or factor.

    Parameters
    ----------
    result : ReturnContributionResult
        Native output of attribute_return_contribution. Contributions are
        weighted decimal returns, with losses negative.
    by : str
        "instrument" (default) shows total-return contributions. "active"
        uses the benchmark-relative instrument contributions. "factor" includes
        the specific return when present. "group:sector" selects the sector
        dimension, with the exact group name following "group:".
    ax : Axes or None
        Destination panel. Omit to create a figure.

    Returns:
    -------
    Axes
        Signed contributions in engine order, in decimals with percentage labels.

    Raises:
    ------
    ValueError
        If the view is unknown or the requested contributions are unavailable.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.attribution import attribute_return_contribution
    >>> from finstack_quant.reporting import plots
    >>> result = attribute_return_contribution({"positions": [{"id": "B", "weight": 1.0, "return": -0.02}]})
    >>> float(plots.return_contributions(result, ax=Figure().subplots()).patches[0].get_width()) == -0.02
    True
    """
    title = "Return contributions"
    if by in {"instrument", "active"}:
        key = "active_contribution" if by == "active" else "contribution"
        if by == "active":
            title = "Active return contributions"
        instruments = result.instrument_contribution
        if any(row.get(key) is None for row in instruments):
            raise ValueError(f"Missing {key} for one or more instruments.")
        rows = [(r["id"], r[key]) for r in instruments]
    elif by == "factor":
        rows = [(r["factor"], r["contribution"]) for r in result.factor_contribution]
        if result.specific_return is not None:
            rows.append(("Specific", result.specific_return))
    elif by.startswith("group:"):
        groups = result.group_contribution.get(by.removeprefix("group:"), [])
        rows = [(r["key"], r["contribution"]) for r in groups]
    else:
        raise ValueError("Choose instrument, active, factor or group:<dimension>.")
    if not rows:
        raise ValueError(f"No contributions available for {by!r}.")
    group = "instrument" if by == "active" else by.removeprefix("group:")
    ax = _axes(ax, title=f"{title} by {group}", xlabel="Contribution", ylabel="", grid="x")
    from matplotlib.ticker import PercentFormatter

    ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
    return _contributions(ax, rows)
