"""Plot return paths, dependence and tail risk directly from engine results.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> from finstack_quant.reporting import plots
>>> prices = pd.DataFrame({"Fund": [100, 96, 98]}, index=pd.date_range("2025-01-02", periods=3))
>>> axes = Figure().subplots(2)
>>> _ = plots.cumulative_returns(Performance(prices), ax=axes[0])
>>> _ = plots.drawdown(Performance(prices), ax=axes[1])
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from math import isfinite
from typing import TYPE_CHECKING, Literal

from ._style import _ADVERSE, _INK, _MUTED, _amount, _axes, _format_path, _heatmap, _legend, _money_axis, _scale

if TYPE_CHECKING:
    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt

    from finstack_quant.analytics import CorrelationResult, Performance
    from finstack_quant.models.correlation import PortfolioLossResult
    from finstack_quant.models.factor.risk import PositionRiskDecomposition, StressAttribution
    from finstack_quant.models.liquidity import ImpactEstimate
    from finstack_quant.valuations import VarResult


def _active_ticker(perf: Performance, ticker: str | int) -> tuple[int, str, npt.NDArray[np.datetime64]]:
    import numpy as np

    dates = perf.get_active_dates_for_ticker(ticker)
    if not dates:
        raise ValueError(f"No active return observations for ticker {ticker!r}")
    index = perf.get_ticker_index(ticker) if isinstance(ticker, str) else ticker
    return index, perf.get_ticker_names()[index], np.asarray(dates, dtype="datetime64[D]")


def cumulative_returns(
    perf: Performance, *, tickers: Sequence[str | int] | None = None, ax: Axes | None = None
) -> Axes:
    """Compare compounded returns at each ticker's observed return endpoints.

    Parameters
    ----------
    perf : Performance
        Active investment histories. Each series compounds from its own opening
        valuation, without padding an unobserved interval with zero returns.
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
    >>> from finstack_quant.reporting import plots
    >>> data = pd.DataFrame({"A": [100, 98, 102], "B": [99, 101, 100]}, index=pd.date_range("2025-01-02", periods=3))
    >>> ax = plots.cumulative_returns(Performance(data), tickers=["B", "A"], ax=Figure().subplots())
    >>> [line.get_label() for line in ax.lines]
    ['B', 'A']
    """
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


def drawdown(perf: Performance, *, ticker: str | int = 0, ax: Axes | None = None) -> Axes:
    """Show the underwater curve relative to the active period's running wealth peak.

    Parameters
    ----------
    perf : Performance
        Engine with an active selection of observed returns.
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
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"Fund": [100, 90, 110]}, index=pd.date_range("2025-01-02", periods=3))
    >>> ax = plots.drawdown(Performance(prices), ticker="Fund", ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist()
    [-0.1, 0.0]
    """
    index, label, dates = _active_ticker(perf, ticker)
    depths = perf.get_drawdown_series()[index]
    ax = _axes(ax, title="Drawdown from peak", xlabel="Period end", ylabel="Drawdown")
    (line,) = ax.plot(dates, depths, label=label, marker="o" if len(dates) == 1 else None)
    ax.fill_between(dates, depths, 0, color=line.get_color(), alpha=0.18)
    return _format_path(ax)


def return_distribution(
    perf: Performance,
    *,
    ticker: str | int = 0,
    confidence: float,
    bins: int = 30,
    ax: Axes | None = None,
) -> Axes:
    """Plot observed returns with historical VaR and expected shortfall markers.

    Parameters
    ----------
    perf : Performance
        Active simple returns in decimals. Both estimates use the original
        observation period and preserve the sign of the estimated return.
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
    >>> from finstack_quant.reporting import plots
    >>> prices = pd.DataFrame({"Fund": [100, 90, 110]}, index=pd.date_range("2025-01-02", periods=3))
    >>> ax = plots.return_distribution(Performance(prices), confidence=0.95, bins=5, ax=Figure().subplots())
    >>> len(ax.patches)
    5
    """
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


def pnl_distribution(result: VarResult, *, currency: str, bins: int = 30, ax: Axes | None = None) -> Axes:
    """Show signed scenario P&L with the portfolio VaR and expected shortfall.

    Parameters
    ----------
    result : VarResult
        Historical scenario distribution from valuations.calculate_var.
        The confidence level and both signed thresholds come from that result.
    currency : str
        Reporting currency code for the P&L amounts. The result omits this
        label. No FX conversion or sign reversal is performed.
    bins : int
        Positive histogram bin count. Defaults to 30, or a single bar if
        every scenario gives identical P&L.
    ax : Axes or None
        Existing axes or None to create a new figure.

    Returns:
    -------
    Axes
        Scenario counts by P&L in whole currency units, with a single marker
        if the two engine thresholds coincide.

    Raises:
    ------
    ValueError
        If bins is invalid or the scenario distribution or currency label is empty.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations import VarResult
    >>> risk = VarResult.from_json(
    ...     '{"var": -8.0, "expected_shortfall": -12.0, "pnl_distribution": [-12.0, 4.0],'
    ...     ' "num_scenarios": 2, "confidence_level": 0.75, "tail_mass": 0.5}'
    ... )
    >>> plots.pnl_distribution(risk, currency="USD", ax=Figure().subplots()).get_xlabel()
    'P&L (USD)'
    """
    if type(bins) is not int or bins < 1:
        raise ValueError("bins must be a positive integer")
    values = result.pnl_distribution
    if not values or not currency.strip() or result.var is None or result.expected_shortfall is None:
        raise ValueError("Supply a nonempty scenario distribution and currency label.")
    factor, suffix = _scale(values)
    ax = _axes(
        ax,
        title=f"Scenario risk at {result.confidence_level:.2%}",
        xlabel=f"P&L ({currency}{suffix})",
        ylabel="Scenarios",
    )
    _money_axis(ax, factor, axis="x")
    return _tail_histogram(ax, values, bins, result.var, result.expected_shortfall, percent=False)


def _tail_histogram(ax: Axes, values: Sequence[float], bins: int, var: float, es: float, *, percent: bool) -> Axes:
    from matplotlib.ticker import MaxNLocator, PercentFormatter

    if min(values) == max(values):
        ax.bar(values[0], len(values), width=0.0002 if percent else 1.0, alpha=0.72)
    else:
        ax.hist(values, bins=bins, rwidth=0.96, alpha=0.72)
    fmt = ".2%" if percent else ",.2f"
    if var == es:
        ax.axvline(var, color=_ADVERSE, linestyle="--", label=f"VaR = ES {var:{fmt}}")
    else:
        ax.axvline(var, color=_INK, linestyle="--", label=f"VaR {var:{fmt}}")
        ax.axvline(es, color=_ADVERSE, label=f"ES {es:{fmt}}")
    if percent:
        ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
    ax.yaxis.set_major_locator(MaxNLocator(integer=True))
    _legend(ax)
    return ax


def portfolio_loss(
    result: PortfolioLossResult,
    *,
    kind: Literal["histogram", "exceedance"] = "histogram",
    notional: float | None = None,
    currency: str | None = None,
    attachments: Sequence[float] = (),
    bins: int | Sequence[float] = 30,
    label: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Show a simulated credit portfolio's loss distribution with the engine's VaR and expected shortfall.

    Parameters
    ----------
    result : PortfolioLossResult
        Output of simulate_portfolio_loss. Losses are nonnegative amounts per
        simulated path; VaR and ES come from the result at its confidence.
    kind : str
        "histogram" (default) counts paths in loss bins.
        "exceedance" draws the share of paths that lose more than each level,
        the tail view for comparing copulas or correlations on one panel.
    notional : float or None
        Positive pool notional in the loss currency. When supplied, ticks read
        as a percentage of it; the plotted losses stay in currency units.
        Omit to read losses as amounts.
    currency : str or None
        Currency code for the amount axis label, such as "USD". The result
        carries no currency. Ignored when notional is supplied.
    attachments : sequence of float
        Tranche attachment or detachment points as decimal fractions of
        notional, such as [0.03, 0.15]. Drawn as dotted reference lines.
        Requires notional.
    bins : int or sequence of float
        Histogram bins: a positive count of equal-width bins over this
        result's range (default 30), or bin edges in loss currency units.
        Give the same edges to overlays so their counts compare.
    label : str or None
        Legend name for this distribution, used to tell overlays apart.
    ax : Axes or None
        Existing axes. Omit for a new figure. Overlay results from the same
        pool on one axes to compare them.

    Returns:
    -------
    Axes
        Path counts or exceedance shares on a log scale, so the tail stays
        visible, with vertical VaR and ES markers labelled at the result's
        confidence. The exceedance legend sits to the right of the panel,
        clear of the curves. Amount ticks carry thousands separators and read in
        millions or billions from one million, as the axis label states.

    Raises:
    ------
    ValueError
        If the result has no losses, kind is unknown, notional is not
        positive, or attachments are given without a notional or outside [0, 1].
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.correlation import PortfolioLossResult
    >>> from finstack_quant.reporting import plots
    >>> result = PortfolioLossResult.from_losses([0.0, 0.0, 60.0, 60.0, 120.0], 0.8)
    >>> ax = plots.portfolio_loss(result, notional=200.0, attachments=[0.3], ax=Figure().subplots())
    >>> ax.get_xlabel(), ax.get_yscale()
    ('Pool loss (% of notional)', 'log')
    >>> ax = plots.portfolio_loss(result, kind="exceedance", currency="USD", ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Loss (USD)'
    """
    from matplotlib.ticker import PercentFormatter

    losses = result.losses
    if not losses:
        raise ValueError("The result contains no simulated losses.")
    if kind not in ("histogram", "exceedance"):
        raise ValueError("Choose histogram or exceedance.")
    if notional is not None and not notional > 0:
        raise ValueError("notional must be positive.")
    if attachments and (notional is None or any(not 0 <= point <= 1 for point in attachments)):
        raise ValueError("attachments need a notional and must be decimal fractions in [0, 1].")
    if notional is not None:
        xlabel, factor = "Pool loss (% of notional)", 1.0
    else:
        factor, suffix = _scale(losses)
        unit = f"{currency}{suffix}" if currency else suffix.strip()
        xlabel = f"Loss ({unit})" if unit else "Loss"
    ylabel = "Paths" if kind == "histogram" else "Share of paths losing more"
    ax = _axes(ax, title="Portfolio loss", xlabel=xlabel, ylabel=ylabel, grid="y")
    if notional is not None:
        ax.xaxis.set_major_formatter(PercentFormatter(xmax=notional))
    else:
        _money_axis(ax, factor, axis="x")
    if kind == "histogram":
        ax.hist(losses, bins=bins, histtype="stepfilled", alpha=0.45, label=label)
        color = ax.patches[-1].get_facecolor()[:3]
    else:
        color = ax.ecdf(losses, complementary=True, label=label).get_color()
    ax.set_yscale("log")
    prefix = f"{label} · " if label else ""
    ax.axvline(
        result.var, color=color, linestyle="--", linewidth=1.2, label=f"{prefix}VaR {result.confidence * 100:g}%"
    )
    ax.axvline(result.expected_shortfall, color=color, linestyle="-.", linewidth=1.2, label=f"{prefix}ES")
    if notional is not None:
        for point in attachments:
            ax.axvline(point * notional, color=_MUTED, linestyle=":", linewidth=1)
    _legend(ax)
    if kind == "exceedance" and (legend := ax.get_legend()) is not None:
        # Exceedance curves fill the panel from the top left, so the legend sits beside it.
        legend.set_loc("upper left")
        legend.set_bbox_to_anchor((1.02, 1.0))
    return ax


def execution_cost(
    estimates: Mapping[float, ImpactEstimate], *, currency: str | None = None, ax: Axes | None = None
) -> Axes:
    """Trade off expected market-impact cost against timing risk across liquidation horizons.

    Parameters
    ----------
    estimates : mapping of float to ImpactEstimate
        Liquidation horizon in trading days mapped to the model's estimate for
        that horizon, for example AlmgrenChrissModel.estimate_cost of the same
        order at each horizon. Each line plots the engine's amounts as given.
    currency : str or None
        Currency code of the traded instrument for the axis label, such as
        "USD". The estimates carry no currency.
    ax : Axes or None
        Existing axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Expected total cost, its permanent part and the one-sigma execution
        risk against the horizon. Amounts from one million read in millions or
        billions, as the axis label states.

    Raises:
    ------
    ValueError
        If there are no estimates or a horizon is not finite and positive.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
    >>> from finstack_quant.reporting import plots
    >>> model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
    >>> plans = {days: model.estimate_cost(TradeParams(10_000.0, days, 0.02, 100.0)) for days in (1, 5)}
    >>> ax = plots.execution_cost(plans, currency="USD", ax=Figure().subplots())
    >>> [line.get_label() for line in ax.lines], ax.get_ylabel()
    (['Expected cost', 'Permanent impact', 'Execution risk (1 sd)'], 'Cost (USD)')
    """
    if not estimates or any(not (isfinite(days) and days > 0) for days in estimates):
        raise ValueError("Map finite positive horizons in days to impact estimates.")
    days = sorted(estimates)
    rows = [estimates[d] for d in days]
    series = {
        "Expected cost": [r.total_cost for r in rows],
        "Permanent impact": [r.permanent_impact for r in rows],
        "Execution risk (1 sd)": [r.execution_risk for r in rows],
    }
    factor, suffix = _scale(v for values in series.values() for v in values)
    unit = f"{currency}{suffix}" if currency else suffix.strip()
    ax = _axes(ax, title="Execution cost and risk", xlabel="Days to trade", ylabel=f"Cost ({unit})" if unit else "Cost")
    _money_axis(ax, factor)
    for (name, values), style in zip(series.items(), ("o-", "o:", "s--"), strict=True):
        ax.plot(days, values, style, label=name)
    _legend(ax)
    return ax


def correlation_heatmap(result: CorrelationResult, *, ax: Axes | None = None) -> Axes:
    """Display the common-sample Pearson correlation matrix and its observed span.

    Parameters
    ----------
    result : CorrelationResult
        Output of ``Performance.correlation_matrix()``. Both axes preserve its
        ticker order and every cell uses the same observations.
    ax : matplotlib.axes.Axes, optional
        Existing axes to draw on. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Ticker matrix with diverging colors fixed at −1, 0 and +1.

    Raises:
    ------
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> from finstack_quant.reporting import plots
    >>> data = pd.DataFrame({"A": [100, 98, 102], "B": [99, 101, 100]}, index=pd.date_range("2025-01-02", periods=3))
    >>> ax = plots.correlation_heatmap(Performance(data).correlation_matrix(), ax=Figure().subplots())
    >>> ax.images[0].get_clim()
    (-1.0, 1.0)
    """
    ax = _axes(
        ax,
        title=f"Pearson correlation · {result.n_obs} shared observations",
        xlabel=f"{result.start_date} to {result.end_date}",
        ylabel="",
    )
    labels = result.tickers
    return _heatmap(ax, result.matrix, labels, labels, limit=1.0)


def risk_contributions(decomposition: PositionRiskDecomposition, *, unit: str = "P&L", ax: Axes | None = None) -> Axes:
    """Compare signed component VaR and expected shortfall by position.

    Parameters
    ----------
    decomposition : PositionRiskDecomposition
        The ``decomposition`` of a position risk report. Losses are negative.
        Positions are ordered by ascending component VaR. Available ES rows
        are matched by position identifier.
    unit : str, default "P&L"
        Label for the native P&L scale, for example "USD" or "USD millions".
        No currency conversion or rescaling is applied.
    ax : matplotlib.axes.Axes, optional
        Existing axes to draw on. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Horizontal bars with the portfolio estimates in the legend.

    Raises:
    ------
    ValueError
        The decomposition contains no positions.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.factor.risk import PositionRiskRequest, PositionRiskSource, position_risk_report
    >>> from finstack_quant.reporting import plots
    >>> request = PositionRiskRequest(["Fund"], PositionRiskSource.parametric([100.0], [[0.04]]), confidence=0.95)
    >>> ax = plots.risk_contributions(position_risk_report(request).decomposition, unit="USD", ax=Figure().subplots())
    >>> len(ax.containers)
    2
    """
    rows = sorted(decomposition.var_contributions, key=lambda row: row.component_var)
    if not rows:
        raise ValueError("Risk decomposition has no positions")
    es = {row.position_id: row.component_es for row in decomposition.es_contributions}
    ax = _axes(
        ax,
        title=f"Risk contributions · {decomposition.method} · {decomposition.confidence:.2%}",
        xlabel=f"{unit} (losses negative)",
        ylabel="Position",
        grid="x",
    )
    labels = [row.position_id for row in rows]
    offset = 0.19 if es else 0.0
    ax.barh(
        [i - offset for i in range(len(rows))],
        [row.component_var for row in rows],
        height=0.36 if es else 0.66,
        label=f"VaR · portfolio {_amount(decomposition.portfolio_var)}",
    )
    if es:
        ax.barh(
            [i + offset for i, name in enumerate(labels) if name in es],
            [es[name] for name in labels if name in es],
            height=0.36,
            label=f"ES · portfolio {_amount(decomposition.portfolio_es)}",
        )
    ax.set_yticks(range(len(rows)), labels)
    ax.yaxis.set_inverted(True)
    ax.axvline(0, color=_MUTED, linewidth=0.8)
    _legend(ax)
    return ax


def stress_heatmap(stress: StressAttribution, *, unit: str = "P&L", ax: Axes | None = None) -> Axes:
    """Locate losses and hedges within the portfolio's historical tail scenarios.

    Parameters
    ----------
    stress : StressAttribution
        Engine-selected tail scenarios in reported order. Cells show unweighted
        signed position P&L. Each row reads the tail scenario's ``scenario_id``
        (such as its date, when the historical source carried ``scenario_ids``)
        or else its original zero-based index, with the engine's weight in
        observation equivalents, including ties.
    unit : str, default "P&L"
        Native units to label the signed cells, for example "USD". Values are
        displayed without conversion.
    ax : matplotlib.axes.Axes, optional
        Existing axes to draw on. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Scenario-by-position matrix with a symmetric scale around zero.

    Raises:
    ------
    ValueError
        There are no positions or no tail scenarios.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.factor.risk import build_stress_attribution
    >>> from finstack_quant.reporting import plots
    >>> stress = build_stress_attribution(["A"], [[-5.0, -4.0] + [1.0] * 6], confidence=0.75)
    >>> ax = plots.stress_heatmap(stress, unit="USD", ax=Figure().subplots())
    >>> ax.images[0].get_array().shape
    (2, 1)
    """
    scenarios = stress.tail_scenarios
    positions = stress.position_ids
    if not scenarios or not positions:
        raise ValueError("Stress attribution requires positions and tail scenarios")
    values = [row.position_pnls for row in scenarios]
    rows = [
        f"{row.scenario_index if row.scenario_id is None else row.scenario_id}  ({row.weight:.3g})" for row in scenarios
    ]
    limit = max(abs(v) for row in values for v in row)
    ax = _axes(
        ax,
        title=f"Tail scenarios · {unit} · portfolio threshold {_amount(stress.var_threshold)}",
        xlabel="Position",
        ylabel="Scenario (weight)",
    )
    return _heatmap(ax, values, positions, rows, limit=limit, fmt=".3g")
