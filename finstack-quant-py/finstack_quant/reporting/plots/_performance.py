"""Charts of ``Performance``: return paths, calendar returns, tail risk and benchmark comparisons.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> prices = pd.DataFrame({"Fund": [100, 96, 98]}, index=pd.date_range("2025-01-02", periods=3))
>>> perf = Performance(prices)
>>> top, bottom = Figure().subplots(2)
>>> perf.plot(ax=top) is top
True
>>> perf.plot.drawdown(ax=bottom) is bottom
True
"""

from __future__ import annotations

from collections.abc import Sequence
from math import isfinite, nan
from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._portfolio import _tail_histogram
from ._style import _INK, _MUTED, _axes, _format_path, _heatmap, _legend, _percent, _sign_colors

if TYPE_CHECKING:
    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt

    from finstack_quant.analytics import Performance


def _active_ticker(perf: Performance, ticker: str | int) -> tuple[int, str, npt.NDArray[np.datetime64]]:
    import numpy as np

    dates = perf.get_active_dates_for_ticker(ticker)
    if not dates:
        raise ValueError(f"No active return observations for ticker {ticker!r}")
    index = perf.get_ticker_index(ticker) if isinstance(ticker, str) else ticker
    return index, perf.get_ticker_names()[index], np.asarray(dates, dtype="datetime64[D]")


class PerformancePlots(_ObjectPlots):
    """Charts of a ``Performance``, reached as ``perf.plot``.

    ``perf.plot()`` compares cumulative returns. The other charts are methods,
    such as ``perf.plot.drawdown()``.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> prices = pd.DataFrame({"Fund": [100, 96, 98]}, index=pd.date_range("2025-01-02", periods=3))
    >>> perf = Performance(prices)
    >>> top, bottom = Figure().subplots(2)
    >>> perf.plot(ax=top).get_title()
    'Cumulative returns'
    >>> perf.plot.drawdown(ax=bottom).get_title()
    'Drawdown from peak'
    """

    __slots__ = ()
    _obj: Performance

    def __call__(self, *, tickers: Sequence[str | int] | None = None, ax: Axes | None = None) -> Axes:
        """Compare compounded returns at each ticker's observed return endpoints.

        Each series compounds from its own opening valuation, without padding an
        unobserved interval with zero returns.

        Parameters
        ----------
        tickers : sequence of str or int, optional
            Exact ticker names or zero-based indices in display order. Defaults to
            all tickers in their original column order.
        ax : matplotlib.axes.Axes, optional
            Existing axes to draw on. Omit to create a new figure.

        Returns:
        -------
        matplotlib.axes.Axes
            Compounded decimal returns with percentage labels and a ticker legend.

        Raises:
        ------
        ValueError
            The selection is empty, an index is outside the loaded columns or a
            selected ticker has no active observations.
        KeyError
            A ticker name is unknown.
        TypeError
            The selection is a bare string or a ticker has an unsupported type.
        RuntimeError
            The engine cannot represent the compounded path.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> import pandas as pd
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.analytics import Performance
        >>> data = pd.DataFrame(
        ...     {"A": [100, 98, 102], "B": [99, 101, 100]}, index=pd.date_range("2025-01-02", periods=3)
        ... )
        >>> ax = Performance(data).plot(tickers=["B", "A"], ax=Figure().subplots())
        >>> [line.get_label() for line in ax.lines]
        ['B', 'A']
        """
        perf = self._obj
        if isinstance(tickers, (str, bytes)):
            raise TypeError("Pass a sequence of ticker names or indices, such as ['Fund']")
        selected = perf.get_ticker_names() if tickers is None else tickers
        paths = [_active_ticker(perf, ticker) for ticker in selected]
        if not paths:
            raise ValueError("Select at least one ticker")
        returns = perf.cumulative_returns()
        ax = _axes(ax, title="Cumulative returns", xlabel="Period end", ylabel="Cumulative return")
        for i, (index, label, dates) in enumerate(paths):
            comparison = len(paths) == 2 and i == 1
            ax.plot(
                dates,
                returns[index],
                label=label,
                marker="o" if len(dates) == 1 else None,
                linestyle="--" if comparison else "-",
                linewidth=1.5 if comparison else 1.8,
            )
        return _format_path(ax)

    def drawdown(self, *, ticker: str | int = 0, ax: Axes | None = None) -> Axes:
        """Show the underwater curve relative to the active period's running wealth peak.

        Parameters
        ----------
        ticker : str or int, default 0
            Exact ticker name or zero-based column index. The first column is the default.
        ax : matplotlib.axes.Axes, optional
            Existing axes, including a previous drawdown plot for comparison.
            Omit to create a new figure.

        Returns:
        -------
        matplotlib.axes.Axes
            Signed decimal drawdown path shaded up to zero, with percentage labels.

        Raises:
        ------
        ValueError
            The ticker index is out of range or the selected series has no observations.
        KeyError
            The ticker name is unknown.
        TypeError
            The ticker is neither an integer index nor a name.
        RuntimeError
            The engine cannot represent a drawdown.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> import pandas as pd
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.analytics import Performance
        >>> prices = pd.DataFrame({"Fund": [100, 90, 110]}, index=pd.date_range("2025-01-02", periods=3))
        >>> ax = Performance(prices).plot.drawdown(ticker="Fund", ax=Figure().subplots())
        >>> ax.lines[0].get_ydata().tolist()
        [-0.1, 0.0]
        """
        perf = self._obj
        index, label, dates = _active_ticker(perf, ticker)
        depths = perf.get_drawdown_series()[index]
        ax = _axes(ax, title="Drawdown from peak", xlabel="Period end", ylabel="Drawdown")
        (line,) = ax.plot(dates, depths, label=label, marker="o" if len(dates) == 1 else None)
        ax.fill_between(dates, depths, 0, color=line.get_color(), alpha=0.18)
        return _format_path(ax)

    def monthly_returns(self, *, ticker: str | int = 0, ax: Axes | None = None) -> Axes:
        """Plot compounded calendar-month returns by year, leaving unobserved months blank.

        Partial months are kept, and observations are grouped by return end date.

        Parameters
        ----------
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
        >>> dates = pd.to_datetime(["2024-12-31", "2025-01-31", "2025-02-28"])
        >>> prices = pd.DataFrame({"A": [100, 103, 101]}, index=dates)
        >>> ax = Performance(prices).plot.monthly_returns(ticker="A", ax=Figure().subplots())
        >>> ax.images[0].get_array().shape
        (1, 12)
        """
        perf = self._obj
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

    def period_returns(self, *, frequency: str = "annual", ticker: str | int = 0, ax: Axes | None = None) -> Axes:
        """Compare signed returns across occupied calendar periods.

        Each bar is the engine's compounded return for the available observations,
        including partial periods.

        Parameters
        ----------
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
        >>> dates = pd.to_datetime(["2024-11-30", "2024-12-31", "2025-01-31"])
        >>> prices = pd.DataFrame({"A": [100, 90, 105]}, index=dates)
        >>> ax = Performance(prices).plot.period_returns(ax=Figure().subplots())
        >>> len(ax.patches)
        2
        """
        perf = self._obj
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
        ax.set_xticks(
            range(0, len(values), step), labels, rotation=0 if annual else 35, ha="center" if annual else "right"
        )
        _percent(ax)
        return ax

    def return_distribution(
        self, *, ticker: str | int = 0, confidence: float, bins: int = 30, ax: Axes | None = None
    ) -> Axes:
        """Plot observed returns with historical VaR and expected shortfall markers.

        The returns are the active simple returns in decimals. Both estimates use
        the original observation period and preserve the sign of the estimated
        return.

        Parameters
        ----------
        ticker : str or int, default 0
            Exact ticker name or zero-based column index. Defaults to the first column.
        confidence : float
            Decimal confidence strictly between 0.5 and 1. The engine uses a lower
            R-7 quantile for VaR and exact fractional empirical tail mass for ES.
        bins : int, default 30
            Positive number of equal-width histogram intervals. A constant sample
            is shown as one bar centred on the observed return.
        ax : matplotlib.axes.Axes, optional
            Existing axes to draw on. Omit to create a new figure.

        Returns:
        -------
        matplotlib.axes.Axes
            Observation counts by signed return with percentage tick labels.

        Raises:
        ------
        ValueError
            The confidence, bin count or ticker index is invalid, or no active
            observations or tail estimates are available.
        KeyError
            The ticker name is unknown.
        TypeError
            The ticker or confidence has an incompatible type.
        RuntimeError
            The engine cannot represent a requested tail estimate.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> import pandas as pd
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.analytics import Performance
        >>> prices = pd.DataFrame({"Fund": [100, 90, 110]}, index=pd.date_range("2025-01-02", periods=3))
        >>> ax = Performance(prices).plot.return_distribution(confidence=0.95, bins=5, ax=Figure().subplots())
        >>> len(ax.patches)
        5
        """
        perf = self._obj
        if not isinstance(bins, int) or isinstance(bins, bool) or bins < 1:
            raise ValueError("bins must be a positive integer")
        returns = perf.get_returns_for_ticker(ticker)
        if not returns:
            raise ValueError(f"No active return observations for ticker {ticker!r}")
        label = ticker if isinstance(ticker, str) else perf.get_ticker_names()[ticker]
        var = perf.value_at_risk(confidence)[label]
        es = perf.expected_shortfall(confidence)[label]
        if var is None or es is None:
            raise ValueError(f"Missing historical tail estimates for {label!r}")
        ax = _axes(
            ax,
            title=f"{label} · Historical tail risk at {confidence:.2%}",
            xlabel="Return per observation",
            ylabel="Observations",
        )
        return _tail_histogram(ax, returns, bins, var, es, percent=True)

    def risk_return(self, *, ax: Axes | None = None) -> Axes:
        """Compare annualized sample volatility with compound annual growth by ticker.

        The histories need a declared frequency. Each point uses the ticker's own
        active span. Restrict the sample first for like-for-like comparisons
        across different inception dates.

        Parameters
        ----------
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
        >>> prices = pd.DataFrame({"A": [100, 99, 101]}, index=pd.date_range("2025-01-01", periods=3))
        >>> perf = Performance(prices, frequency="daily")
        >>> perf.plot.risk_return(ax=Figure().subplots()).get_ylabel()
        'CAGR'
        """
        perf = self._obj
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

    def relative_performance(
        self, *, ticker: str | int, metric: Literal["wealth", "drawdown"] = "wealth", ax: Axes | None = None
    ) -> Axes:
        """Inspect compounded relative wealth or the drawdown gap against a benchmark.

        The histories need an explicit benchmark. The engine rebases both paths to
        their shared opening and uses exactly paired return dates.

        Parameters
        ----------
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
        >>> prices = pd.DataFrame(
        ...     {"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3)
        ... )
        >>> perf = Performance(prices, benchmark_ticker="B")
        >>> ax = perf.plot.relative_performance(ticker="A", metric="drawdown", ax=Figure().subplots())
        >>> ax.get_legend_handles_labels()[1]
        ['A vs B']
        """
        import numpy as np

        perf = self._obj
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

    def capture_ratios(self, *, ax: Axes | None = None) -> Axes:
        """Compare upside and downside capture across funds against a common benchmark.

        The histories need an explicit frequency and benchmark. Each fund uses its
        own paired dates. The engine compares annualized geometric returns
        separately on benchmark-positive and benchmark-negative dates.

        Parameters
        ----------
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
        >>> prices = pd.DataFrame(
        ...     {"A": [100, 97, 102], "B": [100, 95, 101]}, index=pd.date_range("2025-01-01", periods=3)
        ... )
        >>> perf = Performance(prices, benchmark_ticker="B", frequency="monthly")
        >>> len(perf.plot.capture_ratios(ax=Figure().subplots()).patches)
        2
        """
        perf = self._obj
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
