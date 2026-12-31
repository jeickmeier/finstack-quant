"""Book composition, risk, cash movements and active performance on standalone axes.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.portfolio import allocate_weights
>>> result = allocate_weights({
...     "scheme": "equal",
...     "strategies": [{"id": "A"}, {"id": "B"}],
...     "total_capital": "500",
...     "capital_decimal_places": 2,
... })
>>> len(result.plot(ax=Figure().subplots()).patches)
2
"""

from __future__ import annotations

from math import nan
from typing import TYPE_CHECKING, Literal, cast

from ._accessor import _ObjectPlots
from ._style import (
    _INK,
    _MUTED,
    _axes,
    _date_ticks,
    _legend,
    _money_axis,
    _percent,
    _scale,
    _sign_colors,
    _tenor_years,
    _waterfall,
)

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from matplotlib.axes import Axes

    from finstack_quant.portfolio import (
        BrinsonPeriodResult,
        CarinoLinkedAttribution,
        FiAttributionResult,
        FiCarinoLinkedResult,
        PortfolioCashflows,
        PortfolioMetrics,
        PortfolioOptimizationResult,
        PortfolioValuation,
        ReplayResult,
        WeightAllocationResult,
    )


class PortfolioValuationPlots(_ObjectPlots):
    """Charts of a ``PortfolioValuation``, reached as ``valuation.plot``.

    ``valuation.plot()`` ranks positions by market value, and
    ``valuation.plot(by="entity")`` entities.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.portfolio import Portfolio, Position, value_portfolio
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond, day = Bond.example(), "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> builder = Portfolio.builder("book", "USD", day).entity("Fund")
    >>> book = builder.position(Position("A", bond, 1.0, entity_id="Fund")).build()
    >>> result = value_portfolio(book, market, metrics=[])
    >>> result.plot(by="entity", ax=Figure().subplots()).get_yticklabels()[0].get_text()
    'Fund'
    """

    __slots__ = ()
    _obj: PortfolioValuation

    def __call__(
        self, *, by: Literal["position", "entity"] = "position", limit: int | None = 15, ax: Axes | None = None
    ) -> Axes:
        """Rank portfolio marks by absolute value in the reporting currency.

        Admitted marks stay on the chart even when their risk failed.

        Parameters
        ----------
        by : str
            Use "position" (default) for holdings or "entity" for the engine's
            entity totals. Neither view nets or translates amounts in Python.
        limit : int or None
            Maximum bars to draw, default 15. Use None to include all rows.
        ax : Axes or None
            Existing panel to populate. Omit to create a new figure.

        Returns:
        -------
        Axes
            Signed base values. The plot flags marks with withheld risk and
            states the row count when truncated. Amounts from one million read
            in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If the grouping is unknown, limit is not positive or there are no marks.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        valuation = self._obj
        if limit is not None and (type(limit) is not int or limit < 1):
            raise ValueError("limit must be a positive integer or None.")
        degraded = set(valuation.degraded_positions)
        if by == "position":
            marks = {key: position.value_base for key, position in valuation.position_values.items()}
        elif by == "entity":
            marks = valuation.by_entity
        else:
            raise ValueError("Choose position or entity.")
        if not marks:
            raise ValueError(f"No {by} marks available.")
        labels = sorted(marks, key=lambda key: -abs(marks[key].amount))[:limit]
        values = [marks[key].amount for key in labels]
        title = f"Market value by {by}"
        if len(labels) != len(marks):
            title += f" · {len(labels)} of {len(marks)}"
        factor, suffix = _scale(values)
        ax = _axes(ax, title=title, xlabel=f"Value ({valuation.base_currency}{suffix})", ylabel=by.title(), grid="x")
        _money_axis(ax, factor, axis="x")
        ax.barh(range(len(labels)), values, color=_sign_colors(values))
        if by == "position":
            labels = [f"{label} (risk withheld)" if label in degraded else label for label in labels]
        ax.set_yticks(range(len(labels)), labels)
        ax.yaxis.set_inverted(True)
        ax.axvline(0, color=_INK, linewidth=0.8)
        return ax


class PortfolioMetricsPlots(_ObjectPlots):
    """Charts of a ``PortfolioMetrics``, reached as ``metrics.plot``.

    ``metrics.plot(metric)`` compares one sensitivity by entity or risk bucket.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.portfolio import Portfolio, Position, aggregate_metrics, value_portfolio
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond, day = Bond.example(), "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> book = (
    ...     Portfolio.builder("B", "USD", day).entity("Fund").position(Position("A", bond, 1, entity_id="Fund")).build()
    ... )
    >>> metrics = aggregate_metrics(value_portfolio(book, market, metrics=["dv01"]))
    >>> ax = metrics.plot("dv01", ax=Figure().subplots())
    >>> float(ax.patches[0].get_height()) == metrics.get_total("dv01")
    True
    """

    __slots__ = ()
    _obj: PortfolioMetrics

    def __call__(self, metric: str, *, ax: Axes | None = None) -> Axes:
        """Compare one portfolio sensitivity across entities or risk coordinates.

        Inspect ``metrics.subtotals`` for incomplete or incompatible risk groups and
        ``metrics.inapplicable_positions`` for exclusions.

        Parameters
        ----------
        metric : str
            An exact key such as "dv01" shows signed amounts by entity. A series
            prefix such as "bucketed_dv01" or "bucketed_cs01" shows complete
            coordinates in tenor order where available. Series take precedence
            when a key has both a scalar total and decoded coordinates.
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Bars in engine units on a single shock basis and horizon.
            Each bucket keeps its curve or issuer identifier.

        Raises:
        ------
        ValueError
            If the metric is missing, ambiguous or incomplete, or its groups
            do not share the same unit, shock and horizon.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        metrics = self._obj
        groups = metrics.metric_series(metric)
        total = metrics.get_metric(metric)
        if not groups and total is not None and total["by_entity"]:
            labels = list(total["by_entity"])
            values = list(total["by_entity"].values())
            dimension = "Entity"
            first = total
        else:
            if not groups or any(not row["complete"] for row in groups):
                raise ValueError(f"No complete single-basis result for {metric!r}. Inspect metrics.subtotals.")
            first = groups[0]
            if any(
                row["basis"] != first["basis"]
                or row.get("currency") != first.get("currency")
                or row.get("theta_period_days") != first.get("theta_period_days")
                for row in groups
            ):
                shocks = sorted({row["basis"]["shock"] for row in groups})
                raise ValueError(
                    f"{metric!r} mixes risk bases or units ({', '.join(shocks)}): each basis is a separate "
                    "experiment, e.g. direct_rate shifts zero rates while rate_quote bumps calibration quotes and "
                    "refits. Plot one basis from metrics.to_bucketed_table(...)."
                )
            years = [_tenor_years(row["components"][-1]) for row in groups]
            if all(y is not None for y in years):
                groups = [row for _, row in sorted(zip(years, groups, strict=True), key=lambda item: item[0])]
            labels = [" · ".join(row["components"]) for row in groups]
            values = [row["total"] for row in groups]
            dimension = "Risk bucket"
        unit = first.get("currency") or first["basis"]["aggregation"].replace("_", " ")
        basis = first["basis"]["shock"].replace("_", " ")
        if (days := first.get("theta_period_days")) is not None:
            basis += f" · {days:g} days"
        name, _, key = metric.partition("::")
        title = " · ".join(part for part in (name.upper().replace("_", " "), key, basis) if part)
        if excluded := metrics.inapplicable_positions.get(metric):
            title += f" · {len(excluded)} inapplicable"
        ax = _axes(ax, title=title, xlabel=dimension, ylabel=f"Sensitivity ({unit})")
        ax.axhline(0, color=_INK, linewidth=0.8)
        ax.bar(range(len(values)), values, color=_sign_colors(values))
        rotate = len(labels) > 5 or any(len(label) > 12 for label in labels)
        ax.set_xticks(range(len(labels)), labels, rotation=40 if rotate else 0, ha="right" if rotate else "center")
        return ax


class PortfolioCashflowsPlots(_ObjectPlots):
    """Charts of a ``PortfolioCashflows``, reached as ``cashflows.plot``.

    ``cashflows.plot(currency)`` shows net receipts and payments by date.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.portfolio import Portfolio, Position, aggregate_full_cashflows
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond, day = Bond.example(), "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> book = (
    ...     Portfolio.builder("B", "USD", day).entity("Fund").position(Position("A", bond, 1, entity_id="Fund")).build()
    ... )
    >>> ladder = aggregate_full_cashflows(book, market, book.as_of, True)
    >>> ladder.plot("USD", ax=Figure().subplots()).get_ylabel()
    'Net cashflow (USD m)'
    """

    __slots__ = ()
    _obj: PortfolioCashflows

    def __call__(self, currency: str, *, ax: Axes | None = None) -> Axes:
        """Draw dated net cash receipts and payments for one settlement currency.

        The engine nets all cash kinds by date and omits dates without flows in the
        selected currency.

        Parameters
        ----------
        currency : str
            ISO currency code such as "USD". Call separately for each currency.
            No FX conversion is applied.
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Signed cash amounts by calendar date with the number of reported
            issues in the series label for a partial ladder. Amounts from one
            million read in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If the ISO code is invalid or the ladder has no flows in that currency.
        TypeError
            If the supplied currency cannot be read as a currency code.
        PortfolioError
            If a cash amount has a currency inconsistent with its bucket.
        RuntimeError
            If netting the engine's cash amounts overflows the float range.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        import numpy as np

        cashflows = self._obj
        rows = cashflows.net_in_currency_by_date(currency)
        if not rows:
            raise ValueError(f"No cashflows in {currency}.")
        dates = np.asarray([day for day, _ in rows], dtype="datetime64[D]")
        amounts = [amount for _, amount in rows]
        label = f"Net {currency}"
        if issues := cashflows.issues:
            label += f" · partial ({len(issues)} issues)"
        factor, suffix = _scale(amounts)
        ax = _axes(
            ax, title="Portfolio cashflows", xlabel="Settlement date", ylabel=f"Net cashflow ({currency}{suffix})"
        )
        _money_axis(ax, factor)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        (line,) = ax.plot(dates, amounts, "o", markersize=4, label=label)
        ax.vlines(dates, 0, amounts, color=line.get_color())
        _date_ticks(ax)
        _legend(ax)
        return ax


class ReplayResultPlots(_ObjectPlots):
    """Charts of a ``ReplayResult``, reached as ``replay.plot``.

    ``replay.plot()`` traces the marked value, and ``replay.plot(series=...)`` its
    P&L.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.portfolio import Portfolio, replay_portfolio
    >>> day = "2025-01-15"
    >>> book = Portfolio.builder("demo", "USD", day).build()
    >>> replay = replay_portfolio(book, [(day, MarketContext())], {"mode": "pv_only"})
    >>> replay.plot(ax=Figure().subplots()).get_ylabel()
    'Value (USD)'
    """

    __slots__ = ()
    _obj: ReplayResult

    def __call__(
        self, *, series: Literal["value", "daily_mtm_pnl", "cumulative_mtm_pnl"] = "value", ax: Axes | None = None
    ) -> Axes:
        """Inspect portfolio marks or mark-to-market P&L through a snapshot replay.

        Values are in the portfolio's base currency.

        Parameters
        ----------
        series : str
            "value" (default) shows marked value. "daily_mtm_pnl" and
            "cumulative_mtm_pnl" show changes from the previous and first marks,
            respectively, excluding paid cashflows. The first change is unavailable.
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Value and cumulative P&L as a calendar path with gaps at skipped
            snapshots and unavailable changes; daily P&L as one bar per snapshot,
            so no line joins the days between snapshots. P&L series carry a zero
            reference line. Amounts from one million read in millions or
            billions, as the axis label states.

        Raises:
        ------
        ValueError
            If the series is unknown or the replay has no data for it.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        import numpy as np

        replay = self._obj
        labels = {"value": "Value", "daily_mtm_pnl": "Daily MTM P&L", "cumulative_mtm_pnl": "Cumulative MTM P&L"}
        if series not in labels:
            raise ValueError(f"Choose one of {list(labels)}.")
        frame = replay.to_pandas()
        if not frame[series].notna().any():
            raise ValueError(f"No {series} observations in this replay.")
        points = list(zip(frame["date"], frame[series].to_numpy(dtype=float, na_value=nan), strict=True))
        points.extend((str(day), nan) for day, _ in replay.skipped_dates)
        dates, values = zip(*sorted(points), strict=True)
        unit = replay.summary.start_value.currency
        factor, suffix = _scale(values)
        ax = _axes(ax, title="Portfolio replay", xlabel="Snapshot date", ylabel=f"{labels[series]} ({unit}{suffix})")
        _money_axis(ax, factor)
        days = np.asarray(dates, dtype="datetime64[D]")
        if series == "daily_mtm_pnl":
            ax.bar(days, values, width=0.8, color=_sign_colors(values, losses=True), label=labels[series])
        else:
            ax.plot(days, values, marker=".", label=labels[series])
        if series != "value":
            ax.axhline(0, color=_MUTED, linewidth=0.8)
        _date_ticks(ax)
        return ax


class WeightAllocationResultPlots(_ObjectPlots):
    """Charts of a ``WeightAllocationResult``, reached as ``allocation.plot``.

    ``allocation.plot()`` compares the capital weight of each strategy.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.portfolio import allocate_weights
    >>> allocation = allocate_weights({
    ...     "scheme": "equal",
    ...     "total_capital": "1000",
    ...     "capital_decimal_places": 2,
    ...     "strategies": [{"id": "A"}, {"id": "B"}],
    ... })
    >>> ax = allocation.plot(ax=Figure().subplots())
    >>> [float(bar.get_height()) for bar in ax.patches]
    [0.5, 0.5]
    """

    __slots__ = ()
    _obj: WeightAllocationResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare the capital weight allocated to each strategy.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Decimal weights in strategy order with percent ticks.

        Raises:
        ------
        ValueError
            If the result has no weights.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        rows = result.allocations
        if not rows:
            raise ValueError("No allocation weights.")
        title = result.scheme.replace("_", " ").title()
        ax = _axes(ax, title=f"Strategy allocation · {title}", xlabel="Strategy", ylabel="Weight")
        ax.bar([str(row["id"]) for row in rows], [cast("float", row["weight"]) for row in rows])
        _percent(ax)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        return ax


class PortfolioOptimizationResultPlots(_ObjectPlots):
    """Charts of a ``PortfolioOptimizationResult``, reached as ``result.plot``.

    ``result.plot()`` compares current and optimized position weights.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import portfolio
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond, day = Bond.example(), "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> position = portfolio.Position("A", bond, 1, entity_id="Fund")
    >>> book = portfolio.Portfolio.builder("B", "USD", day).entity("Fund").position(position).build()
    >>> total = portfolio.MetricExpr.weighted_sum(portfolio.PerPositionMetric.constant(1))
    >>> spec = portfolio.PortfolioOptimizationSpec(book, portfolio.Objective.minimize(total))
    >>> result = portfolio.optimize_portfolio(spec.with_constraint(portfolio.Constraint.budget(1.0)), market)
    >>> [bars.get_label() for bars in result.plot(ax=Figure().subplots()).containers]
    ['Current', 'Optimal']
    """

    __slots__ = ()
    _obj: PortfolioOptimizationResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare current and optimized position weights.

        Weights keep the specification's convention, including quantity multipliers
        under unit scaling.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Decimal weights in position order. A position missing from the current or
            optimal weights has no bar there.

        Raises:
        ------
        ValueError
            If no weights are available or the solver did not return a feasible solution.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        if not result.is_feasible:
            raise ValueError(f"No feasible portfolio ({result.status.kind}).")
        current, optimal = result.current_weights, result.optimal_weights
        names = list(current | optimal)
        indices = {name: i for i, name in enumerate(names)}
        if not names:
            raise ValueError("No portfolio weights.")
        title = "Portfolio weights"
        if result.degraded_positions or result.missing_metric_positions:
            title += " · incomplete risk inputs"
        ax = _axes(ax, title=title, xlabel="Position", ylabel="Solver weight")
        for weights, offset, label in ((current, -0.19, "Current"), (optimal, 0.19, "Optimal")):
            ax.bar([indices[name] + offset for name in weights], list(weights.values()), width=0.36, label=label)
        ax.set_xticks(range(len(names)), names)
        _legend(ax)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        return ax


def _brinson(title: str, rows: Sequence[Mapping[str, object]], ax: Axes | None) -> Axes:
    if not rows:
        raise ValueError("No sectors in attribution.")
    ax = _axes(ax, title=title, xlabel="Sector", ylabel="Active return contribution")
    for key, offset in (("allocation", -0.25), ("selection", 0.0), ("interaction", 0.25)):
        ax.bar(
            [i + offset for i in range(len(rows))],
            [cast("float", row[key]) for row in rows],
            width=0.24,
            label=key.title(),
        )
    ax.set_xticks(range(len(rows)), [str(row["sector"]) for row in rows])
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    _percent(ax)
    _legend(ax)
    return ax


class BrinsonPeriodResultPlots(_ObjectPlots):
    """Charts of a ``BrinsonPeriodResult``, reached as ``result.plot``.

    ``result.plot()`` compares each sector's Brinson-Fachler effects for one period.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.portfolio import brinson_fachler
    >>> row = {
    ...     "sector": "Loans",
    ...     "portfolio_weight": "1",
    ...     "benchmark_weight": "1",
    ...     "portfolio_return": 0.03,
    ...     "benchmark_return": 0.02,
    ... }
    >>> basis = {
    ...     "portfolio_series_id": "P",
    ...     "benchmark_series_id": "B",
    ...     "return_policy": "total_return",
    ...     "valuation": "eod",
    ...     "fx": "USD",
    ...     "fees": "gross",
    ... }
    >>> result = brinson_fachler([row], {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis})
    >>> len(result.plot(ax=Figure().subplots()).patches)
    3
    """

    __slots__ = ()
    _obj: BrinsonPeriodResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare sector allocation, selection and interaction effects against a benchmark.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Grouped contributions to active return in decimal units with percent ticks,
            in input sector order.

        Raises:
        ------
        ValueError
            If the result has no sectors.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        return _brinson("Brinson-Fachler", self._obj.sectors, ax)


class CarinoLinkedAttributionPlots(_ObjectPlots):
    """Charts of a ``CarinoLinkedAttribution``, reached as ``linked.plot``.

    ``linked.plot()`` compares each sector's effects linked over several periods.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.portfolio import brinson_linked
    >>> row = {
    ...     "sector": "Loans",
    ...     "portfolio_weight": "1",
    ...     "benchmark_weight": "1",
    ...     "portfolio_return": 0.03,
    ...     "benchmark_return": 0.02,
    ... }
    >>> basis = {
    ...     "portfolio_series_id": "P",
    ...     "benchmark_series_id": "B",
    ...     "return_policy": "total_return",
    ...     "valuation": "eod",
    ...     "fx": "USD",
    ...     "fees": "gross",
    ... }
    >>> linked = brinson_linked([
    ...     {
    ...         "config": {"start": "2025-01-01", "end": "2025-02-01", "currency": "USD", "basis": basis},
    ...         "sectors": [row],
    ...     },
    ...     {
    ...         "config": {"start": "2025-02-01", "end": "2025-03-01", "currency": "USD", "basis": basis},
    ...         "sectors": [row],
    ...     },
    ... ])
    >>> len(linked.plot(ax=Figure().subplots()).patches)
    3
    """

    __slots__ = ()
    _obj: CarinoLinkedAttribution

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare Cariño-linked sector allocation, selection and interaction effects.

        The engine's linked effects are drawn as they are.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit for a new figure.

        Returns:
        -------
        Axes
            Grouped contributions to compounded active return in decimal units with
            percent ticks.

        Raises:
        ------
        ValueError
            If the result has no sectors.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        return _brinson("Cariño-linked attribution", self._obj.linked_sectors, ax)


def _campisi(title: str, effects: Sequence[float], total: float, ax: Axes | None) -> Axes:
    """Bridge the five effects, in the order of the labels, to the engine's active return."""
    ax = _axes(ax, title=title, xlabel="Effect", ylabel="Active return")
    _percent(ax)
    labels = ["Allocation", "Carry", "Treasury", "Spread", "Residual"]
    return _waterfall(ax, labels, effects, ("Active return", total), losses=True)


class FiAttributionResultPlots(_ObjectPlots):
    """Charts of a ``FiAttributionResult``, reached as ``report.plot``.

    ``report.plot()`` bridges one period's active return through the Campisi effects.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import portfolio
    >>> from finstack_quant.core.money import Money
    >>> basis = portfolio.ReportingBasis("fund", "index", "reinvested", "dirty", "native", "net")
    >>> cfg = portfolio.FiAttributionConfig("2025-01-01", "2025-02-01", "USD", basis, ["Core"])
    >>> bond = portfolio.FiPositionSnapshot("A", "Core", "1", 0.02, Money(100, "USD"), Money(5, "USD"))
    >>> ref = portfolio.FiPositionSnapshot("B", "Core", "1", 0.01, Money(100, "USD"), Money(3, "USD"))
    >>> report = portfolio.campisi_attribution([bond], [ref], cfg)
    >>> ax = report.plot(ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == report.active_return
    True
    """

    __slots__ = ()
    _obj: FiAttributionResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Bridge active fixed-income return through the five Campisi effects.

        The reporting basis, including coupon treatment, is the one selected when
        producing the report.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit to create a new figure.

        Returns:
        -------
        Axes
            Allocation, carry, Treasury, spread and residual effects as decimal returns
            with percent ticks. The final bar uses the engine's active return.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        report = self._obj
        effects = [
            report.total_allocation,
            report.total_active_carry,
            report.total_active_treasury,
            report.total_active_spread,
            report.total_residual,
        ]
        return _campisi("Campisi attribution", effects, report.active_return, ax)


class FiCarinoLinkedResultPlots(_ObjectPlots):
    """Charts of a ``FiCarinoLinkedResult``, reached as ``linked.plot``.

    ``linked.plot()`` bridges compounded active return through the linked Campisi
    effects.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import portfolio
    >>> from finstack_quant.core.money import Money
    >>> basis = portfolio.ReportingBasis("fund", "index", "reinvested", "dirty", "native", "net")
    >>> bond = portfolio.FiPositionSnapshot("A", "Core", "1", 0.02, Money(100, "USD"), Money(5, "USD"))
    >>> ref = portfolio.FiPositionSnapshot("B", "Core", "1", 0.01, Money(100, "USD"), Money(3, "USD"))
    >>> reports = [
    ...     portfolio.campisi_attribution(
    ...         [bond], [ref], portfolio.FiAttributionConfig(start, end, "USD", basis, ["Core"])
    ...     )
    ...     for start, end in (("2025-01-01", "2025-02-01"), ("2025-02-01", "2025-03-01"))
    ... ]
    >>> linked = portfolio.campisi_carino_link(reports)
    >>> ax = linked.plot(ax=Figure().subplots())
    >>> float(ax.patches[-1].get_height()) == linked.active_return_compounded
    True
    """

    __slots__ = ()
    _obj: FiCarinoLinkedResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Bridge compounded active return through the five Cariño-linked Campisi effects.

        The reporting basis, including coupon treatment, is the one selected when
        producing the underlying reports.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to populate. Omit to create a new figure.

        Returns:
        -------
        Axes
            Linked allocation, carry, Treasury, spread and residual effects as decimal
            returns with percent ticks. The final bar uses the engine's compounded
            active return.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        linked = self._obj
        effects = [
            linked.linked_allocation,
            linked.linked_active_carry,
            linked.linked_active_treasury,
            linked.linked_active_spread,
            linked.linked_residual,
        ]
        return _campisi("Cariño-linked Campisi attribution", effects, linked.active_return_compounded, ax)
