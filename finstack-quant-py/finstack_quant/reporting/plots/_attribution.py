"""Inspect signed contributions to P&L or single-period returns.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.attribution import attribute_return_contribution
>>> result = attribute_return_contribution({"positions": [{"id": "A", "weight": 1.0, "return": 0.02}]})
>>> ax = result.plot(ax=Figure().subplots())
>>> float(ax.patches[0].get_width()) == result.portfolio_return
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from finstack_quant.reporting._theme import _ADVERSE_TEXT

from ._accessor import _ObjectPlots
from ._style import _MUTED, _axes, _money_axis, _scale, _sign_colors, _waterfall

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.attribution import PnlAttribution, ReturnContributionResult
    from finstack_quant.portfolio import PortfolioAttribution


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


def _pnl_waterfall(
    attribution: PnlAttribution | PortfolioAttribution, currency: str, total: float, ax: Axes | None
) -> Axes:
    """Draw the factor steps of either attribution, ending at the engine's total."""
    from finstack_quant.core.currency import Currency

    amounts = {row["field"]: row["amount"] for row in attribution.pct_of_total_by_bucket()}
    if any(amount["currency"] != currency for amount in amounts.values()):
        raise ValueError("Currency mismatch between factor contributions and total P&L.")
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


def _contributions(ax: Axes, rows: list[tuple[str, float]]) -> Axes:
    labels, values = zip(*rows, strict=True)
    ax.barh(range(len(rows)), values, color=_sign_colors(values, losses=True), height=0.65)
    ax.set_yticks(range(len(rows)), labels)
    ax.yaxis.set_inverted(True)
    ax.axvline(0, color=_MUTED, linewidth=0.9)
    return ax


class PnlAttributionPlots(_ObjectPlots):
    """Charts of a ``PnlAttribution``, reached as ``attribution.plot``.

    ``attribution.plot()`` bridges the P&L factor by factor to the total, and
    ``attribution.plot.detail()`` splits one factor into its lines.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.attribution import AttributionInputs, attribute_pnl
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond = Bond.example()
    >>> def market(day, rate):
    ...     return MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, rate, "act_365f"))
    >>> t0, t1 = "2025-01-15", "2025-01-16"
    >>> inputs = AttributionInputs(
    ...     market_t0=market(t0, 0.04), market_t1=market(t1, 0.041), as_of_t0=t0, as_of_t1=t1, method="parallel"
    ... )
    >>> result = attribute_pnl(bond, inputs)
    >>> ax = result.plot(ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == result.total_pnl
    True
    """

    __slots__ = ()
    _obj: PnlAttribution

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show the signed P&L contribution from each nonzero factor and the reported total.

        Factors use the reporting waterfall order followed by FX translation,
        cross-factor effects and residual. The final bar uses the engine total,
        independent of the displayed steps.

        Parameters
        ----------
        ax : matplotlib.axes.Axes or None
            Destination axes. Omit to create a figure with one panel.

        Returns:
        -------
        matplotlib.axes.Axes
            Waterfall in the instrument currency. Factors that round to zero at the
            currency's minor unit are omitted. Amounts from one million read in
            millions or billions, as the axis label states. A note flags an invalid
            result or an out-of-tolerance residual.

        Raises:
        ------
        ValueError
            If a monetary bucket uses a different currency from the total.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        attribution = self._obj
        attribution.validate_currencies()
        return _pnl_waterfall(attribution, attribution.currency, attribution.total_pnl, ax)

    def detail(
        self,
        *,
        component: Literal["carry", "credit_factor", "credit_carry", "cross_factor"] = "carry",
        ax: Axes | None = None,
    ) -> Axes:
        """Drill into one family of instrument P&L contributions without mixing hierarchy levels.

        The credit hierarchy requires credit factor attribution to be enabled.

        Parameters
        ----------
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
        >>> from finstack_quant.valuations.instruments import Bond
        >>> bond = Bond.example()
        >>> def market(day, rate):
        ...     return MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, rate, "act_365f"))
        >>> t0, t1 = "2025-01-15", "2025-02-18"
        >>> inputs = AttributionInputs(
        ...     market_t0=market(t0, 0.04), market_t1=market(t1, 0.041), as_of_t0=t0, as_of_t1=t1, method="parallel"
        ... )
        >>> attr = attribute_pnl(bond, inputs)
        >>> attr.plot.detail(component="carry", ax=Figure().subplots()).get_xlabel()
        'P&L (USD)'
        """
        attribution = self._obj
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


class PortfolioAttributionPlots(_ObjectPlots):
    """Charts of a ``PortfolioAttribution``, reached as ``attribution.plot``.

    ``attribution.plot()`` bridges the book's P&L factor by factor to the total.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.portfolio import Portfolio, Position, attribute_portfolio_pnl
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond, t0, t1 = Bond.example(), "2025-01-15", "2025-01-16"
    >>> def market(day, rate):
    ...     return MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, rate, "act_365f"))
    >>> book = (
    ...     Portfolio.builder("B", "USD", t0).entity("Fund").position(Position("A", bond, 1, entity_id="Fund")).build()
    ... )
    >>> result = attribute_portfolio_pnl(book, market(t0, 0.04), market(t1, 0.041), t0, t1, "parallel")
    >>> ax = result.plot(ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == result.total_pnl.amount
    True
    """

    __slots__ = ()
    _obj: PortfolioAttribution

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show the book's signed P&L contribution from each nonzero factor and the reported total.

        Factors use the reporting waterfall order followed by FX translation,
        cross-factor effects and residual. The final bar uses the engine total,
        independent of the displayed steps.

        Parameters
        ----------
        ax : matplotlib.axes.Axes or None
            Destination axes. Omit to create a figure with one panel.

        Returns:
        -------
        matplotlib.axes.Axes
            Waterfall in the portfolio base currency. Factors that round to zero at
            the currency's minor unit are omitted. Amounts from one million read in
            millions or billions, as the axis label states. A note flags an invalid
            result.

        Raises:
        ------
        ValueError
            If a monetary bucket uses a different currency from the total.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        attribution = self._obj
        total = attribution.total_pnl
        return _pnl_waterfall(attribution, str(total.currency), total.amount, ax)


class ReturnContributionResultPlots(_ObjectPlots):
    """Charts of a ``ReturnContributionResult``, reached as ``result.plot``.

    ``result.plot()`` compares contributions to one period of portfolio return.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.attribution import attribute_return_contribution
    >>> result = attribute_return_contribution({"positions": [{"id": "B", "weight": 1.0, "return": -0.02}]})
    >>> float(result.plot(ax=Figure().subplots()).patches[0].get_width()) == -0.02
    True
    """

    __slots__ = ()
    _obj: ReturnContributionResult

    def __call__(self, *, by: str = "instrument", ax: Axes | None = None) -> Axes:
        """Compare contributions to single-period portfolio return by instrument, group or factor.

        Contributions are weighted decimal returns, with losses negative.

        Parameters
        ----------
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
        """
        result = self._obj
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
