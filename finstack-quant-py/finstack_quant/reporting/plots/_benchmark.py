"""Rolling benchmark sensitivities and fitted factor exposures.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> from finstack_quant.reporting import plots
>>> prices = pd.DataFrame({"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3))
>>> perf = Performance(prices, benchmark_ticker="B", frequency="daily")
>>> plots.rolling_greeks(perf.rolling_greeks("A", 2, 0.0), ax=Figure().subplots()).get_ylabel()
'Beta'
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import TYPE_CHECKING, Literal

from ._analytics import _rolling_path
from ._style import _MUTED, _axes, _sign_colors

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.analytics import MultiFactorResult, RollingGreeks


def rolling_greeks(
    result: RollingGreeks,
    *,
    metric: Literal["alpha", "beta"] = "beta",
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Trace a portfolio's Jensen alpha or market beta over paired rolling windows.

    Parameters
    ----------
    result : RollingGreeks
        Output of Performance.rolling_greeks, including its window-end dates.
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

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3))
    >>> perf = Performance(prices, benchmark_ticker="B", frequency="daily")
    >>> result = perf.rolling_greeks("A", 2, risk_free_rate=0.02)
    >>> plots.rolling_greeks(result, metric="alpha", ax=Figure().subplots()).get_ylabel()
    'Annualized alpha'
    """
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


def factor_betas(
    result: MultiFactorResult, *, factor_names: Sequence[str] | None = None, ax: Axes | None = None
) -> Axes:
    """Show signed factor sensitivities in the order used to fit the portfolio.

    Parameters
    ----------
    result : MultiFactorResult
        Output of analytics.multi_factor_greeks or Performance.multi_factor_greeks.
        Each slope uses the supplied predictor units. Compare magnitudes only
        across factors on the same scale.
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

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import multi_factor_greeks
    >>> from finstack_quant.reporting import plots
    >>> result = multi_factor_greeks([0.01, 0.02, 0.03], [[0.0, 0.01, 0.02]], 12.0, "excess")
    >>> ax = plots.factor_betas(result, factor_names=["Market"], ax=Figure().subplots())
    >>> ax.get_yticklabels()[0].get_text()
    'Market'
    """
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
