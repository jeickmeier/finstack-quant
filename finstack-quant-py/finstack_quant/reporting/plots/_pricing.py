"""Plot native option payoffs, credit curves, cashflows and P&L attribution.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.reporting import plots
>>> from finstack_quant.valuations.instruments import EquityOption
>>> ax = Figure().subplots()
>>> plots.expiry_payoff(EquityOption.example(), ax=ax) is ax
True
"""

from __future__ import annotations

from collections.abc import Sequence
from itertools import pairwise
from typing import TYPE_CHECKING

from finstack_quant.reporting._theme import _ADVERSE_TEXT

from ._style import _INK, _MUTED, _axes, _legend, _money_axis, _percent, _scale, _waterfall

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.attribution import PnlAttribution
    from finstack_quant.core.market_data import HazardCurve
    from finstack_quant.portfolio import PortfolioAttribution
    from finstack_quant.valuations.instruments import EquityOption, InstrumentCashflowEnvelope


# Canonical waterfall-order factor name -> (display label, PnlAttribution attribute).
# Order matches `attribution.default_waterfall_order()`; see the drift guard test.
_WF_FIELD: dict[str, tuple[str, str]] = {
    "carry": ("Carry", "carry"),
    "rates_curves": ("Rates", "rates_curves_pnl"),
    "credit_curves": ("Credit", "credit_curves_pnl"),
    "inflation_curves": ("Inflation", "inflation_curves_pnl"),
    "correlations": ("Correlations", "correlations_pnl"),
    "fx": ("FX", "fx_pnl"),
    "volatility": ("Vol", "vol_pnl"),
    "model_parameters": ("Model Params", "model_params_pnl"),
    "market_scalars": ("Market Scalars", "market_scalars_pnl"),
}
# Factors not in default_waterfall_order() but present on PnlAttribution; appended so
# the bars still sum to total_pnl.
_WF_TAIL: list[tuple[str, str]] = [
    ("FX Translation", "fx_translation_pnl"),
    ("Cross-Factor", "cross_factor_pnl"),
    ("Residual", "residual"),
]


def expiry_payoff(option: EquityOption, *, ax: Axes | None = None) -> Axes:
    """Draw the gross expiry payoff of one long unit of a vanilla equity option.

    Parameters
    ----------
    option : EquityOption
        Call or put whose strike determines the engine's 21-point spot grid,
        from 60% through 140% of strike. Excludes premium, position quantity
        and early exercise. Overlay options on the same underlying and currency.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a figure with one panel.

    Returns:
    -------
    matplotlib.axes.Axes
        Spot and per-unit payoff in the option currency, with a strike marker.

    Raises:
    ------
    ValueError
        If the strike is nonpositive or nonfinite.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import EquityOption
    >>> ax = plots.expiry_payoff(EquityOption.example(), ax=Figure().subplots())
    >>> len(ax.lines[0].get_xdata())
    21
    """
    from finstack_quant.models import vanilla_expiry_payoff_curve

    points = vanilla_expiry_payoff_curve(option.strike, option.option_type == "call")
    spots, payoff = zip(*points, strict=True)
    ax = _axes(
        ax,
        title="Gross payoff at expiry",
        xlabel=f"{option.underlying_ticker} spot ({option.currency})",
        ylabel=f"Payoff per long unit ({option.currency})",
    )
    (line,) = ax.plot(spots, payoff, label=f"{option.option_type.title()} · K = {option.strike:g}")
    ax.axvline(option.strike, color=line.get_color(), linestyle=":", linewidth=1)
    ax.margins(y=0.15)
    _legend(ax)
    return ax


def survival_curve(
    curve: HazardCurve,
    *,
    times: Sequence[float] | None = None,
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Plot credit survival probabilities on the hazard curve's year-fraction clock.

    Parameters
    ----------
    curve : HazardCurve
        Source of the survival probabilities. The curve ID labels the line.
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
    >>> from finstack_quant.reporting import plots
    >>> credit = HazardCurve.flat("Issuer", "2025-01-01", 0.02, 0.4, "act_365f")
    >>> ax = plots.survival_curve(credit, times=[0, 1, 5], ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[-1]) == credit.sp(5.0)
    True
    >>> plots.survival_curve(credit, label="Base", ax=Figure().subplots()).get_legend_handles_labels()[1]
    ['Base']
    """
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


def cashflow_ladder(
    cashflows: InstrumentCashflowEnvelope, *, currency: str | None = None, ax: Axes | None = None
) -> Axes:
    """Plot annual signed cashflows and native present values for one currency.

    Parameters
    ----------
    cashflows : InstrumentCashflowEnvelope
        Result of ``instrument_cashflows``. The engine groups cash by calendar year,
        omitting PIK and write-downs. Native PV precedes FX conversion and
        scenario price shocks and includes model recovery.
    currency : str or None
        Exact row currency code, such as "USD". Required for multiple currencies.
        A single currency is selected automatically.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a figure with one panel.

    Returns:
    -------
    matplotlib.axes.Axes
        Principal and other cash stacked by sign, with markers for annual PV.
        All amounts are expressed in whole units of the selected currency.

    Raises:
    ------
    ValueError
        If the choice of currency is ambiguous, no rows match, or a cash amount
        or native PV is nonfinite.
    ModuleNotFoundError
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
    >>> plots.cashflow_ladder(flows, ax=Figure().subplots()).get_ylabel()
    'Amount (USD m)'
    """
    ladders = {item["currency"]: item["rows"] for item in cashflows.calendar_year_ladder_by_currency()}
    if currency is None and len(ladders) == 1:
        currency = next(iter(ladders))
    if currency is None or not (rows := ladders.get(currency)):
        raise ValueError(f"Select one currency with cashflows. Available currencies: {list(ladders)}")
    years = [row["year"] for row in rows]
    other = [row["non_principal"] for row in rows]
    principal = [row["principal"] for row in rows]
    bottom = [v if (v >= 0) == (p >= 0) else 0.0 for v, p in zip(other, principal, strict=True)]
    factor, suffix = _scale([*other, *principal])
    ax = _axes(
        ax,
        title=f"Cashflows · {cashflows.instrument_id}",
        xlabel="Calendar year",
        ylabel=f"Amount ({currency}{suffix})",
    )
    _money_axis(ax, factor)
    ax.set_xticks(years[:: max(1, (len(years) + 7) // 8)])
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    ax.bar(years, other, label="Non-principal")
    ax.bar(years, principal, bottom=bottom, label="Principal")
    ax.scatter(years, [row["pv"] for row in rows], marker="D", s=22, color=_INK, label="Native PV", zorder=3)
    _legend(ax)
    return ax


def pnl_waterfall(attribution: PnlAttribution | PortfolioAttribution, *, ax: Axes | None = None) -> Axes:
    """Show the signed P&L contribution from each nonzero factor and the reported total.

    Parameters
    ----------
    attribution : PnlAttribution or PortfolioAttribution
        Native attribution result. Factors use the reporting waterfall order
        followed by FX translation, cross-factor effects and residual. The
        final bar uses the engine total, independent of the displayed steps.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a figure with one panel.

    Returns:
    -------
    matplotlib.axes.Axes
        Waterfall in instrument or portfolio base currency. Factors that
        round to zero at the currency's minor unit are omitted. Amounts from
        one million read in millions or billions, as the axis label states.
        A note flags any invalid result or out-of-tolerance instrument
        residual.

    Raises:
    ------
    ValueError
        If a monetary bucket uses a different currency from the total.
    ModuleNotFoundError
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
    >>> t0, t1 = "2025-01-15", "2025-01-16"
    >>> inputs = AttributionInputs(
    ...     market_t0=market(t0, 0.04), market_t1=market(t1, 0.041), as_of_t0=t0, as_of_t1=t1, method="parallel"
    ... )
    >>> result = attribute_pnl(bond, inputs)
    >>> ax = plots.pnl_waterfall(result, ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == result.total_pnl
    True
    """
    from finstack_quant.attribution import PnlAttribution

    if isinstance(attribution, PnlAttribution):
        attribution.validate_currencies()
        currency, total = attribution.currency, attribution.total_pnl
    else:
        currency, total = str(attribution.total_pnl.currency), attribution.total_pnl.amount

    amounts = {row["field"]: row["amount"] for row in attribution.pct_of_total_by_bucket()}
    if any(amount["currency"] != currency for amount in amounts.values()):
        raise ValueError("Currency mismatch between factor contributions and total P&L.")
    from finstack_quant.core.currency import Currency

    # A bucket smaller than the currency's minor unit, such as a 1e-24 residual, has no bar to draw.
    decimals = Currency(currency).decimals
    steps = [(label, float(amounts[field]["amount"])) for label, field in (*_WF_FIELD.values(), *_WF_TAIL)]
    labels = [label for label, value in steps if round(value, decimals)]
    values = [value for _, value in steps if round(value, decimals)]
    factor, suffix = _scale([*values, total])
    ax = _axes(ax, title="P&L attribution", xlabel="Factor", ylabel=f"P&L ({currency}{suffix})")
    _money_axis(ax, factor)
    _attribution_note(ax, attribution)
    return _waterfall(ax, labels, values, ("Total P&L", total), losses=True)


def _attribution_note(ax: Axes, attribution: PnlAttribution | PortfolioAttribution) -> None:
    """Keep engine reconciliation flags visible even when the caller sets the title."""
    from finstack_quant.attribution import PnlAttribution

    warnings = []
    if isinstance(attribution, PnlAttribution) and not attribution.residual_within_tolerance():
        warnings.append("Residual outside tolerance")
    if attribution.result_invalid:
        warnings.append("Invalid result")
    if warnings:
        ax.margins(y=0.18)
        ax.text(
            0.5,
            0.98,
            " · ".join(warnings),
            transform=ax.transAxes,
            ha="center",
            va="top",
            color=_ADVERSE_TEXT,
            fontsize=9,
            fontweight="bold",
        )
