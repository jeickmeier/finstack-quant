"""Inspect credit losses, recovery, exit value and comparable companies.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import statements_analytics as sa
>>> from finstack_quant.reporting import plots
>>> loan = sa.Exposure(id="A", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=2)
>>> loss = sa.compute_ecl(loan, [(2, 0.06)], "stage2")
>>> plots.ecl_profile(loss, ax=Figure().subplots()).get_xlabel()
'Years from measurement'
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._style import _ADVERSE, _COBALT, _INK, _MUTED, _SECONDARY, _axes, _legend, _money_axis, _scale, _waterfall

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.models.credit.recovery_waterfall import RecoveryWaterfallResult
    from finstack_quant.statements_analytics import (
        LboResult,
        RecoveryWaterfallReport,
        RelativeValueDimension,
        RelativeValueReport,
        WeightedEclResult,
    )


def ecl_profile(result: WeightedEclResult, *, scenario: str | None = None, ax: Axes | None = None) -> Axes:
    """Plot each time bucket's contribution to expected credit loss before scenario weighting.

    Parameters
    ----------
    result : WeightedEclResult
        Output of ``compute_ecl`` or ``compute_ecl_weighted``. Bucket heights are
        discounted losses in the result's ``currency`` for that interval,
        with no annualization. The last interval may be shorter.
    scenario : str or None
        Exact scenario ID. Omit for a single scenario. For overlays, use
        matching currency units and bucket boundaries.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Step chart with the native bucket start and end times in years.

    Raises:
    ------
    ValueError
        If the scenario is ambiguous, missing, unmeasured or lacks loss buckets.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.reporting import plots
    >>> loan = sa.Exposure(id="A", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=2)
    >>> loss = sa.compute_ecl(loan, [(2, 0.06)], "stage2")
    >>> ax = plots.ecl_profile(loss, ax=Figure().subplots())
    >>> len(ax.patches[0].get_data().values)
    8
    """
    cases = result.scenario_breakdown
    if scenario is None and len(cases) == 1:
        scenario = cases[0].id
    selected = next((case for case in cases if case.id == scenario), None)
    if selected is None:
        raise ValueError(f"Choose a loss scenario among {[case.id for case in cases]}")
    loss = selected.result
    if loss is None or not (buckets := loss.buckets):
        raise ValueError(f"No loss buckets for {scenario!r} ({selected.reason or selected.status})")
    factor, suffix = _scale(b.ecl for b in buckets)
    ylabel = f"Bucket ECL ({result.currency}{suffix})"
    ax = _axes(ax, title="Expected credit loss", xlabel="Years from measurement", ylabel=ylabel)
    _money_axis(ax, factor)
    ax.stairs(
        [b.ecl for b in buckets],
        [buckets[0].t_start, *(b.t_end for b in buckets)],
        label=f"{result.exposure_id} · {scenario} · {str(result.stage).replace('stage', 'Stage ')}",
        linewidth=1.8,
    )
    _legend(ax)
    return ax


def ecl_scenarios(result: WeightedEclResult, *, ax: Axes | None = None) -> Axes:
    """Compare standalone losses with their probability-weighted allowance contributions.

    Parameters
    ----------
    result : WeightedEclResult
        Stage 1 or 2 result from ``compute_ecl_weighted``. Scenario weights are
        decimal probabilities. Amounts are in the result's ``currency``, which
        labels the axis.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Paired bars in scenario order. Unavailable and zero-weight rows are
        labeled separately. An unavailable total stays explicitly unavailable.

    Raises:
    ------
    ValueError
        If there are no scenario outcomes.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.reporting import plots
    >>> loan = sa.Exposure(id="A", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=1)
    >>> cases = [
    ...     sa.EclScenario(id="Base", weight="0.8", pd_schedule=[(0, 0), (1, 0.02)]),
    ...     sa.EclScenario(id="Stress", weight="0.2", pd_schedule=[(0, 0), (1, 0.08)]),
    ... ]
    >>> loss = sa.compute_ecl_weighted(loan, cases, "stage1")
    >>> len(plots.ecl_scenarios(loss, ax=Figure().subplots()).patches)
    4
    """
    cases = result.scenario_breakdown
    if not cases:
        raise ValueError("No ECL scenario outcomes")
    total = "unavailable" if result.ecl is None else f"{result.ecl:,.2f}"
    factor, suffix = _scale(
        v for case in cases if (loss := case.result) is not None for v in (loss.ecl, case.weighted_allowance)
    )
    ax = _axes(
        ax,
        title=f"{result.exposure_id} · Weighted ECL {total}",
        xlabel="Scenario and probability",
        ylabel=f"Loss ({result.currency}{suffix})",
    )
    _money_axis(ax, factor)
    labels = []
    for case in cases:
        label = f"{case.id}\n{case.weight:.1%}"
        if case.status != "measured":
            label += f" · {case.status.replace('_', ' ')}"
        labels.append(label)
    measured = [
        (i, loss.ecl, case.weighted_allowance) for i, case in enumerate(cases) if (loss := case.result) is not None
    ]
    if measured:
        ax.bar([i - 0.19 for i, _, _ in measured], [v for _, v, _ in measured], width=0.38, label="Standalone")
        ax.bar([i + 0.19 for i, _, _ in measured], [v for _, _, v in measured], width=0.38, label="Weighted")
        _legend(ax)
    ax.set_xticks(range(len(labels)), labels)
    ax.set_xlim(-0.5, len(labels) - 0.5)
    return ax


def recovery_waterfall(
    report: RecoveryWaterfallReport | RecoveryWaterfallResult,
    case: str | None = None,
    *,
    currency: str | None = None,
    ax: Axes | None = None,
) -> Axes:
    """Compare recovered amounts and shortfalls by tranche in payment priority order.

    Parameters
    ----------
    report : RecoveryWaterfallReport or RecoveryWaterfallResult
        Absolute-priority waterfall from ``statements_analytics.recovery_waterfall``
        in the report's currency, or the estate allocation from
        ``models.credit.recovery_waterfall.allocate_recovery``. All
        engine-identified fulcrum tranches retain their labels, including
        equal-ranking claims.
    case : str or None
        Exact valuation case name from the recovery specification. Required
        for a report; omit for an estate allocation, which has one case.
    currency : str or None
        Currency code for an estate allocation's label, such as "USD". The
        allocation carries no currency. A report uses its own currency.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Stacked recovered and shortfall amounts per claim. The most senior row
        appears first. Claims without a recovery percentage display "n/a".
        Amounts from one million read in millions or billions, as the axis
        label states.

    Raises:
    ------
    ValueError
        If the selected case has no matching claims, a report has no case,
        an allocation has a case, or the native table cannot be built.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.valuations.instruments import Bond
    >>> builder = ModelBuilder("issuer").periods("2025..2025", None).value("ebitda", [("2025", 100)])
    >>> bond = Bond.fixed("A", Money(400, "USD"), 0.06, date(2024, 1, 1), date(2029, 1, 1), "short_front", "USD-OIS")
    >>> model = builder.add_debt("A", bond).build()
    >>> spec = {
    ...     "summary_config": {"period": "2025", "ebitda_node": "ebitda"},
    ...     "cases": [{"name": "Stress", "valuation": {"kind": "ebitda_multiple", "multiple": 3.0}}],
    ... }
    >>> report = sa.recovery_waterfall(Evaluator().evaluate(model), model, spec)
    >>> plots.recovery_waterfall(report, "Stress", ax=Figure().subplots()).get_xlabel()
    'Claim (USD)'
    """
    from finstack_quant.models.credit.recovery_waterfall import RecoveryWaterfallResult

    if isinstance(report, RecoveryWaterfallResult):
        if case is not None:
            raise ValueError("An estate allocation has a single case; omit case.")
        allocations = report.allocations
        labels = [f"{a.id} · {a.recovery_rate:.1%}" for a in allocations]
        recovered = [a.total_recovery for a in allocations]
        shortfall = [a.deficiency for a in allocations]
        title, code = f"Recovery waterfall · estate {report.total_distributed:,.0f}", currency
    else:
        if case is None:
            raise ValueError("Choose a recovery case from the report.")
        rows = report.to_pandas()
        rows = rows[rows["case"] == case]
        labels = []
        for row, missing in zip(rows.itertuples(), rows["recovery_fraction"].isna(), strict=True):
            rate = "n/a" if missing else f"{row.recovery_fraction:.1%}"
            labels.append(f"{row.id} · {rate}" + (" · fulcrum" if row.is_fulcrum else ""))
        recovered, shortfall = rows["recovered"].tolist(), rows["shortfall"].tolist()
        title, code = f"Recovery waterfall · {case}", report.currency
    if not labels:
        raise ValueError(f"No tranche claims for recovery case {case!r}")
    factor, suffix = _scale(r + s for r, s in zip(recovered, shortfall, strict=True))
    unit = f"{code}{suffix}" if code else suffix.strip()
    ax = _axes(ax, title=title, xlabel=f"Claim ({unit})" if unit else "Claim", ylabel="Tranche", grid="x")
    _money_axis(ax, factor, axis="x")
    positions = range(len(labels))
    ax.barh(positions, recovered, color=_COBALT, label="Recovered")
    ax.barh(positions, shortfall, left=recovered, color=_ADVERSE, label="Shortfall")
    ax.set_yticks(positions, labels)
    ax.yaxis.set_inverted(True)
    ax.margins(x=0.05, y=0.25)
    _legend(ax)
    return ax


def lbo_exit_bridge(result: LboResult, *, ax: Axes | None = None) -> Axes:
    """Bridge buyout exit enterprise value to the signed common-equity residual.

    Parameters
    ----------
    result : LboResult
        Evaluation from ``evaluate_lbo`` in one transaction currency. Net debt
        and other senior claims are deductions. The signed residual is shown
        even when the sponsor receives zero under limited liability.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Waterfall in whole currency units with sponsor proceeds in the title.

    Raises:
    ------
    ValueError
        If the bridge mixes currencies.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.reporting import plots
    >>> from finstack_quant.statements import ModelBuilder
    >>> def usd(n):
    ...     return Money(n, "USD")
    >>> close = "2025-12-31"
    >>> builder = ModelBuilder("buyout").periods("2025..2026", "2025").currency("USD").source_snapshot("2025-close")
    >>> _ = builder.value_money("ebitda", [("2025", usd(100)), ("2026", usd(120))])
    >>> _ = builder.availability_dates("ebitda", [("2025", close)])
    >>> _ = builder.value_money("total_debt", [("2026", usd(440))]).value_money("cash", [("2026", usd(40))])
    >>> funding = sa.LboFunding(
    ...     date=close,
    ...     acquisition={"kind": "cash_free_debt_free"},
    ...     transaction_fees=usd(20),
    ...     closing_credits=usd(0),
    ...     debt=[sa.LboDebtFunding(name="term", cash_proceeds=usd(500), opening_face=usd(520))],
    ... )
    >>> request = sa.LboRequest(
    ...     cut=sa.StatementValuationCut(close, close, "USD"),
    ...     funding=funding,
    ...     exit_valuation_date="2026-12-31",
    ...     entry=sa.LboEarnings(node="ebitda", period="2025", multiple="8", basis="as_observed"),
    ...     exit=sa.LboEarnings(node="ebitda", period="2026", multiple="3", basis="as_observed"),
    ... )
    >>> result = sa.evaluate_lbo(builder.build(), request)
    >>> float(plots.lbo_exit_bridge(result, ax=Figure().subplots()).patches[-1].get_height())
    -40.0
    """
    bridge = result.exit
    enterprise, debt, claims = bridge.enterprise_value, bridge.net_debt, bridge.other_claims
    residual, proceeds = bridge.common_equity_residual, bridge.sponsor_proceeds
    if any(item.currency != enterprise.currency for item in (debt, claims, residual, proceeds)):
        raise ValueError("All exit bridge amounts must share a currency")
    factor, suffix = _scale([enterprise.amount, debt.amount, claims.amount, residual.amount])
    ax = _axes(
        ax,
        title=f"LBO exit · Sponsor proceeds {proceeds.amount:,.2f} {enterprise.currency}",
        xlabel="",
        ylabel=f"Value ({enterprise.currency}{suffix})",
    )
    _money_axis(ax, factor)
    return _waterfall(
        ax,
        ["Exit EV", "Net debt", "Other claims"],
        [enterprise.amount, -debt.amount, -claims.amount],
        ("Equity residual", residual.amount),
        opening=True,
    )


def relative_value(dimension: RelativeValueDimension, *, ax: Axes | None = None) -> Axes:
    """Plot the subject against its peers and the fitted relative-value relationship.

    Parameters
    ----------
    dimension : RelativeValueDimension
        One two-variable dimension of ``relative_value_report``. Coordinates
        retain the source metric units. Only paired observations are plotted.
        A dashed segment shows the subject's gap to its fitted value if available.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Peer scatter with the subject marked by a diamond. A line joins the
        engine's fitted values in x order when available.

    Raises:
    ------
    ValueError
        If the dimension has no x metric or no paired data.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.reporting import plots
    >>> def company(name, lev, spread):
    ...     return sa.CompanyMetrics(name, {"leverage": lev, "oas_bp": spread})
    >>> peers = [company("A", 1, 100), company("B", 2, 200), company("C", 3, 310)]
    >>> dim = {
    ...     "label": "OAS vs leverage",
    ...     "y_extractor": {"named": "oas_bp"},
    ...     "x_extractor": {"named": "leverage"},
    ...     "weight": 1,
    ... }
    >>> config = {"period_basis": "ltm", "dimensions": [dim], "multiples": []}
    >>> report = sa.relative_value_report(company("Target", 2.5, 300), peers, config)
    >>> ax = plots.relative_value(report.dimensions[0], ax=Figure().subplots())
    >>> ax.get_title()
    'OAS vs leverage'
    """
    points = dimension.points
    if not dimension.x or not points:
        raise ValueError(f"No paired observations for {dimension.label!r} ({dimension.excluded_reason or 'missing x'})")
    ax = _axes(
        ax, title=dimension.label, xlabel=next(iter(dimension.x.values())), ylabel=next(iter(dimension.y.values()))
    )
    peers = [p for p in points if not p.is_subject]
    if peers:
        ax.scatter([p.x for p in peers], [p.y for p in peers], label="Peers", color=_MUTED)
    fitted = sorted((p.x, p.fitted_y) for p in points if p.fitted_y is not None)
    if fitted:
        ax.plot([x for x, _ in fitted], [y for _, y in fitted], color=_INK, linewidth=1.3, label="Peer fit")
    for point in points:
        if point.is_subject:
            ax.scatter(point.x, point.y, color=_COBALT, marker="D", s=52, label=point.company_id, zorder=3)
            if point.fitted_y is not None:
                ax.vlines(point.x, point.fitted_y, point.y, color=_COBALT, linestyle="--")
    _legend(ax)
    return ax


def peer_multiples(report: RelativeValueReport, multiple: str, *, ax: Axes | None = None) -> Axes:
    """Compare a company's valuation multiple with individual peers and their quartile range.

    Parameters
    ----------
    report : RelativeValueReport
        Output of ``relative_value_report`` with a multiples table. Company
        rows retain their order, including repeated identifiers. All inputs
        must already use comparable units and the same period basis.
    multiple : str
        Exact column key in the report, for example ``"ev_ebitda"``. Values
        retain the native units of that column.
    ax : matplotlib.axes.Axes or None
        Destination axes. Omit to create a new figure.

    Returns:
    -------
    matplotlib.axes.Axes
        Horizontal dots by company with the peer median and interquartile
        range when reported. Missing values have labels without dots.

    Raises:
    ------
    ValueError
        If the requested column is absent or no company has a value.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.reporting import plots
    >>> def company(name, ev):
    ...     return sa.CompanyMetrics(name, {"enterprise_value": ev, "ebitda": 100})
    >>> config = {"period_basis": "ltm", "dimensions": [], "multiples": ["ev_ebitda"]}
    >>> report = sa.relative_value_report(company("Target", 1000), [company("A", 800), company("B", 1100)], config)
    >>> ax = plots.peer_multiples(report, "ev_ebitda", ax=Figure().subplots())
    >>> len(ax.get_yticklabels())
    3
    """
    index = next((i for i, col in enumerate(report.multiples) if col.multiple == multiple), None)
    if index is None:
        raise ValueError(f"No multiple {multiple!r} in the report")
    rows = [(company, company.values[index]) for company in report.companies]
    if not any(value is not None for _, value in rows):
        raise ValueError(f"No company has a value for {multiple!r}")
    basis = report.period_basis
    if basis in {"ltm", "ntm"}:
        basis = basis.upper()
    ax = _axes(ax, title=f"Trading multiples · {basis}", xlabel=multiple, ylabel="Company", grid="x")
    stats = report.multiples[index].peer_stats
    if stats is not None:
        ax.axvspan(stats.q1, stats.q3, alpha=0.12, color=_SECONDARY, label="Peer IQR")
        ax.axvline(stats.median, color=_SECONDARY, linestyle="--", label="Peer median")
    labels = []
    for i, (company, value) in enumerate(rows):
        labels.append(company.id if value is not None else f"{company.id} · n/a")
        if value is not None:
            marker, color = ("D", _COBALT) if company.is_subject else ("o", _MUTED)
            ax.plot(value, i, marker=marker, color=color)
    ax.set_yticks(range(len(labels)), labels)
    ax.yaxis.set_inverted(True)
    ax.margins(y=0.25)
    _legend(ax)
    return ax
