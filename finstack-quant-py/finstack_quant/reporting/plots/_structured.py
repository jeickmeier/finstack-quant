"""Examine collateral, waterfall payments and tranche sensitivity in ABS and CLO simulations.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
>>> from finstack_quant.reporting import plots
>>> from finstack_quant.valuations.instruments import StructuredCredit
>>> deal = StructuredCredit.example()
>>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
>>> run = deal.run_simulation(market, deal.closing_date)
>>> first, second = Figure().subplots(2)
>>> _ = plots.pool_factor(run.diagnostics, ax=first)
>>> _ = plots.tranche_cashflows(run.tranches["CLONOTES-A"], ax=second)
"""

from __future__ import annotations

from math import nan
from typing import TYPE_CHECKING, Literal

from ._style import _MUTED, _SECONDARY, _axes, _format_path, _heatmap, _money_axis, _scale, _waterfall

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.valuations.instruments import PoolReport, ScenarioTable, SimulationDiagnostics, TrancheCashflows


def pool_concentration(
    report: PoolReport,
    *,
    by: Literal["industry", "obligor", "rating"] = "industry",
    top: int | None = 12,
    ax: Axes | None = None,
) -> Axes:
    """Rank collateral exposures as a percentage of the entire pool balance.

    Parameters
    ----------
    report : PoolReport
        Native pool_report output. Each share is in percentage points, so 20
        means 20%. An unclassified exposure appears as "Unassigned".
    by : str
        Group by "industry" (default), "obligor" or "rating".
    top : int or None
        Show the first 12 groups by default, a positive number or all groups
        with None. Truncation keeps the full pool as the denominator.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Horizontal bars in the report's descending balance order.

    Raises:
    ------
    ValueError
        If the grouping is unknown, the limit is invalid or the grouping is empty.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit, pool_report
    >>> deal = StructuredCredit.example()
    >>> report = pool_report(deal.pool, deal.closing_date)
    >>> float(plots.pool_concentration(report, ax=Figure().subplots()).patches[0].get_width())
    100.0
    """
    if by not in ("industry", "obligor", "rating"):
        raise ValueError("Choose industry, obligor or rating.")
    if top is not None and (type(top) is not int or top < 1):
        raise ValueError("top must be a positive integer or None.")
    rows = getattr(report, f"by_{by}")
    if not rows:
        raise ValueError(f"No {by} exposures in the pool report.")
    selected = rows[:top]
    title = f"Pool concentration by {by} · {len(selected)} of {len(rows)}"
    ax = _axes(ax, title=title, xlabel="Pool balance", ylabel="", grid="x")
    from matplotlib.ticker import PercentFormatter

    positions = range(len(selected))
    ax.barh(positions, [row.balance_pct for row in selected], color=_SECONDARY, height=0.7)
    ax.set_yticks(positions, [row.key if row.key is not None else "Unassigned" for row in selected])
    ax.yaxis.set_inverted(True)
    ax.xaxis.set_major_formatter(PercentFormatter(xmax=100))
    return ax


def pool_factor(diagnostics: SimulationDiagnostics, *, label: str = "Pool factor", ax: Axes | None = None) -> Axes:
    """Track outstanding collateral as a share of the original pool balance.

    Parameters
    ----------
    diagnostics : SimulationDiagnostics
        Deal simulation with the engine's end-of-period pool factors.
        A factor of 0.8 represents 80% of the original cut-off balance.
    label : str
        Legend entry for this path, default "Pool factor". Use distinct labels
        when overlaying prepayment or default scenarios.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Native decimal factors by payment date, displayed as percentages.

    Raises:
    ------
    ValueError
        If there are no periods or the engine cannot export the period table.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit
    >>> deal = StructuredCredit.example()
    >>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    >>> data = deal.run_simulation(market, deal.closing_date).diagnostics
    >>> ax = plots.pool_factor(data, label="Base", ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == data.periods[0]["pool_factor"]
    True
    """
    import numpy as np

    table = diagnostics.to_arrow().to_dict()
    dates = np.asarray(table["date"], dtype="datetime64[D]")
    if not dates.size:
        raise ValueError("No payment periods in this simulation.")
    ax = _axes(ax, title="Pool factor", xlabel="Payment date", ylabel="Share of original balance")
    ax.plot(dates, table["pool_factor"], label=label, marker="." if len(dates) == 1 else None)
    return _format_path(ax)


def _paths(diagnostics: SimulationDiagnostics, *, coverage: bool, selected: str | None, ax: Axes | None) -> Axes:
    """Align each reported test or tranche to the full payment calendar, keeping gaps."""
    import numpy as np

    if coverage:
        records, key, field = "coverage_tests", "test_id", "cushion"
        title, ylabel = "Coverage cushion", "Ratio less trigger (pp)"
    else:
        records, key, field = "credit_enhancement", "tranche_id", "credit_enhancement"
        title, ylabel = "Credit enhancement", "Share of collateral"
    periods = diagnostics.periods
    dates = np.asarray([p["payment_date"] for p in periods], dtype="datetime64[D]")
    paths: dict[str, list[float]] = {}
    for index, period in enumerate(periods):
        for row in period[records]:
            name = row[key]
            if (selected is None or name == selected) and row[field] is not None:
                if name not in paths:
                    paths[name] = [nan] * len(dates)
                paths[name][index] = row[field]
    if not paths:
        raise ValueError(f"No reported {field} values for the requested {key}.")
    ax = _axes(ax, title=title, xlabel="Payment date", ylabel=ylabel)
    ax.axhline(0, color=_MUTED, linewidth=0.85)
    for name, values in paths.items():
        ax.plot(dates, values, ".-", markersize=4, label=name)
    return _format_path(ax)


def coverage_cushion(diagnostics: SimulationDiagnostics, *, test_id: str | None = None, ax: Axes | None = None) -> Axes:
    """Show the distance of each evaluated OC or IC ratio from its trigger.

    Parameters
    ----------
    diagnostics : SimulationDiagnostics
        Simulation with waterfall overcollateralization or interest coverage
        tests. Each cushion is a decimal difference, so −0.02 means two
        percentage points below the trigger. A retired claim leaves a gap.
    test_id : str or None
        Exact waterfall test identifier. Omit for every test with a defined
        cushion. Tranche triggers absent from the period records are excluded.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Dated cushion paths with a zero reference at the trigger.

    Raises:
    ------
    ValueError
        If no selected test has a defined cushion or the period export fails.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit
    >>> test = {"id": "OC_A", "tranche_id": "CLONOTES-A", "kind": "oc", "trigger_level": 1.2}
    >>> deal = StructuredCredit.example().to_builder().coverage_triggers([test]).build()
    >>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    >>> data = deal.run_simulation(market, deal.closing_date).diagnostics
    >>> plots.coverage_cushion(data, ax=Figure().subplots()).lines[-1].get_label()
    'OC_A'
    """
    return _paths(diagnostics, coverage=True, selected=test_id, ax=ax)


def credit_enhancement(
    diagnostics: SimulationDiagnostics, *, tranche_id: str | None = None, ax: Axes | None = None
) -> Axes:
    """Compare period-end collateral support across tranches.

    Parameters
    ----------
    diagnostics : SimulationDiagnostics
        Simulation recording the decimal share of collateral beneath each
        tranche. Negative values indicate notes exceed collateral. The engine
        reports zero when no collateral remains.
    tranche_id : str or None
        Exact tranche identifier. Omit for all reported tranches.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Enhancement percentages by payment date, retaining missing periods as gaps.

    Raises:
    ------
    ValueError
        If no matching tranche has observations or the period export fails.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit
    >>> deal = StructuredCredit.example()
    >>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    >>> data = deal.run_simulation(market, deal.closing_date).diagnostics
    >>> plots.credit_enhancement(data, ax=Figure().subplots()).lines[-1].get_label()
    'CLONOTES-A'
    """
    return _paths(diagnostics, coverage=False, selected=tranche_id, ax=ax)


def payment_waterfall(diagnostics: SimulationDiagnostics, *, period: int = 0, ax: Axes | None = None) -> Axes:
    """Trace available cash through the payment tiers for a single waterfall.

    Parameters
    ----------
    diagnostics : SimulationDiagnostics
        Deal simulation with actual tier allocations in execution order.
        A diversion to senior debt is already included in its tier. Cash
        moved to the principal account stays in the deal. Payments outside
        the waterfall, such as a later recovery release, are excluded.
    period : int
        Zero-based payment period in diagnostics.periods, default zero.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Available cash, tier outflows, a positive retained principal bar for
        each transfer to the principal account and the engine's remaining
        cash, all in deal currency.

    Raises:
    ------
    ValueError
        If the period is absent, has no waterfall tiers, mixes currencies
        or cannot be exported.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit
    >>> deal = StructuredCredit.example()
    >>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    >>> data = deal.run_simulation(market, deal.closing_date).diagnostics
    >>> ax = plots.payment_waterfall(data, period=0, ax=Figure().subplots())
    >>> float(ax.patches[0].get_height()) == float(data.periods[0]["waterfall"]["total_available"]["amount"])
    True
    """
    periods = diagnostics.periods
    if type(period) is not int or not 0 <= period < len(periods):
        raise ValueError("Select a valid zero-based payment period.")
    flow = periods[period]["waterfall"]
    tiers = flow["tier_allocations"]
    if not tiers:
        raise ValueError("No waterfall tiers were executed for this payment period.")
    available, remaining = flow["total_available"], flow["remaining_cash"]
    retained = [d["amount"] for d in flow["diverted_amounts"] if d["target_tranche"] == "principal_account"]
    currency = available["currency"]
    if any(amount["currency"] != currency for amount in [remaining, *(value for _, value in tiers), *retained]):
        raise ValueError("Waterfall amounts must be in the same currency.")
    labels = ["Available", *(name for name, _ in tiers)]
    amounts = [float(available["amount"]), *(-float(value["amount"]) for _, value in tiers)]
    for transfer in retained:
        labels.append("Retained principal")
        amounts.append(float(transfer["amount"]))
    title = f"Payment waterfall · {flow['payment_date']}"
    factor, suffix = _scale([*amounts, float(remaining["amount"])])
    ax = _axes(ax, title=title, xlabel="Payment tier", ylabel=f"Cash ({currency}{suffix})")
    _money_axis(ax, factor)
    return _waterfall(ax, labels, amounts, ("Remaining", float(remaining["amount"])), opening=True)


def pool_balances(diagnostics: SimulationDiagnostics, *, ax: Axes | None = None) -> Axes:
    """Follow the collateral balance and every funded deal account through the simulation.

    Parameters
    ----------
    diagnostics : SimulationDiagnostics
        Deal simulation with the engine's end-of-period balances. The reserve,
        spread and funding accounts appear only when they hold cash at some
        point.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Balances held from each payment date to the next, in the deal currency.
        Amounts from one million read in millions or billions, as the axis
        label states.

    Raises:
    ------
    ValueError
        If there are no periods or the engine cannot export the period table.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit
    >>> deal = StructuredCredit.example()
    >>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    >>> run = deal.run_simulation(market, deal.closing_date)
    >>> plots.pool_balances(run.diagnostics, ax=Figure().subplots()).lines[0].get_label()
    'Collateral'
    """
    import numpy as np

    table = diagnostics.to_arrow().to_dict()
    dates = np.asarray(table["date"], dtype="datetime64[D]")
    if not dates.size:
        raise ValueError("No payment periods in this simulation.")
    names = {
        "pool_balance": "Collateral",
        "reserve_balance": "Reserve",
        "spread_account": "Spread account",
        "funding_account": "Funding account",
    }
    series = {
        label: table[column]
        for column, label in names.items()
        if column == "pool_balance" or any(value for value in table[column])
    }
    currency = diagnostics.periods[0]["defaults"]["currency"]
    factor, suffix = _scale(v for values in series.values() for v in values)
    ax = _axes(
        ax, title="Collateral and account balances", xlabel="Payment date", ylabel=f"Balance ({currency}{suffix})"
    )
    _money_axis(ax, factor)
    for label, values in series.items():
        ax.step(dates, values, where="post", label=label)
    return _format_path(ax, percent=False)


def tranche_cashflows(flows: TrancheCashflows, *, ax: Axes | None = None) -> Axes:
    """Separate tranche interest and principal paid on each cashflow date.

    Parameters
    ----------
    flows : TrancheCashflows
        Native payment table for one tranche. Includes cash released outside
        the waterfall and excludes noncash PIK, deferrals and writedowns.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Stacked payments in tranche currency on their actual dates.

    Raises:
    ------
    ValueError
        If the engine cannot export the payment table or it is empty.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit
    >>> deal = StructuredCredit.example()
    >>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    >>> run = deal.run_simulation(market, deal.closing_date)
    >>> ax = plots.tranche_cashflows(run.tranches["CLONOTES-A"], ax=Figure().subplots())
    >>> len(ax.containers)
    2
    """
    import numpy as np

    table = flows.to_arrow().to_dict()
    dates = np.asarray(table["date"], dtype="datetime64[D]")
    if not dates.size:
        raise ValueError("No payments in the tranche cashflow table.")
    # Fit each bar between its neighbours, including off-cycle recoveries.
    gaps = np.diff(dates).astype(float)
    widths = 0.75 * np.minimum(np.r_[gaps[:1], gaps], np.r_[gaps, gaps[-1:]]) if gaps.size else 15
    interest, principal = table["interest"], table["principal"]
    bottoms = [i if (i >= 0) == (p >= 0) else 0.0 for i, p in zip(interest, principal, strict=True)]
    title = f"Tranche payments · {flows.tranche_id}"
    factor, suffix = _scale([*interest, *principal])
    ax = _axes(ax, title=title, xlabel="Payment date", ylabel=f"Cash ({flows.final_balance.currency}{suffix})")
    _money_axis(ax, factor)
    ax.bar(dates, interest, width=widths, label="Interest")
    ax.bar(dates, principal, width=widths, bottom=bottoms, label="Principal")
    return _format_path(ax, percent=False)


def tranche_scenarios(
    table: ScenarioTable,
    *,
    metric: Literal["price", "wal", "writedown"] = "price",
    severity: float | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Map a tranche's sensitivity to annual prepayment and default rates.

    Parameters
    ----------
    table : ScenarioTable
        Native tranche_scenario_table grid. CPR and CDR are annual decimals.
    metric : str
        "price" (default) in percentage points of current balance, "wal" for
        weighted average life in years, or "writedown" in tranche currency.
    severity : float or None
        Loss severity as an exact grid decimal, such as 0.6 for 60%. Required
        when the table contains multiple severity levels.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Heatmap of the original values, with rows in ascending CDR order and
        columns in ascending CPR order.

    Raises:
    ------
    ValueError
        If the metric is unknown or the selected severity does not identify
        one complete grid with exactly one cell per CPR and CDR combination.
    ImportError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.valuations.instruments import StructuredCredit, tranche_scenario_table
    >>> deal = StructuredCredit.example()
    >>> market = MarketContext().insert(DiscountCurve.flat(deal.discount_curve_id, deal.closing_date, 0.04, "act_365f"))
    >>> grid = {"cprs": [0.05, 0.1], "cdrs": [0.01, 0.03], "severities": [0.6]}
    >>> table = tranche_scenario_table(deal, "CLONOTES-A", market, deal.closing_date, grid)
    >>> plots.tranche_scenarios(table, ax=Figure().subplots()).images[0].get_array().shape
    (2, 2)
    """
    units = {
        "price": ("Price (% of current balance)", ".2f"),
        "wal": ("Weighted average life (years)", ".2f"),
        "writedown": (f"Writedown ({table.currency})", ",.0f"),
    }
    if metric not in units:
        raise ValueError("Choose price, wal or writedown.")
    cells = table.cells
    levels = sorted({cell["severity"] for cell in cells})
    if severity is None and len(levels) == 1:
        severity = levels[0]
    if severity is None or severity not in levels:
        raise ValueError(f"Choose one of the available severity levels: {levels}")
    rows = [cell for cell in cells if cell["severity"] == severity]
    cprs = sorted({row["cpr"] for row in rows})
    cdrs = sorted({row["cdr"] for row in rows})
    values = {(row["cdr"], row["cpr"]): row[metric] for row in rows}
    if len(values) != len(rows) or len(values) != len(cprs) * len(cdrs):
        raise ValueError("Expected exactly one scenario per CPR and CDR pair.")
    grid = [[values[cdr, cpr] for cpr in cprs] for cdr in cdrs]
    label, fmt = units[metric]
    title = f"{table.tranche_id} · {label} · {severity * 100:g}% severity"
    ax = _axes(ax, title=title, xlabel="Annual prepayment rate (CPR)", ylabel="Annual default rate (CDR)")
    xlabels = [f"{cpr * 100:g}%" for cpr in cprs]
    ylabels = [f"{cdr * 100:g}%" for cdr in cdrs]
    return _heatmap(ax, grid, xlabels, ylabels, limit=None, fmt=fmt)
