"""Calendar, rolling and cross-sectional views of realized investment performance.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> from finstack_quant.reporting import plots
>>> prices = pd.DataFrame({"Fund": [100, 99, 102]}, index=pd.date_range("2025-01-01", periods=3))
>>> perf = Performance(prices)
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.monthly_returns(perf, ax=left)
>>> _ = plots.period_returns(perf, frequency="annual", ax=right)
"""

from __future__ import annotations

from math import isfinite, nan
from typing import TYPE_CHECKING

from ._portfolio import _active_ticker
from ._style import _INK, _MUTED, _axes, _format_path, _heatmap, _percent, _sign_colors

if TYPE_CHECKING:
    from datetime import date

    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt

    from finstack_quant.analytics import DatedSeries, LookbackReturns, Performance


def monthly_returns(perf: Performance, *, ticker: str | int = 0, ax: Axes | None = None) -> Axes:
    """Plot compounded calendar-month returns by year, leaving unobserved months blank.

    Parameters
    ----------
    perf : Performance
        Active return histories. The engine retains partial months and groups
        observations by return end date.
    ticker : str or int
        Exact ticker name or zero-based column index. Defaults to the first column.
    ax : Axes or None
        Existing axes to draw on. Omit for a new figure.

    Returns:
    -------
    Axes
        A signed heatmap in decimal returns. Rows cover the years with data.
        Small matrices include percentage labels.

    Raises:
    ------
    ValueError
        The index is out of bounds or the ticker has no active observations.
    KeyError
        The ticker name is unknown.
    RuntimeError
        The engine cannot represent a compounded return.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> dates = pd.to_datetime(["2024-12-31", "2025-01-31", "2025-02-28"])
    >>> prices = pd.DataFrame({"A": [100, 103, 101]}, index=dates)
    >>> ax = plots.monthly_returns(Performance(prices), ticker="A", ax=Figure().subplots())
    >>> ax.images[0].get_array().shape
    (1, 12)
    """
    index, name, _ = _active_ticker(perf, ticker)
    months = perf.periodic_returns("monthly")[index]
    by_year: dict[int, list[float]] = {}
    for end, value in months:
        by_year.setdefault(end.year, [nan] * 12)[end.month - 1] = value
    ax = _axes(ax, title=f"Monthly returns · {name}", xlabel="Calendar month", ylabel="Year")
    return _heatmap(
        ax,
        list(by_year.values()),
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
        [str(year) for year in by_year],
        limit=max(abs(value) for _, value in months),
        fmt=".1%",
    )


def period_returns(
    perf: Performance, *, frequency: str = "annual", ticker: str | int = 0, ax: Axes | None = None
) -> Axes:
    """Compare signed returns across occupied calendar periods.

    Parameters
    ----------
    perf : Performance
        Active return histories. Each bar uses the engine's compounded return
        for the available observations, including partial periods.
    frequency : str
        Calendar grouping. Choose "daily", "weekly", "monthly", "quarterly",
        "semi_annual" or "annual" (default).
    ticker : str or int
        Exact ticker name or zero-based column index. Defaults to the first column.
    ax : Axes or None
        Existing axes to draw on. Omit for a new figure.

    Returns:
    -------
    Axes
        One bar per observed period, labelled by year for annual results and
        by last observed date otherwise. Bar heights are decimal returns.

    Raises:
    ------
    ValueError
        The frequency or ticker index is invalid or there are no observations.
    KeyError
        The ticker name is unknown.
    RuntimeError
        The engine cannot represent a compounded return.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> dates = pd.to_datetime(["2024-11-30", "2024-12-31", "2025-01-31"])
    >>> prices = pd.DataFrame({"A": [100, 90, 105]}, index=dates)
    >>> ax = plots.period_returns(Performance(prices), ax=Figure().subplots())
    >>> len(ax.patches)
    2
    """
    index, name, _ = _active_ticker(perf, ticker)
    buckets = perf.periodic_returns(frequency)[index]
    annual = frequency == "annual"
    ax = _axes(
        ax,
        title=f"{frequency.replace('_', '-').capitalize()} returns · {name}",
        xlabel="Year" if annual else "Last observation",
        ylabel="Return",
    )
    values = [v for _, v in buckets]
    ax.bar(range(len(values)), values, color=_sign_colors(values, losses=True))
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    step = max(1, (len(values) + 9) // 10)
    labels = [str(end.year) if annual else end.isoformat() for end, _ in buckets[::step]]
    ax.set_xticks(range(0, len(values), step), labels, rotation=0 if annual else 35, ha="center" if annual else "right")
    _percent(ax)
    return ax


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


def risk_return(perf: Performance, *, ax: Axes | None = None) -> Axes:
    """Compare annualized sample volatility with compound annual growth by ticker.

    Parameters
    ----------
    perf : Performance
        Investment histories with a declared frequency. Each point uses the
        ticker's own active span. Restrict the sample first for like-for-like
        comparisons across different inception dates.
    ax : Axes or None
        Existing axes to draw on. Omit for a new figure.

    Returns:
    -------
    Axes
        Annualized volatility against Actual/365 Fixed CAGR, both in decimal
        coordinates shown as percentages. Only finite pairs appear.

    Raises:
    ------
    ValueError
        The frequency is missing or no ticker has two finite coordinates.
    RuntimeError
        The engine cannot represent a risk or growth estimate.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"A": [100, 99, 101]}, index=pd.date_range("2025-01-01", periods=3))
    >>> perf = Performance(prices, frequency="daily")
    >>> plots.risk_return(perf, ax=Figure().subplots()).get_ylabel()
    'CAGR'
    """
    points = [
        (name, vol, growth)
        for name, vol, growth in zip(
            perf.get_ticker_names(), perf.volatility(True).to_list(), perf.cagr().to_list(), strict=True
        )
        if vol is not None and growth is not None and isfinite(vol) and isfinite(growth)
    ]
    if not points:
        raise ValueError("No ticker has finite annualized volatility and CAGR")
    ax = _axes(ax, title="Risk and return", xlabel="Annualized volatility", ylabel="CAGR")
    from matplotlib.ticker import PercentFormatter

    ax.scatter([v for _, v, _ in points], [g for _, _, g in points])
    for name, vol, growth in points:
        ax.annotate(name, (vol, growth), xytext=(5, 5), textcoords="offset points", fontsize=9, color=_INK)
    ax.margins(x=0.25, y=0.18)
    ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
    _percent(ax)
    return ax
