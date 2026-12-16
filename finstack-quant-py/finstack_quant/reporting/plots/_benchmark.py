"""Paired benchmark paths, conditional capture and fitted exposures.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> from finstack_quant.reporting import plots
>>> prices = pd.DataFrame({"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3))
>>> perf = Performance(prices, benchmark_ticker="B", frequency="daily")
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.relative_performance(perf, ticker="A", ax=left)
>>> _ = plots.rolling_greeks(perf.rolling_greeks("A", 2, 0.0), ax=right)
"""

from __future__ import annotations

from collections.abc import Sequence
from math import isfinite
from typing import TYPE_CHECKING, Literal

from ._analytics import _rolling_path
from ._style import _INK, _MUTED, _axes, _format_path, _legend, _sign_colors

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.analytics import MultiFactorResult, Performance, RollingGreeks


def relative_performance(
    perf: Performance, *, ticker: str | int, metric: Literal["wealth", "drawdown"] = "wealth", ax: Axes | None = None
) -> Axes:
    """Inspect compounded relative wealth or the drawdown gap against a benchmark.

    Parameters
    ----------
    perf : Performance
        Active histories with an explicit benchmark. The engine rebases both
        paths to their shared opening and uses exactly paired return dates.
    ticker : str or int
        Portfolio to compare, identified by exact ticker name or zero-based index.
    metric : str
        "wealth" (default) selects fund wealth divided by benchmark wealth
        minus one. "drawdown" selects the fund's signed drawdown minus the
        benchmark's signed drawdown. A positive gap means a shallower loss.
    ax : Axes or None
        Existing axes with the same metric. Omit for a new figure.

    Returns:
    -------
    Axes
        Relative path on paired dates with a zero guide and decimal coordinates
        formatted as percentages. Undefined values interrupt the line.

    Raises:
    ------
    ValueError
        The metric or index is invalid, the benchmark is absent or there are
        no finite paired estimates.
    KeyError
        The ticker name is unknown.
    RuntimeError
        The engine cannot represent a paired path.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3))
    >>> perf = Performance(prices, benchmark_ticker="B")
    >>> ax = plots.relative_performance(perf, ticker="A", metric="drawdown", ax=Figure().subplots())
    >>> ax.get_legend_handles_labels()[1]
    ['A vs B']
    """
    import numpy as np

    benchmark = perf.get_benchmark_idx()
    if benchmark is None:
        raise ValueError("Select a benchmark before comparing performance")
    dates = perf.get_paired_dates(ticker)
    index = perf.get_ticker_index(ticker) if isinstance(ticker, str) else ticker
    if metric == "wealth":
        values = perf.cumulative_returns_outperformance()[index]
        title, ylabel = "Relative wealth", "Relative return"
    elif metric == "drawdown":
        values = perf.drawdown_difference()[index]
        title, ylabel = "Drawdown difference", "Fund less benchmark"
    else:
        raise ValueError("Choose wealth or drawdown")
    if not any(isfinite(v) for v in values):
        raise ValueError("There are no finite paired estimates")
    names = perf.get_ticker_names()
    ax = _axes(ax, title=title, xlabel="Paired period end", ylabel=ylabel)
    ax.plot(
        np.asarray(dates, dtype="datetime64[D]"),
        values,
        label=f"{names[index]} vs {names[benchmark]}",
        marker="o" if len(dates) == 1 or not all(isfinite(v) for v in values) else None,
    )
    ax.axhline(0, linewidth=0.8, color=_MUTED)
    return _format_path(ax)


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


def capture_ratios(perf: Performance, *, ax: Axes | None = None) -> Axes:
    """Compare upside and downside capture across funds against a common benchmark.

    Parameters
    ----------
    perf : Performance
        Active histories with an explicit frequency and benchmark. Each
        fund uses its own paired dates. The engine compares annualized
        geometric returns separately on benchmark-positive and benchmark-negative dates.
    ax : Axes or None
        Existing axes to draw on. Omit for a new figure.

    Returns:
    -------
    Axes
        Grouped bars for non-benchmark tickers. A ratio of one indicates full
        capture. An unavailable regime is marked N/A instead of plotted as zero.

    Raises:
    ------
    ValueError
        The frequency or benchmark is absent or no fund has a finite estimate.
    RuntimeError
        The engine cannot represent a capture ratio.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3))
    >>> perf = Performance(prices, benchmark_ticker="B", frequency="monthly")
    >>> len(plots.capture_ratios(perf, ax=Figure().subplots()).patches)
    2
    """
    benchmark = perf.get_benchmark_idx()
    if benchmark is None:
        raise ValueError("Select a benchmark before comparing capture")
    names = perf.get_ticker_names()
    funds = [i for i in range(len(names)) if i != benchmark]
    up, down = perf.up_capture().to_list(), perf.down_capture().to_list()
    if not any(v is not None and isfinite(v) for i in funds for v in (up[i], down[i])):
        raise ValueError("No fund has a finite capture estimate")
    ax = _axes(ax, title=f"Market capture · {names[benchmark]}", xlabel="Capture ratio", ylabel="Fund", grid="x")
    for offset, values, label in [(-0.2, up, "Up"), (0.2, down, "Down")]:
        bars = []
        for j, index in enumerate(funds):
            value = values[index]
            if value is None or not isfinite(value):
                ax.update_datalim([(0, j + offset)])
                ax.text(0, j + offset, f"{label} N/A", va="center", fontsize=8, color=_INK)
            else:
                bars.append((j + offset, value))
        if bars:
            ax.barh([y for y, _ in bars], [v for _, v in bars], height=0.36, label=label)
    ax.set_yticks(range(len(funds)), [names[i] for i in funds])
    ax.yaxis.set_inverted(True)
    ax.margins(y=0.12)
    ax.axvline(1.0, color=_MUTED, linestyle="--", linewidth=0.9)
    _legend(ax)
    return ax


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
