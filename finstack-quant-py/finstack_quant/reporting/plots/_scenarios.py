"""Scenario, operating driver and forecast diagnostics for notebook axes.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.reporting import plots
>>> ax = Figure().subplots()
>>> plots.scenario_comparison({"Base": 4.0, "Stress": -3.0}, unit="P&L (USD)", ax=ax) is ax
True
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from math import isfinite
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._attribution import _WF_FIELD, _WF_TAIL
from ._style import (
    _INK,
    _MUTED,
    _amount,
    _axes,
    _fan_band,
    _font,
    _legend,
    _money_axis,
    _percent,
    _period_ticks,
    _scale,
    _sign_colors,
    _waterfall,
)

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.econ import ArdlSimulation
    from finstack_quant.portfolio import ScenarioPnl, ScenarioPnlBatchItem
    from finstack_quant.reporting import HorizonSweep
    from finstack_quant.scenarios import HorizonResult
    from finstack_quant.statements import MonteCarloResults
    from finstack_quant.statements_analytics import BridgeChart, DcfShockReport, SensitivityResult

# Horizon bucket returns within this distance of zero are round-off, not P&L.
_ZERO_RETURN = 1e-12


def _driver_bars(
    rows: list[tuple[str, float | None, float | None]], label: str, factor: float, ax: Axes | None
) -> Axes:
    if not rows:
        raise ValueError("No driver sensitivities to plot.")
    ax = _axes(ax, title="Driver sensitivity", xlabel=label, ylabel="", grid="x")
    _money_axis(ax, factor, axis="x")
    ax.axvline(0, color=_MUTED, linewidth=0.85)
    for side, offset, name in ((1, -0.19, "Low input"), (2, 0.19, "High input")):
        positions, values = [], []
        for i, row in enumerate(rows):
            if row[side] is None:
                ax.annotate(
                    "N/A",
                    (0, i + offset),
                    xytext=(4, 0),
                    textcoords="offset points",
                    va="center",
                    fontsize=8,
                    color=_INK,
                )
            else:
                positions.append(i + offset)
                values.append(row[side])
        ax.barh(positions, values, height=0.35, label=name)
    ax.set_yticks(range(len(rows)), [row[0] for row in rows])
    ax.set_ylim(len(rows) - 0.5, -0.5)
    ax.margins(x=0.15)
    _legend(ax)
    return ax


class SensitivityResultPlots(_ObjectPlots):
    """Charts of a statement sensitivity run, reached as ``result.plot``.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import ParameterSpec, SensitivityConfig, run_sensitivity
    >>> model = ModelBuilder("plan").periods("2025Q1..Q2", "2025Q1")
    >>> _ = model.value("revenue", {"2025Q1": 100.0, "2025Q2": 110.0})
    >>> _ = model.compute("profit", "revenue * 0.5")
    >>> driver = ParameterSpec("revenue", "2025Q2", 110.0, [99.0, 121.0])
    >>> result = run_sensitivity(model.build(), SensitivityConfig("diagonal", [driver], ["profit"]))
    >>> ax = result.plot.tornado("profit", "2025Q2", ax=Figure().subplots())
    >>> [tick.get_text() for tick in ax.get_yticklabels()]
    ['revenue@2025Q2']
    """

    __slots__ = ()
    _obj: SensitivityResult

    def tornado(self, metric_node: str, period: str, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
        """Rank drivers by the swing in one metric at a selected period.

        Each pair shows signed changes from baseline at the lowest and
        highest input values. Both changes can have the same sign.

        Parameters
        ----------
        metric_node : str
            Exact statement node to read from the baseline and every scenario.
        period : str
            Reporting period for that node, for example "2025Q3". This may
            differ from the period in which an input was shocked.
        unit : str or None
            Horizontal axis label in the metric's native units. Defaults to
            "Change from baseline".
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Paired bars in the order supplied by the engine.

        Raises:
        ------
        ValueError
            If the run combines drivers in a full grid, the period is invalid,
            the metric or baseline is missing, the impacts are nonfinite or
            no individual drivers can be ranked.
        ImportError
            If Matplotlib is unavailable.
        """
        from finstack_quant.statements_analytics import generate_tornado_entries

        entries = generate_tornado_entries(self._obj, metric_node, period)
        if entries is None:
            raise ValueError("A full-grid run combines drivers. Use a one-at-a-time sensitivity run.")
        return _driver_bars(
            [(row.parameter_id, row.downside, row.upside) for row in entries], unit or "Change from baseline", 1.0, ax
        )


class DcfShockReportPlots(_ObjectPlots):
    """Charts of a ``DcfShockReport``, reached as ``report.plot``.

    ``report.plot()`` compares the change in enterprise value at each shocked
    input.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements_analytics import DcfShockReport
    >>> report = DcfShockReport.from_json(
    ...     '{"baseline_enterprise_value":{"amount":"100","currency":"USD"},"pairs":[{"parameter_id":"wacc",'
    ...     '"low":{"status":"priced","level":0.09,"enterprise_value":{"amount":"120","currency":"USD"},'
    ...     '"change":{"amount":"20","currency":"USD"}},'
    ...     '"high":{"status":"priced","level":0.11,"enterprise_value":{"amount":"85","currency":"USD"},'
    ...     '"change":{"amount":"-15","currency":"USD"}}}]}'
    ... )
    >>> ax = report.plot(ax=Figure().subplots())
    >>> [float(bar.get_width()) for bar in ax.patches], ax.get_xlabel()
    ([20.0, -15.0], 'Change in EV (USD)')
    """

    __slots__ = ()
    _obj: DcfShockReport

    def __call__(self, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
        """Compare signed enterprise value changes at low and high input levels in engine ranking order.

        Each bar starts at the baseline and ends at the signed change. Low inputs
        can have a positive effect. Unpriced endpoints are marked N/A. Inspect the
        report's reason column for details.

        Parameters
        ----------
        unit : str or None
            Horizontal axis label, for example "Change in EV (USD m)" for a model
            entered in millions. Keeps the ticks unscaled. Defaults to the change
            in EV with its currency.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Paired horizontal bars with one row per driver, preserving
            same-direction impacts and gaps where a level cannot be priced.
            Ticks carry thousands separators. Without unit, changes from one
            million read in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If there are no parameter rows or a change has the wrong currency.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        report = self._obj
        currency = report.baseline_enterprise_value.currency
        rows: list[tuple[str, float | None, float | None]] = []
        for pair in report.pairs:
            low, high = pair.low.change, pair.high.change
            if any(change.currency != currency for change in (low, high) if change is not None):
                raise ValueError("DCF changes must use the baseline currency.")
            rows.append((pair.parameter_id, None if low is None else low.amount, None if high is None else high.amount))
        factor, suffix = (1.0, "") if unit else _scale(v for row in rows for v in row[1:] if v is not None)
        return _driver_bars(rows, unit or f"Change in EV ({currency}{suffix})", factor, ax)


def _scenario_label(item: ScenarioPnlBatchItem) -> str:
    """Distinguish an unmatched shock from a clean zero P&L."""
    kinds = dict.fromkeys(warning["kind"] for warning in item.report.warnings)
    notes = [f"Warning · {kind.replace('_', ' ')}" for kind in kinds]
    return "\n".join([item.scenario_name or item.scenario_id, *notes])


def _scenario_bars(
    ax: Axes | None,
    rows: Sequence[tuple[str, float]],
    *,
    title: str,
    name: str,
    currency: str | None,
    ylabel: str,
) -> Axes:
    """Draw one signed bar per row. A currency scales the ticks and joins the axis label."""
    values = [value for _, value in rows]
    if not all(isfinite(value) for value in values):
        raise ValueError("Scenario values must be finite.")
    factor, suffix = (1.0, "") if currency is None else _scale(values)
    xlabel = name if currency is None else f"{name} ({currency}{suffix})"
    ax = _axes(ax, title=title, xlabel=xlabel, ylabel=ylabel, grid="x")
    factor = _money_axis(ax, factor, axis="x")
    bars = ax.barh(range(len(rows)), values, height=0.62, color=_sign_colors(values, losses=True))
    if len(rows) <= 10:
        ax.bar_label(
            bars,
            labels=[_amount(v, sign=True, factor=factor) if v else "0" for v in values],
            padding=4,
            color=_INK,
            fontfamily=_font(mono=True),
            fontsize=9,
        )
        ax.margins(x=0.18)
    if len(rows) == 1:
        ax.margins(y=1)
    ax.set_yticks(range(len(rows)), [label for label, _ in rows])
    ax.yaxis.set_inverted(True)
    ax.axvline(0, color=_MUTED, linewidth=0.85)
    return ax


class ScenarioPnlPlots(_ObjectPlots):
    """Charts of a ``ScenarioPnl``, reached as ``pnl.plot``.

    ``pnl.plot()`` splits one scenario's P&L by position. To compare several
    scenarios use ``plots.scenario_comparison``.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.portfolio import ScenarioPnl
    >>> def usd(amount):
    ...     return {"amount": amount, "currency": "USD"}
    >>> doc = {"total": usd("-3"), "by_position": {"Bond": usd("-5"), "Swap": usd("2")}, "base_value": usd("100")}
    >>> ax = ScenarioPnl.from_json(json.dumps(doc)).plot(ax=Figure().subplots())
    >>> [float(bar.get_width()) for bar in ax.patches]
    [-5.0, 2.0]
    """

    __slots__ = ()
    _obj: ScenarioPnl

    def __call__(self, *, unit: str | None = None, ylabel: str = "Position", ax: Axes | None = None) -> Axes:
        """Compare one scenario's P&L across positions.

        Bars come from ``by_position`` in the result's order.

        Parameters
        ----------
        unit : str or None
            Whole horizontal axis label. Supplying it keeps the ticks unscaled.
            Defaults to "P&L" with the base currency.
        ylabel : str
            Vertical axis label naming what the rows are. Pass "" for none.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Signed horizontal bars with a zero reference line. Ticks and bar labels
            carry thousands separators. Without unit, P&L from one million reads in
            millions or billions, as the axis label states; the bars stay in currency
            units.

        Raises:
        ------
        ValueError
            If the result has no positions or a nonfinite amount.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        pnl = self._obj
        rows = list(pnl.by_position.items())
        if not rows:
            raise ValueError("No positions in this scenario.")
        currency = pnl.currency if unit is None else None
        return _scenario_bars(ax, rows, title="P&L by position", name=unit or "P&L", currency=currency, ylabel=ylabel)


def scenario_comparison(
    scenarios: Mapping[str, float | ScenarioPnl] | Sequence[ScenarioPnlBatchItem],
    *,
    unit: str | None = None,
    currency: str | None = None,
    ylabel: str = "Scenario",
    ax: Axes | None = None,
) -> Axes:
    """Compare a scalar metric or full portfolio P&L across named scenarios.

    For one scenario's P&L by position use ``ScenarioPnl.plot()``.

    Parameters
    ----------
    scenarios : mapping or sequence of ScenarioPnlBatchItem
        Scenario labels mapped to finite metric levels in common units or to
        ScenarioPnl objects. A batch from portfolio.scenario_pnl labels each
        row by the scenario's name, or by its ID when it has no name, and
        keeps the original order, including repeated labels.
        Each affected batch row lists the warning kinds from the application
        report. A zero with an empty bucket warning can reflect an
        intentionally empty selection. Missing required targets fail the batch.
    unit : str or None
        Horizontal axis label. Without ``currency`` it is the whole label in
        supplied units and keeps the ticks unscaled. Defaults to "Value" for
        scalar inputs or "P&L" with the base currency for portfolio results.
        No FX conversion or normalization is applied.
    currency : str or None
        Currency code when scalar levels are amounts in currency units, such
        as ``"USD"``. Ticks and bar labels then read in millions or billions
        from one million and the label reads ``"<unit> (USD m)"``. Ignored
        for ScenarioPnl inputs, which carry their own currency.
    ylabel : str
        Vertical axis label naming what the rows are. Defaults to "Scenario";
        pass "" for none.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Signed horizontal bars in the input order with a zero reference line.
        Ticks and bar labels carry thousands separators. Without unit, P&L
        totals from one million read in millions or billions, as the axis
        label states; the bars stay in currency units.

    Raises:
    ------
    ValueError
        For an empty comparison, nonfinite values, mixed currencies or
        a mix of scalar levels and P&L results.
    TypeError
        If the input is neither a mapping nor a sequence of labeled batch items,
        or a mapping value is not a number or ScenarioPnl.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> scenarios = {"Base": 20, "Downside": -8, "Upside": 25}
    >>> ax = plots.scenario_comparison(scenarios, unit="EBITDA (USD)", ax=Figure().subplots())
    >>> [float(p.get_width()) for p in ax.patches]
    [20.0, -8.0, 25.0]
    """
    from finstack_quant.portfolio import ScenarioPnl, ScenarioPnlBatchItem

    items: list[tuple[str, float | ScenarioPnl]]
    if isinstance(scenarios, Mapping):
        items = []
        for label, value in scenarios.items():
            if not isinstance(label, str) or not isinstance(value, float | int | ScenarioPnl):
                raise TypeError("Each scenario requires a name and a numeric value or ScenarioPnl.")
            items.append((label, value))
    else:
        if not all(isinstance(item, ScenarioPnlBatchItem) for item in scenarios):
            raise TypeError("Expected labeled scenario batch items.")
        items = [(_scenario_label(item), item.pnl) for item in scenarios]
    if not items:
        raise ValueError("No scenarios to compare.")
    results = {item.currency if isinstance(item, ScenarioPnl) else None for _, item in items}
    if len(results) != 1:
        raise ValueError("Supply one base currency or only scalar metric values.")
    pnl = results.pop()
    if pnl is not None:
        currency = pnl if unit is None else None
    rows = [(label, item.total if isinstance(item, ScenarioPnl) else item) for label, item in items]
    name = unit or ("Value" if pnl is None else "P&L")
    return _scenario_bars(ax, rows, title="Scenario comparison", name=name, currency=currency, ylabel=ylabel)


class MonteCarloResultsPlots(_ObjectPlots):
    """Charts of a ``MonteCarloResults``, reached as ``results.plot``.

    ``results.plot(metric)`` shows the median forecast with a percentile band.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import Evaluator, ModelBuilder, MonteCarloConfig
    >>> model = ModelBuilder("plan").periods("2025..2025").value("volume", [("2025", 10.0)]).build()
    >>> result = Evaluator().evaluate_monte_carlo(model, MonteCarloConfig(8, 1, ["volume"]))
    >>> result.plot("volume", ax=Figure().subplots()).get_ylabel()
    'volume'
    """

    __slots__ = ()
    _obj: MonteCarloResults

    def __call__(
        self,
        metric: str,
        *,
        bounds: tuple[float, float] = (0.05, 0.95),
        unit: str | None = None,
        ax: Axes | None = None,
    ) -> Axes:
        """Show the median and a pointwise Monte Carlo band by forecast period.

        The simulation must be complete and include the median and both selected
        probabilities.

        Parameters
        ----------
        metric : str
            A simulated statement node identifier, for example "ebitda".
        bounds : tuple of float
            Two configured probabilities in [0, 1] bracketing 0.5. The default
            (0.05, 0.95) displays the 5th to 95th percentiles. No interpolation.
        unit : str or None
            Vertical axis label. Defaults to the metric identifier. Probabilities
            on the legend refer to percentiles, while amounts retain native units.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Forecast median and shaded interval, or one vertical interval for a
            single period. Successive medians need not belong to the same path.

        Raises:
        ------
        ValueError
            For invalid bounds, incomplete samples, no periods, or any unavailable
            metric, percentile or period.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        low, high = bounds
        if not 0 <= low < 0.5 < high <= 1:
            raise ValueError("Select probabilities bracketing the median in [0, 1].")
        periods = result.forecast_periods
        if not periods or result.incomplete is not None:
            raise ValueError("A forecast fan requires complete simulation paths and at least one forecast period.")
        curves = []
        for probability in (low, 0.5, high):
            curve = result.percentile_by_period(metric, probability)
            if curve is None or any(period not in curve for period in periods):
                raise ValueError(f"Missing {metric} percentile {probability:g} for one or more forecast periods.")
            curves.append([curve[period] for period in periods])
        lower, median, upper = curves
        ax = _axes(ax, title=f"Forecast distribution · {metric}", xlabel="Forecast period", ylabel=unit or metric)
        x = range(len(periods))
        (line,) = ax.plot(x, median, marker="o", markersize=4, label=f"{metric} · median")
        band = f"P{low * 100:g} to P{high * 100:g}"
        if len(periods) == 1:
            ax.vlines(x, lower, upper, color=line.get_color(), label=band)
        else:
            ax.fill_between(x, lower, upper, color=line.get_color(), alpha=0.2, label=band)
        _period_ticks(ax, periods)
        _legend(ax)
        return ax


class ArdlSimulationPlots(_ObjectPlots):
    """Plot the simulated median and pointwise P10 to P90 interval for each quarter.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> data = json.loads(econ.schema.get("ardl_simulation.schema.json"))["examples"][0]
    >>> sim = econ.ArdlSimulation.from_json(json.dumps(data))
    >>> ax = sim.plot(["2025Q4"], ylabel="Sales", ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Sales'
    """

    __slots__ = ()
    _obj: ArdlSimulation

    def __call__(
        self,
        periods: Sequence[str] | None = None,
        *,
        label: str | None = None,
        band: str = "P10 to P90",
        ylabel: str = "Forecast",
        currency: str | None = None,
        references: Mapping[str, float | tuple[str, float]] | None = None,
        legend_loc: str = "best",
        ax: Axes | None = None,
    ) -> Axes:
        """Show a forecast's median and a pointwise quantile band by period, overlaying scenarios on one axes.

        Parameters
        ----------
        periods : sequence of str or None
            One distinct label per simulated step, such as ``"2025Q4"``. Defaults
            to the fiscal quarter ordinals on the simulation. Labels change
            only the ticks and the keys used for reference markers.
        label : str or None
            Optional scenario prefix for both median and band legend entries.
        band : str
            Legend text for the band. Defaults to ``"P10 to P90"``. Changing
            the label leaves the simulated 10th and 90th percentiles unchanged.
        ylabel : str
            Name of the forecast variable for the vertical axis. Defaults to
            ``"Forecast"``.
        currency : str or None
            Currency code when the values are amounts, such as ``"USD"``. The axis
            then reads in whole units, millions or billions according to the
            largest absolute bound or reference. The data stay in the original
            currency. Omit to use the original numeric scale.
        references : mapping of str to float or (str, float), or None
            Labelled reference levels in the same units as the quantiles, such
            as a management budget. A level draws a horizontal line across the
            horizon. A ``(period, level)`` pair marks one period by exact display
            label, such as a budget for the fourth quarter. Omit for none.
            When overlaying scenarios, a reference whose label is already on the
            axes is not drawn again.
        legend_loc : str
            Matplotlib legend location, "best" by default, or "outside" to place
            the legend to the right of the plotting area, clear of the bands.
        ax : Axes or None
            Destination axes. Omit to create a figure. Pass the same axes and
            periods to overlay another scenario.

        Returns:
        -------
        Axes
            Median line with markers and a shaded band, or one vertical interval
            for a single period. Successive medians need not belong to one path.

        Raises:
        ------
        ValueError
            The path is empty, a replication failed and quantiles are missing,
            the step labels are misaligned or repeated, a reference names an
            unknown period, or Matplotlib rejects the legend location.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        steps = self._obj.steps
        if not steps:
            raise ValueError("Supply at least one forecast period.")
        if periods is None:
            periods = [str(step.period) for step in steps]
        if isinstance(periods, str) or len(periods) != len(steps) or len(set(periods)) != len(steps):
            raise ValueError("Supply one distinct label per period.")
        lower, median, upper = [], [], []
        for step in steps:
            lo, mid, hi = step.p10, step.p50, step.p90
            if lo is None or mid is None or hi is None:
                raise ValueError(f"Missing forecast quantiles for period {step.period}.")
            lower.append(lo)
            median.append(mid)
            upper.append(hi)
        marks = {name: ref if isinstance(ref, tuple) else (None, ref) for name, ref in (references or {}).items()}
        if any(period is not None and period not in periods for period, _ in marks.values()):
            raise ValueError("A reference period must be one of the forecast periods.")
        factor, suffix = _scale([*lower, *upper, *(level for _, level in marks.values())]) if currency else (1.0, "")
        axis_label = f"{ylabel} ({currency}{suffix})" if currency else ylabel
        ax = _axes(ax, title="Forecast distribution", xlabel="Forecast period", ylabel=axis_label)
        if currency:
            _money_axis(ax, factor)
        x = range(len(periods))
        prefix = f"{label} · " if label else ""
        (line,) = ax.plot(x, median, marker="o", markersize=4, label=f"{prefix}median")
        _fan_band(ax, x, lower, upper, color=line.get_color(), label=f"{prefix}{band}")
        drawn = set(ax.get_legend_handles_labels()[1])
        for name, (period, level) in marks.items():
            if name in drawn:
                continue
            if period is None:
                ax.axhline(level, color=_INK, linestyle="--", linewidth=1, label=name)
            else:
                ax.scatter(
                    [list(periods).index(period)],
                    [level],
                    marker="_",
                    s=900,
                    linewidths=2,
                    color=_INK,
                    label=name,
                    zorder=4,
                )
        _period_ticks(ax, list(periods))
        _legend(ax, legend_loc)
        return ax


class BridgeChartPlots(_ObjectPlots):
    """Charts of a ``BridgeChart``, reached as ``bridge.plot``.

    ``bridge.plot()`` walks from the baseline to the comparison value driver by
    driver.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements_analytics import BridgeChart
    >>> result = BridgeChart.from_json(
    ...     '{"target_metric":"profit","period":"2025Q1","baseline_label":"Base","comparison_label":"Plan",'
    ...     '"baseline_value":10,"comparison_value":13,"steps":[{"driver":"revenue","contribution":4}],"unexplained":-1}'
    ... )
    >>> len(result.plot(ax=Figure().subplots()).patches)
    4
    """

    __slots__ = ()
    _obj: BridgeChart

    def __call__(self, *, unit: str = "Value", ax: Axes | None = None) -> Axes:
        """Reconcile a baseline and comparison value with the engine's raw driver deltas.

        Choose drivers with the same units as the target. The engine reports raw driver
        changes and leaves the unexplained gap as an explicit step.

        Parameters
        ----------
        unit : str
            Vertical axis label, default "Value". The chart preserves supplied amounts.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Waterfall from baseline to the reported comparison value with
            driver steps in source order and any nonzero residual.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        bridge = self._obj
        steps = bridge.steps
        labels = [bridge.baseline_label, *(step.driver for step in steps)]
        values = [bridge.baseline_value, *(step.contribution for step in steps)]
        if bridge.unexplained:
            labels.append("Unexplained")
            values.append(bridge.unexplained)
        ax = _axes(ax, title=f"Variance · {bridge.target_metric} · {bridge.period}", xlabel="", ylabel=unit)
        return _waterfall(
            ax,
            labels,
            values,
            (bridge.comparison_label, bridge.comparison_value),
            opening=True,
            annotate=len(values) <= 6,
        )


def _horizon_bars(contributions: Mapping[str, float | None], total: float | None, title: str, ax: Axes | None) -> Axes:
    """Draw already-normalized engine contributions in waterfall order."""
    if total is None or not isfinite(total):
        raise ValueError("Undefined holding-period return. Check initial value and currency.")
    labels, values = [], []
    order = {key: label for key, (label, _) in _WF_FIELD.items()}
    order.update((field.removesuffix("_pnl"), label) for label, field in _WF_TAIL)
    for key, label in order.items():
        if key not in contributions:
            continue
        contribution = contributions[key]
        if contribution is None or not isfinite(contribution):
            raise ValueError(f"Undefined horizon contribution for {label}.")
        if abs(contribution) > _ZERO_RETURN:
            labels.append(label)
            values.append(contribution)
    ax = _axes(ax, title=title, xlabel="", ylabel="Return")
    colors = _sign_colors(values, losses=True)
    x = range(len(values) + 1)
    ax.bar(x, [*values, total], color=[*colors, _INK], width=0.62)
    ax.set_xticks(x, [*labels, "Total"], rotation=30, ha="right", rotation_mode="anchor")
    ax.axhline(0, color=_MUTED, linewidth=0.85)
    _percent(ax)
    return ax


class HorizonResultPlots(_ObjectPlots):
    """Charts of a ``HorizonResult``, reached as ``result.plot``.

    ``result.plot()`` splits the holding-period return by attribution bucket.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext, DiscountCurve
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, compute_horizon_return
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond = Bond.example()
    >>> day = "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, 25)
    >>> result = compute_horizon_return(
    ...     bond,
    ...     market,
    ...     day,
    ...     ScenarioSpec("up", [op]),
    ...     {
    ...         "method": "parallel",
    ...         "execution_policy": "parallel",
    ...         "full_cross_attribution": False,
    ...         "residual_abs": 1,
    ...         "residual_fraction": 0.001,
    ...     },
    ... )
    >>> result.plot(ax=Figure().subplots()).get_ylabel()
    'Return'
    """

    __slots__ = ()
    _obj: HorizonResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Inspect every nonzero attribution bucket against the total holding-period return.

        Each bar is one attribution bucket's P&L as a decimal return on the opening
        value: the factors, FX translation, cross-factor and the residual, so the bars
        add up to the total. Inspect ``result.attribution`` for details.

        Parameters
        ----------
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Signed bucket and total returns on a percentage scale, without
            annualization. The total bar uses the engine's independent result.
            A bucket whose return is within 1e-12 of zero (round-off, under one
            cent per 10 billion of opening value) is left out, so a carry-only
            roll draws no empty rates or credit category.
            Horizon validation rejects invalid attribution or a residual outside the elected limits before plotting.

        Raises:
        ------
        ValueError
            If attribution currencies differ or the total return is undefined,
            for example on a nonpositive opening value.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        row = result.to_arrow().to_records()[0]
        contributions = {
            name.removesuffix("_contribution"): value
            for name, value in row.items()
            if name.endswith("_contribution")
            and (name != "fx_translation_contribution" or row["fx_translation_active"])
        }
        days = result.horizon_days
        title = "Horizon returns" if days is None else f"Horizon returns · {days} days"
        return _horizon_bars(contributions, row["total_return"], title, ax)


class HorizonSweepPlots(_ObjectPlots):
    """Trace the holding-period total return across a sweep of one scenario shock to read the breakeven.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext, DiscountCurve
    >>> from finstack_quant import reporting
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, compute_horizon_return
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond = Bond.example()
    >>> day = "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> def shocked(bp):
    ...     op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, bp)
    ...     return compute_horizon_return(
    ...         bond,
    ...         market,
    ...         day,
    ...         ScenarioSpec(f"up-{bp}", [op]),
    ...         {
    ...             "method": "parallel",
    ...             "execution_policy": "parallel",
    ...             "full_cross_attribution": False,
    ...             "residual_abs": 1,
    ...             "residual_fraction": 0.001,
    ...         },
    ...     )
    >>> ax = reporting.HorizonSweep({bp: shocked(bp) for bp in (0, 25, 50)}).plot(
    ...     xlabel="Rates (bp)", ax=Figure().subplots()
    ... )
    >>> ax.lines[0].get_xdata().tolist()
    [0, 25, 50]
    """

    __slots__ = ()
    _obj: HorizonSweep

    def __call__(self, *, xlabel: str = "Spread widening (bp)", ax: Axes | None = None) -> Axes:
        """Trace the holding-period total return across a sweep of one scenario shock to read the breakeven.

        Parameters
        ----------
        xlabel : str
            Name and unit of the swept shock. Defaults to
            ``"Spread widening (bp)"``.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Total returns on a percentage scale with a zero line. The breakeven
            shock is where the line crosses zero.

        Raises:
        ------
        ValueError
            If ``results`` is empty or a total return is undefined, for example
            on a nonpositive opening value.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import MarketContext, DiscountCurve
        >>> from finstack_quant import reporting
        >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, compute_horizon_return
        >>> from finstack_quant.valuations.instruments import Bond
        >>> bond = Bond.example()
        >>> day = "2025-01-15"
        >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
        >>> def shocked(bp):
        ...     op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, bp)
        ...     return compute_horizon_return(
        ...         bond,
        ...         market,
        ...         day,
        ...         ScenarioSpec(f"up-{bp}", [op]),
        ...         {
        ...             "method": "parallel",
        ...             "execution_policy": "parallel",
        ...             "full_cross_attribution": False,
        ...             "residual_abs": 1,
        ...             "residual_fraction": 0.001,
        ...         },
        ...     )
        >>> ax = reporting.HorizonSweep.sweep((0, 25, 50), shocked).plot(xlabel="Rates (bp)", ax=Figure().subplots())
        >>> ax.lines[0].get_xdata().tolist()
        [0, 25, 50]
        """
        results = self._obj.results
        if not results:
            raise ValueError("Supply at least one horizon result.")
        keys = sorted(results)
        returns: list[float] = []
        for key in keys:
            value = results[key].total_return
            if value is None or not isfinite(value):
                raise ValueError("Undefined holding-period return. Check initial value and currency.")
            returns.append(value)
        days = {results[k].horizon_days for k in keys}
        title = "Horizon total return"
        if len(days) == 1 and (common := days.pop()) is not None:
            title += f" · {common} days"
        ax = _axes(ax, title=title, xlabel=xlabel, ylabel="Return")
        ax.plot(keys, returns, marker="o")
        ax.axhline(0, color=_MUTED, linewidth=0.85)
        _percent(ax)
        return ax
