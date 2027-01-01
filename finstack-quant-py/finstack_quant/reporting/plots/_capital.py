"""Inspect credit losses, recovery, exit value and comparable companies.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import statements_analytics as sa
>>> loan = sa.Exposure(id="A", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=2)
>>> loss = sa.compute_ecl(loan, [(2, 0.06)], "stage2")
>>> loss.plot.profile(ax=Figure().subplots()).get_xlabel()
'Years from measurement'
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _ADVERSE, _COBALT, _INK, _MUTED, _SECONDARY, _axes, _legend, _money_axis, _scale, _waterfall

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.models.credit.entity_recovery import EntityRecovery
    from finstack_quant.statements_analytics import (
        LboResult,
        RecoveryWaterfallReport,
        RelativeValueDimension,
        RelativeValueReport,
        WeightedEclResult,
    )


class WeightedEclResultPlots(_ObjectPlots):
    """Charts of a ``WeightedEclResult``, reached as ``result.plot``.

    ``result.plot()`` compares each scenario's loss with its weighted allowance, and
    ``result.plot.profile()`` shows one scenario's loss by time bucket.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> loan = sa.Exposure(id="A", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=1)
    >>> cases = [
    ...     sa.EclScenario(id="Base", weight="0.8", pd_schedule=[(0, 0), (1, 0.02)]),
    ...     sa.EclScenario(id="Stress", weight="0.2", pd_schedule=[(0, 0), (1, 0.08)]),
    ... ]
    >>> loss = sa.compute_ecl_weighted(loan, cases, "stage1")
    >>> len(loss.plot(ax=Figure().subplots()).patches)
    4
    """

    __slots__ = ()
    _obj: WeightedEclResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare standalone losses with their probability-weighted allowance contributions.

        The result comes from ``compute_ecl_weighted`` in stage 1 or 2. Scenario weights
        are decimal probabilities. Amounts are in the result's ``currency``, which labels
        the axis.

        Parameters
        ----------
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
        """
        result = self._obj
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

    def profile(self, *, scenario: str | None = None, ax: Axes | None = None) -> Axes:
        """Plot each time bucket's contribution to expected credit loss before scenario weighting.

        Bucket heights are discounted losses in the result's ``currency`` for that
        interval, with no annualization. The last interval may be shorter.

        Parameters
        ----------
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
        >>> loan = sa.Exposure(id="A", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=2)
        >>> loss = sa.compute_ecl(loan, [(2, 0.06)], "stage2")
        >>> ax = loss.plot.profile(ax=Figure().subplots())
        >>> len(ax.patches[0].get_data().values)
        8
        """
        result = self._obj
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


def _recovery(
    title: str, labels: list[str], recovered: list[float], shortfall: list[float], currency: str | None, ax: Axes | None
) -> Axes:
    factor, suffix = _scale(r + s for r, s in zip(recovered, shortfall, strict=True))
    unit = f"{currency}{suffix}" if currency else suffix.strip()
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


class RecoveryWaterfallReportPlots(_ObjectPlots):
    """Charts of a ``RecoveryWaterfallReport``, reached as ``report.plot``.

    ``report.plot(case)`` compares recoveries and shortfalls by tranche in one
    valuation case.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.valuations.instruments import Bond
    >>> builder = ModelBuilder("issuer").periods("2025..2025", None).value("ebitda", [("2025", 100)])
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("A")
    ...     .notional(Money(400, "USD"))
    ...     .issue_date(date(2024, 1, 1))
    ...     .maturity(date(2029, 1, 1))
    ...     .discount_curve_id("USD-OIS")
    ...     .build()
    ... )
    >>> model = builder.add_debt("A", bond).build()
    >>> spec = {
    ...     "summary_config": {"period": "2025", "ebitda_node": "ebitda"},
    ...     "cases": [{"name": "Stress", "valuation": {"kind": "ebitda_multiple", "multiple": 3.0}}],
    ... }
    >>> report = sa.recovery_waterfall(Evaluator().evaluate(model), model, spec)
    >>> report.plot("Stress", ax=Figure().subplots()).get_xlabel()
    'Claim (USD)'
    """

    __slots__ = ()
    _obj: RecoveryWaterfallReport

    def __call__(self, case: str, *, ax: Axes | None = None) -> Axes:
        """Compare recovered amounts and shortfalls by tranche in payment priority order.

        Recoveries follow absolute priority in the report's currency. All
        engine-identified fulcrum tranches retain their labels, including
        equal-ranking claims.

        Parameters
        ----------
        case : str
            Exact valuation case name from the recovery specification.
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
            If the selected case has no matching claims or the native table cannot
            be built.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        report = self._obj
        rows = report.to_pandas()
        rows = rows[rows["case"] == case]
        if rows.empty:
            raise ValueError(f"No tranche claims for recovery case {case!r}")
        labels = []
        for row, missing in zip(rows.itertuples(), rows["recovery_fraction"].isna(), strict=True):
            rate = "n/a" if missing else f"{row.recovery_fraction:.1%}"
            labels.append(f"{row.id} · {rate}" + (" · fulcrum" if row.is_fulcrum else ""))
        recovered, shortfall = rows["recovered"].tolist(), rows["shortfall"].tolist()
        return _recovery(f"Recovery waterfall · {case}", labels, recovered, shortfall, report.currency, ax)


class EntityRecoveryPlots(_ObjectPlots):
    """Charts of an ``EntityRecovery``, reached as ``result.plot``.

    ``result.plot()`` compares recoveries and shortfalls by claim.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.credit.entity_recovery import entity_recovery
    >>> usd = lambda amount: {"amount": str(amount), "currency": "USD"}
    >>> result = entity_recovery({
    ...     "entities": [{"id": "Borrower", "assets": usd(40)}],
    ...     "claims": [{"id": "loan", "amount": usd(100), "obligors": [{"entity": "Borrower", "rank": 1}]}],
    ... })
    >>> ax = result.plot(ax=Figure().subplots())
    >>> [float(bar.get_width()) for bar in ax.patches]
    [40.0, 60.0]
    """

    __slots__ = ()
    _obj: EntityRecovery

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare recovered amounts and shortfalls by claim, in input order.

        Parameters
        ----------
        ax : matplotlib.axes.Axes or None
            Destination axes. Omit to create a new figure.

        Returns:
        -------
        matplotlib.axes.Axes
            Stacked recovered and shortfall amounts per claim, titled with the
            distributable value. Amounts from one million read in millions or
            billions, as the axis label states.

        Raises:
        ------
        ValueError
            If the result has no claims.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        value = self._obj.distributable_value
        table = self._obj.to_arrow().to_dict()
        if not table["id"]:
            raise ValueError("The result has no claims.")
        labels = [
            claim if rate is None else f"{claim} · {rate:.1%}"
            for claim, rate in zip(table["id"], table["recovery_rate"], strict=True)
        ]
        return _recovery(
            f"Recovery by claim · value {value.amount:,.0f}",
            labels,
            table["recovered"],
            table["shortfall"],
            str(value.currency),
            ax,
        )


class LboResultPlots(_ObjectPlots):
    """Charts of an ``LboResult``, reached as ``result.plot``.

    ``result.plot()`` bridges exit enterprise value to the common-equity residual.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> from finstack_quant.core.money import Money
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
    >>> float(result.plot(ax=Figure().subplots()).patches[-1].get_height())
    -40.0
    """

    __slots__ = ()
    _obj: LboResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Bridge buyout exit enterprise value to the signed common-equity residual.

        Net debt and other senior claims are deductions. The signed residual is shown
        even when the sponsor receives zero under limited liability.

        Parameters
        ----------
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
        """
        result = self._obj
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


class RelativeValueDimensionPlots(_ObjectPlots):
    """Charts of a ``RelativeValueDimension``, reached as ``dimension.plot``.

    ``dimension.plot()`` places the subject against its peers and the fitted line.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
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
    >>> ax = report.dimensions[0].plot(ax=Figure().subplots())
    >>> ax.get_title()
    'OAS vs leverage'
    """

    __slots__ = ()
    _obj: RelativeValueDimension

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Plot the subject against its peers and the fitted relative-value relationship.

        Coordinates retain the source metric units. Only paired observations are plotted.
        A dashed segment shows the subject's gap to its fitted value if available.

        Parameters
        ----------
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
        """
        dimension = self._obj
        points = dimension.points
        if not dimension.x or not points:
            raise ValueError(
                f"No paired observations for {dimension.label!r} ({dimension.excluded_reason or 'missing x'})"
            )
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


class RelativeValueReportPlots(_ObjectPlots):
    """Charts of a ``RelativeValueReport``, reached as ``report.plot``.

    ``report.plot(multiple)`` compares one valuation multiple across companies.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import statements_analytics as sa
    >>> def company(name, ev):
    ...     return sa.CompanyMetrics(name, {"enterprise_value": ev, "ebitda": 100})
    >>> config = {"period_basis": "ltm", "dimensions": [], "multiples": ["ev_ebitda"]}
    >>> report = sa.relative_value_report(company("Target", 1000), [company("A", 800), company("B", 1100)], config)
    >>> ax = report.plot("ev_ebitda", ax=Figure().subplots())
    >>> len(ax.get_yticklabels())
    3
    """

    __slots__ = ()
    _obj: RelativeValueReport

    def __call__(self, multiple: str, *, ax: Axes | None = None) -> Axes:
        """Compare a company's valuation multiple with individual peers and their quartile range.

        Company rows retain their order, including repeated identifiers. All inputs must
        already use comparable units and the same period basis.

        Parameters
        ----------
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
        """
        report = self._obj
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
