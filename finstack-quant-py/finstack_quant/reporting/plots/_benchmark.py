"""Rolling benchmark sensitivities and fitted factor exposures.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> prices = pd.DataFrame({"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3))
>>> perf = Performance(prices, benchmark_ticker="B", frequency="daily")
>>> perf.rolling_greeks("A", 2, 0.0).plot(ax=Figure().subplots()).get_ylabel()
'Beta'
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._analytics import _rolling_path
from ._style import _MUTED, _axes, _sign_colors

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.analytics import MultiFactorResult, RollingGreeks


class RollingGreeksPlots(_ObjectPlots):
    """Charts of a ``RollingGreeks``, reached as ``greeks.plot``.

    ``greeks.plot()`` traces rolling beta, and ``greeks.plot(metric="alpha")`` rolling
    alpha.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> prices = pd.DataFrame({"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3))
    >>> perf = Performance(prices, benchmark_ticker="B", frequency="daily")
    >>> result = perf.rolling_greeks("A", 2, risk_free_rate=0.02)
    >>> result.plot(metric="alpha", ax=Figure().subplots()).get_ylabel()
    'Annualized alpha'
    """

    __slots__ = ()
    _obj: RollingGreeks

    def __call__(
        self, *, metric: Literal["alpha", "beta"] = "beta", label: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Trace a portfolio's Jensen alpha or market beta over paired rolling windows.

        Parameters
        ----------
        metric : str
            "beta" (default) shows the fitted market slope. "alpha" shows the
            annualized Jensen intercept on decimal coordinates with percentage ticks.
        label : str or None
            Optional legend text identifying the portfolio or window. Omit for no label.
        ax : Axes or None
            Existing axes with the same metric. Omit for a new figure.

        Returns:
        -------
        Axes
            One path against completed window ends with gaps at undefined fits.

        Raises:
        ------
        ValueError
            The metric is unknown or no window has a finite estimate.
        ImportError
            Matplotlib is unavailable.
        """
        result = self._obj
        if metric not in {"alpha", "beta"}:
            raise ValueError("Choose alpha or beta")
        alpha = metric == "alpha"
        return _rolling_path(
            result.dates,
            result.alphas if alpha else result.betas,
            ylabel="Annualized alpha" if alpha else "Beta",
            percent=alpha,
            label=label,
            ax=ax,
        )


class MultiFactorResultPlots(_ObjectPlots):
    """Charts of a ``MultiFactorResult``, reached as ``fit.plot``.

    ``fit.plot()`` shows the fitted factor betas.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import multi_factor_greeks
    >>> result = multi_factor_greeks([0.01, 0.02, 0.03], [[0.0, 0.01, 0.02]], 12.0, "excess")
    >>> ax = result.plot(factor_names=["Market"], ax=Figure().subplots())
    >>> ax.get_yticklabels()[0].get_text()
    'Market'
    """

    __slots__ = ()
    _obj: MultiFactorResult

    def __call__(self, *, factor_names: Sequence[str] | None = None, ax: Axes | None = None) -> Axes:
        """Show signed factor sensitivities in the order used to fit the portfolio.

        Each slope uses the supplied predictor units. Compare magnitudes only across
        factors on the same scale.

        Parameters
        ----------
        factor_names : sequence of str or None
            One name per factor, in model order. Omit for numbered labels starting at one.
        ax : Axes or None
            Existing axes to draw on. Omit for a new figure.

        Returns:
        -------
        Axes
            Factor betas as horizontal bars around zero. The annualized intercept
            and residual volatility remain available in the result table.

        Raises:
        ------
        ValueError
            There are no factors, or factor names are misaligned or a bare string.
        ImportError
            Matplotlib is unavailable.
        """
        result = self._obj
        betas = result.betas
        if (
            not len(betas)
            or isinstance(factor_names, str)
            or (factor_names is not None and len(factor_names) != len(betas))
        ):
            raise ValueError("Provide one label per fitted factor")
        names = list(factor_names) if factor_names is not None else [f"Factor {i + 1}" for i in range(len(betas))]
        ax = _axes(ax, title="Factor exposures", xlabel="Beta", ylabel="Factor", grid="x")
        ax.barh(range(len(betas)), betas, color=_sign_colors(betas))
        ax.set_yticks(range(len(betas)), names)
        ax.yaxis.set_inverted(True)
        ax.axvline(0, color=_MUTED, linewidth=0.8)
        return ax
