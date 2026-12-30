"""Charts of a full-revaluation ladder in its native shock units.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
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
>>> _ = ladder.plot.delta(ax=left)
>>> _ = ladder.plot.gamma(ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _MUTED, _axes, _legend

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.valuations.instruments import RiskLadder


class RiskLadderPlots(_ObjectPlots):
    """Plot one position's P&L, delta and gamma across the requested shocks.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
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
    >>> ax = ladder.plot(ax=Figure().subplots())
    >>> ax.get_ylabel()
    'P&L (USD)'
    """

    __slots__ = ()
    _obj: RiskLadder

    def __call__(self, *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Show gains and losses relative to the unshocked position.

        Parameters
        ----------
        label : str or None
            Legend entry. Defaults to the instrument identifier.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            P&L in reporting currency, with zero change marked.

        Raises:
        ------
        ImportError
            If Matplotlib is unavailable.
        """
        return self._draw("pnl", self._obj.pnl, label, ax)

    def delta(self, *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Show the signed slope per spot unit or basis point at each shock.

        Parameters
        ----------
        label : str or None
            Legend entry. Defaults to the instrument identifier.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Local delta in reporting currency per spot unit or basis point.

        Raises:
        ------
        ImportError
            If Matplotlib is unavailable.
        """
        return self._draw("delta", self._obj.delta, label, ax)

    def gamma(self, *, label: str | None = None, ax: Axes | None = None) -> Axes:
        """Show full curvature per squared spot unit or squared basis point.

        Parameters
        ----------
        label : str or None
            Legend entry. Defaults to the instrument identifier.
        ax : Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        Axes
            Local gamma in reporting currency per squared unit.

        Raises:
        ------
        ImportError
            If Matplotlib is unavailable.
        """
        return self._draw("gamma", self._obj.gamma, label, ax)

    def _draw(self, field: str, values: list[float], label: str | None, ax: Axes | None) -> Axes:
        ladder = self._obj
        unit = ladder.shock_unit
        currency = ladder.currency
        denominator = "spot unit" if unit == "percent" else "bp"
        name, units = {
            "delta": ("Delta", f"{currency} / {denominator}"),
            "gamma": ("Gamma", f"{currency} / {denominator}²"),
            "pnl": ("P&L", currency),
        }[field]
        ax = _axes(
            ax,
            title=f"{name} ladder · {ladder.as_of}",
            xlabel="Spot shock (%)" if unit == "percent" else "Shock (bp)",
            ylabel=f"{name} ({units})",
        )
        first = not ax.has_data()
        ax.plot(ladder.shock, values, marker="o", markersize=4, label=label or ladder.instrument_id)
        if first:
            ax.xaxis.set_major_formatter(lambda x, _pos: f"{x:+g}" if x else "0")
            ax.axvline(0, color=_MUTED, linestyle="--", linewidth=0.9, zorder=1)
            if field == "pnl" or min(values) <= 0 <= max(values):
                ax.axhline(0, color=_MUTED, linewidth=0.9, zorder=1)
        _legend(ax)
        return ax
