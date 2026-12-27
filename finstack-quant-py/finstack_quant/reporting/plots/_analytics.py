"""Lookback and rolling views of realized investment performance.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> from finstack_quant.reporting import plots
>>> prices = pd.DataFrame({"Fund": [100, 99, 102]}, index=pd.date_range("2025-01-01", periods=3))
>>> perf = Performance(prices)
>>> plots.lookback_returns(perf.lookback_returns(), ax=Figure().subplots()).get_ylabel()
'Ticker'
"""

from __future__ import annotations

from math import isfinite
from typing import TYPE_CHECKING

from ._style import _axes, _format_path, _heatmap

if TYPE_CHECKING:
    from datetime import date

    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt

    from finstack_quant.analytics import DatedSeries, LookbackReturns


def lookback_returns(result: LookbackReturns, *, ax: Axes | None = None) -> Axes:
    """Compare month, quarter, calendar year and fiscal year returns to date.

    Parameters
    ----------
    result : LookbackReturns
        Output of Performance.lookback_returns. The engine determines each
        ticker's holding bounds and the fiscal year start. FYTD follows YTD
        under calendar-year fiscal rules.
    ax : Axes or None
        Existing axes to draw on. Omit for a new figure.

    Returns:
    -------
    Axes
        Tickers in input order with decimal returns through the reference
        date. Empty windows are blank.

    Raises:
    ------
    ValueError
        No ticker has a finite observation in any window.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"A": [100, 103]}, index=pd.date_range("2025-02-01", periods=2))
    >>> result = Performance(prices).lookback_returns()
    >>> ax = plots.lookback_returns(result, ax=Figure().subplots())
    >>> [tick.get_text() for tick in ax.get_xticklabels()]
    ['MTD', 'QTD', 'YTD', 'FYTD']
    """
    values = list(zip(result.mtd.tolist(), result.qtd.tolist(), result.ytd.tolist(), result.fytd.tolist(), strict=True))
    limit = max((abs(float(v)) for row in values for v in row if isfinite(v)), default=None)
    if limit is None:
        raise ValueError("No finite lookback returns at this date")
    ax = _axes(ax, title=f"Returns through {result.ref_date}", xlabel="Window", ylabel="Ticker")
    return _heatmap(ax, values, ["MTD", "QTD", "YTD", "FYTD"], result.ticker_names, limit=limit, fmt=".2%")


def _rolling_path(
    dates: list[date],
    values: npt.NDArray[np.float64],
    *,
    ylabel: str,
    percent: bool,
    label: str | None,
    ax: Axes | None,
) -> Axes:
    import numpy as np

    if not np.isfinite(values).any():
        raise ValueError("No complete window with a finite estimate")
    title = ylabel if ylabel in {"Sharpe ratio", "Sortino ratio"} else ylabel.lower()
    ax = _axes(ax, title=f"Rolling {title}", xlabel="Window end", ylabel=ylabel)
    # Mark isolated finite windows even when both neighbours are undefined.
    marker = "." if len(dates) == 1 or not np.isfinite(values).all() else None
    ax.plot(np.asarray(dates, dtype="datetime64[D]"), values, marker=marker, label=label)
    return _format_path(ax, percent=percent)


def rolling_metric(series: DatedSeries, *, label: str | None = None, ax: Axes | None = None) -> Axes:
    """Plot rolling returns, annualized volatility, Sharpe or Sortino from completed windows.

    Parameters
    ----------
    series : DatedSeries
        A Performance.rolling_returns, rolling_volatility, rolling_sharpe or
        rolling_sortino result. The value column identifies its units.
    label : str or None
        Optional legend text, such as a ticker and observation count.
        Omit to leave the series unlabelled.
    ax : Axes or None
        Existing axes with compatible units. Omit for a new figure.

    Returns:
    -------
    Axes
        Right-labelled path. Returns and volatility use percentage ticks
        on decimal coordinates. Ratios retain their native scale. Undefined
        and infinite values interrupt the line.

    Raises:
    ------
    ValueError
        No window has a finite estimate.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"A": [100, 98, 102]}, index=pd.date_range("2025-01-01", periods=3))
    >>> series = Performance(prices, frequency="daily").rolling_volatility("A", 2)
    >>> plots.rolling_metric(series, label="A", ax=Figure().subplots()).get_ylabel()
    'Annualized volatility'
    """
    metric = series.value_column
    ylabel = {
        "return": "Compounded return",
        "volatility": "Annualized volatility",
        "sharpe": "Sharpe ratio",
        "sortino": "Sortino ratio",
    }[metric]
    return _rolling_path(
        series.dates, series.values, ylabel=ylabel, percent=metric in {"return", "volatility"}, label=label, ax=ax
    )
