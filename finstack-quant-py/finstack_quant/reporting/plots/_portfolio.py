"""Plot dependence, tail risk and risk contributions directly from engine results.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.analytics import Performance
>>> data = pd.DataFrame({"A": [100, 98, 102], "B": [99, 101, 100]}, index=pd.date_range("2025-01-02", periods=3))
>>> ax = Performance(data).correlation_matrix().plot(ax=Figure().subplots())
>>> ax.images[0].get_clim()
(-1.0, 1.0)
"""

from __future__ import annotations

from collections.abc import Sequence
from math import isfinite
from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _ADVERSE, _INK, _MUTED, _amount, _axes, _heatmap, _legend, _money_axis, _scale

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.analytics import CorrelationResult
    from finstack_quant.models.correlation import PortfolioLossResult
    from finstack_quant.models.factor.risk import PositionRiskDecomposition, StressAttribution
    from finstack_quant.reporting import ExecutionCost
    from finstack_quant.valuations import VarResult


class VarResultPlots(_ObjectPlots):
    """Charts of a ``VarResult``, reached as ``risk.plot``.

    ``risk.plot(currency=...)`` shows the scenario P&L with VaR and expected
    shortfall.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.valuations import VarResult
    >>> risk = VarResult.from_json(
    ...     '{"var": -8.0, "expected_shortfall": -12.0, "pnl_distribution": [-12.0, 4.0],'
    ...     ' "num_scenarios": 2, "confidence_level": 0.75, "tail_mass": 0.5}'
    ... )
    >>> risk.plot(currency="USD", ax=Figure().subplots()).get_xlabel()
    'P&L (USD)'
    """

    __slots__ = ()
    _obj: VarResult

    def __call__(self, *, currency: str, bins: int = 30, ax: Axes | None = None) -> Axes:
        """Show signed scenario P&L with the portfolio VaR and expected shortfall.

        The confidence level and both signed thresholds come from the result of
        ``calculate_var``.

        Parameters
        ----------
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
        """
        result = self._obj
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


class PortfolioLossResultPlots(_ObjectPlots):
    """Charts of a ``PortfolioLossResult``, reached as ``result.plot``.

    ``result.plot()`` counts paths by loss, and ``result.plot(kind="exceedance")``
    shows the share of paths that lose more than each level.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.correlation import PortfolioLossResult
    >>> result = PortfolioLossResult.from_losses([0.0, 0.0, 60.0, 60.0, 120.0], 0.8)
    >>> ax = result.plot(notional=200.0, attachments=[0.3], ax=Figure().subplots())
    >>> ax.get_xlabel(), ax.get_yscale()
    ('Pool loss (% of notional)', 'log')
    >>> ax = result.plot(kind="exceedance", currency="USD", ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Loss (USD)'
    """

    __slots__ = ()
    _obj: PortfolioLossResult

    def __call__(
        self,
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

        Losses are nonnegative amounts per simulated path. VaR and expected shortfall
        come from the result at its confidence level.

        Parameters
        ----------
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
        """
        result = self._obj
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


class CorrelationResultPlots(_ObjectPlots):
    """Charts of a ``CorrelationResult``, reached as ``correlation.plot``.

    ``correlation.plot()`` maps the correlation of each pair of tickers.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.analytics import Performance
    >>> data = pd.DataFrame({"A": [100, 98, 102], "B": [99, 101, 100]}, index=pd.date_range("2025-01-02", periods=3))
    >>> ax = Performance(data).correlation_matrix().plot(ax=Figure().subplots())
    >>> ax.images[0].get_clim()
    (-1.0, 1.0)
    """

    __slots__ = ()
    _obj: CorrelationResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Display the common-sample Pearson correlation matrix and its observed span.

        Both axes keep the ticker order, and every cell uses the same observations.

        Parameters
        ----------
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
        """
        result = self._obj
        ax = _axes(
            ax,
            title=f"Pearson correlation · {result.n_obs} shared observations",
            xlabel=f"{result.start_date} to {result.end_date}",
            ylabel="",
        )
        labels = result.tickers
        return _heatmap(ax, result.matrix, labels, labels, limit=1.0)


class PositionRiskDecompositionPlots(_ObjectPlots):
    """Charts of a ``PositionRiskDecomposition``, reached as ``decomposition.plot``.

    ``decomposition.plot()`` compares component VaR and expected shortfall by
    position.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.factor.risk import PositionRiskRequest, PositionRiskSource, position_risk_report
    >>> request = PositionRiskRequest(
    ...     ["Fund"],
    ...     PositionRiskSource.parametric([100.0], [[0.04]]),
    ...     confidence=0.95,
    ...     horizon_years=1.0,
    ...     units="USD",
    ... )
    >>> ax = position_risk_report(request).decomposition.plot(unit="USD", ax=Figure().subplots())
    >>> len(ax.containers)
    2
    """

    __slots__ = ()
    _obj: PositionRiskDecomposition

    def __call__(self, *, unit: str = "P&L", ax: Axes | None = None) -> Axes:
        """Compare signed component VaR and expected shortfall by position.

        Losses are negative. Positions are ordered by ascending component VaR.
        Available expected shortfall rows are matched by position identifier.

        Parameters
        ----------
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
        """
        decomposition = self._obj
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


class StressAttributionPlots(_ObjectPlots):
    """Charts of a ``StressAttribution``, reached as ``stress.plot``.

    ``stress.plot()`` maps position P&L in each tail scenario.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.factor.risk import build_stress_attribution
    >>> stress = build_stress_attribution(["A"], [[-5.0, -4.0] + [1.0] * 6], confidence=0.75)
    >>> ax = stress.plot(unit="USD", ax=Figure().subplots())
    >>> ax.images[0].get_array().shape
    (2, 1)
    """

    __slots__ = ()
    _obj: StressAttribution

    def __call__(self, *, unit: str = "P&L", ax: Axes | None = None) -> Axes:
        """Locate losses and hedges within the portfolio's historical tail scenarios.

        The engine selects the tail scenarios and sets their order. Cells show
        unweighted signed position P&L. Each row reads the scenario's ``scenario_id``
        (such as its date, when the historical source carried ``scenario_ids``) or else
        its original zero-based index, with the engine's weight in observation
        equivalents, including ties.

        Parameters
        ----------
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
        """
        stress = self._obj
        scenarios = stress.tail_scenarios
        positions = stress.position_ids
        if not scenarios or not positions:
            raise ValueError("Stress attribution requires positions and tail scenarios")
        values = [row.position_pnls for row in scenarios]
        rows = [
            f"{row.scenario_index if row.scenario_id is None else row.scenario_id}  ({row.weight:.3g})"
            for row in scenarios
        ]
        limit = max(abs(v) for row in values for v in row)
        ax = _axes(
            ax,
            title=f"Tail scenarios · {unit} · portfolio threshold {_amount(stress.var_threshold)}",
            xlabel="Position",
            ylabel="Scenario (weight)",
        )
        return _heatmap(ax, values, positions, rows, limit=limit, fmt=".3g")


class ExecutionCostPlots(_ObjectPlots):
    """Trade off expected market-impact cost against timing risk across liquidation horizons.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
    >>> from finstack_quant import reporting
    >>> model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
    >>> plans = {days: model.estimate_cost(TradeParams(10_000.0, days, 0.02, 100.0)) for days in (1, 5)}
    >>> ax = reporting.ExecutionCost(plans).plot(currency="USD", ax=Figure().subplots())
    >>> [line.get_label() for line in ax.lines], ax.get_ylabel()
    (['Expected cost', 'Permanent impact', 'Execution risk (1 sd)'], 'Cost (USD)')
    """

    __slots__ = ()
    _obj: ExecutionCost

    def __call__(self, *, currency: str | None = None, ax: Axes | None = None) -> Axes:
        """Trade off expected market-impact cost against timing risk across liquidation horizons.

        Parameters
        ----------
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
        >>> from finstack_quant import reporting
        >>> model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
        >>> plans = {days: model.estimate_cost(TradeParams(10_000.0, days, 0.02, 100.0)) for days in (1, 5)}
        >>> ax = reporting.ExecutionCost(plans).plot(currency="USD", ax=Figure().subplots())
        >>> [line.get_label() for line in ax.lines], ax.get_ylabel()
        (['Expected cost', 'Permanent impact', 'Execution risk (1 sd)'], 'Cost (USD)')
        """
        estimates = self._obj.results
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
        ax = _axes(
            ax, title="Execution cost and risk", xlabel="Days to trade", ylabel=f"Cost ({unit})" if unit else "Cost"
        )
        _money_axis(ax, factor)
        for (name, values), style in zip(series.items(), ("o-", "o:", "s--"), strict=True):
            ax.plot(days, values, style, label=name)
        _legend(ax)
        return ax
