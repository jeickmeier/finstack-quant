"""Plot native option payoffs.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.valuations.instruments import EquityOption
>>> ax = Figure().subplots()
>>> EquityOption.example().plot.expiry_payoff(ax=ax) is ax
True
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _axes, _legend

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.valuations.instruments import EquityOption


class EquityOptionPlots(_ObjectPlots):
    """Charts of an ``EquityOption``, reached as ``option.plot``.

    An option's terms have no single picture, so there is no main chart.
    ``option.plot.expiry_payoff()`` shows the gross payoff at expiry.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.valuations.instruments import EquityOption
    >>> EquityOption.example().plot.expiry_payoff(ax=Figure().subplots()).get_title()
    'Gross payoff at expiry'
    """

    __slots__ = ()
    _obj: EquityOption

    def expiry_payoff(self, *, ax: Axes | None = None) -> Axes:
        """Draw the gross expiry payoff of one long unit of a vanilla equity option.

        The strike sets the engine's 21-point spot grid, from 60% through 140% of
        strike. Premium, position quantity and early exercise are excluded. Overlay
        options on the same underlying and currency.

        Parameters
        ----------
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
        >>> from finstack_quant.valuations.instruments import EquityOption
        >>> ax = EquityOption.example().plot.expiry_payoff(ax=Figure().subplots())
        >>> len(ax.lines[0].get_xdata())
        21
        """
        option = self._obj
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
