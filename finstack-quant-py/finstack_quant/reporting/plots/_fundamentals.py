"""Financial statement, borrower and capital structure diagnostics.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.statements import Evaluator, ModelBuilder
>>> model = ModelBuilder("forecast").periods("2026..2027").value("ebitda", [("2026", 45), ("2027", 55)])
>>> results = Evaluator().evaluate(model.build())
>>> ax = results.plot(["ebitda"], ax=Figure().subplots())
>>> [bar.get_height() for bar in ax.patches] == [45, 55]
True
"""

from __future__ import annotations

from collections.abc import Sequence
import json
from math import nan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import (
    _ADVERSE,
    _COBALT,
    _INK,
    _MUTED,
    _SECONDARY,
    _axes,
    _closing_dates,
    _font,
    _legend,
    _money_axis,
    _money_axis_drawn,
    _percent,
    _period_ticks,
    _scale,
    _unit,
    _waterfall,
)

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.statements import CapitalStructureCashflows, CheckReport, NormalizationResult, StatementResult
    from finstack_quant.statements_analytics import (
        CapitalStructureSummary,
        CreditAssessment,
        CreditContextReport,
        ScoreSeries,
        VarianceReport,
    )


class CheckReportPlots(_ObjectPlots):
    """Charts of a ``CheckReport``, reached as ``report.plot``.

    ``report.plot()`` counts the checks by outcome.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import ModelBuilder
    >>> from finstack_quant.statements_analytics import run_three_statement_checks
    >>> b = ModelBuilder("balance").periods("2026..2027").value("total_assets", [("2026", 85), ("2027", 95)])
    >>> report = run_three_statement_checks(b.build(), "full_snapshot")
    >>> panel = report.plot(ax=Figure().subplots())

    The assets-only case runs growth and finite-value checks. The three
    core reconciliations lack inputs. Six optional checks and the check for
    required cash, retained earnings and net income have no data to examine.
    The order is passed, failed, incomplete and unevaluated.

    >>> [bar.get_width() for bar in panel.patches] == [2, 0, 3, 7]
    True
    """

    __slots__ = ()
    _obj: CheckReport

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare check outcomes while keeping missing evidence distinct from failures.

        Each check has one outcome. Findings count individual issues and can exceed the
        number of checks.

        Parameters
        ----------
        ax : Axes or None
            Destination axes, or None for a new figure.

        Returns:
        -------
        Axes
            Counts for passed, failed, incomplete and unevaluated checks in that
            order, including zero counts. Use report.to_findings_table() to inspect
            the severity, affected nodes and materiality of individual findings.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable.
        ValueError
            If the check suite contains no checks.
        """
        report = self._obj
        if not report.total_checks:
            raise ValueError("The suite contains no checks.")
        # The report summary distinguishes all four outcomes, including unexecuted checks.
        summary = json.loads(report.to_json())["summary"]
        labels = ["Passed", "Failed", "Incomplete", "Unevaluated"]
        counts = [summary[name.lower()] for name in labels]
        ax = _axes(ax, title="Statement checks", xlabel="Number of checks", ylabel="", grid="x")
        bars = ax.barh(labels, counts, color=[_COBALT, _ADVERSE, _SECONDARY, _MUTED], height=0.66)
        ax.bar_label(bars, padding=4, color=_INK, fontfamily=_font(mono=True))
        ax.yaxis.set_inverted(True)
        ax.margins(x=0.12)
        from matplotlib.ticker import MaxNLocator

        ax.xaxis.set_major_locator(MaxNLocator(integer=True))
        return ax


class StatementResultPlots(_ObjectPlots):
    """Charts of a ``StatementResult``, reached as ``result.plot``.

    ``result.plot(nodes)`` compares statement lines across the fiscal periods.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> b = ModelBuilder("issuer").periods("2025..2026", "2025")
    >>> _ = b.value("margin", [("2025", 0.15), ("2026", 0.17)])
    >>> result = Evaluator().evaluate(b.build())
    >>> ax = result.plot(["margin"], percent=True, ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist()
    [0.15, 0.17]
    """

    __slots__ = ()
    _obj: StatementResult

    def __call__(
        self, nodes: Sequence[str], *, percent: bool = False, unit: str | None = None, ax: Axes | None = None
    ) -> Axes:
        """Compare statement lines across the model's fiscal periods.

        A divider marks the first forecast period when both actual and forecast periods
        exist.

        Parameters
        ----------
        nodes : sequence of str
            Distinct node identifiers in display order. Select amounts in the same
            currency or scalar nodes in a common unit. Missing cells leave gaps.
        percent : bool
            False draws grouped bars. True draws lines for decimal margins, growth
            rates or other scalar fractions, with 0.15 shown as 15%.
        unit : str or None
            Vertical axis label naming the values' unit, such as "USD millions"
            for a model entered in millions or "Multiple (x)". A supplied label
            keeps the ticks unscaled. Defaults to the nodes' currency, "Rate"
            for percentages or "Value".
        ax : Axes or None
            Destination panel. Omit to create a figure.

        Returns:
        -------
        Axes
            Selected series with original fiscal labels and their common unit.
            Ticks carry thousands separators. Without unit, monetary nodes from
            one million read in millions or billions, as the axis label states.

        Raises:
        ------
        ValueError
            If the selection is empty, repeats a node, has an unknown or entirely
            missing node, mixes currencies or scalar and monetary cells, or asks
            to display an amount as a percentage.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        if isinstance(nodes, str) or not nodes or len(set(nodes)) != len(nodes):
            raise ValueError("Select a nonempty sequence of distinct statement nodes.")
        timeline = result.periods
        labels = [str(p.id) for p in timeline]
        series: dict[str, list[float]] = {}
        units: set[str | None] = set()
        for node in nodes:
            values = [result.get(node, label) for label in labels]
            if all(v is None for v in values):
                raise ValueError(f"No observed or forecast value for node {node!r}.")
            for label, value in zip(labels, values, strict=True):
                if value is not None:
                    money = result.get_money(node, label)
                    units.add(str(money.currency) if money is not None else None)
            series[node] = [nan if v is None else v for v in values]
        if len(units) != 1:
            raise ValueError("Select statement nodes in a common currency or only scalar nodes.")
        currency = units.pop()
        if currency and percent:
            raise ValueError("Only scalar fractions can be shown as percentages.")
        factor, suffix = _scale(v for values in series.values() for v in values) if currency and not unit else (1.0, "")
        default = f"{currency}{suffix}" if currency else "Rate" if percent else "Value"
        ax = _axes(ax, title="Statement trends", xlabel="Fiscal period", ylabel=unit or default)
        width = 0.8 / len(nodes)
        for i, (name, values) in enumerate(series.items()):
            if percent:
                ax.plot(range(len(values)), values, marker="o", label=name)
            else:
                offset = (i - (len(nodes) - 1) / 2) * width
                ax.bar([j + offset for j in range(len(values))], values, width=width, label=name)
        if percent:
            _percent(ax)
        else:
            _money_axis(ax, factor)
            ax.axhline(0, color=_MUTED, linewidth=0.8)
        if timeline[0].is_actual and not timeline[-1].is_actual:
            boundary = next(i for i, p in enumerate(timeline) if not p.is_actual)
            ax.axvline(boundary - 0.5, color=_MUTED, linestyle="--", linewidth=1, label="Forecast begins")
        _period_ticks(ax, labels)
        _legend(ax)
        return ax


class VarianceReportPlots(_ObjectPlots):
    """Charts of a ``VarianceReport``, reached as ``report.plot``.

    ``report.plot(metric)`` shows how one metric differs from the baseline in each
    period.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import VarianceConfig, run_variance
    >>> def case(value):
    ...     model = ModelBuilder("sales").periods("2025..2025").value("sales", [("2025", value)])
    ...     return Evaluator().evaluate(model.build())
    >>> report = run_variance(case(100), case(95), VarianceConfig("Plan", "Actual", ["sales"], ["2025"]))
    >>> ax = report.plot("sales", ax=Figure().subplots())
    >>> float(ax.patches[0].get_height())
    -5.0
    """

    __slots__ = ()
    _obj: VarianceReport

    def __call__(self, metric: str, *, percent: bool = False, ax: Axes | None = None) -> Axes:
        """Show the signed difference between a comparison case and its baseline.

        The chart keeps the order of the requested fiscal periods.

        Parameters
        ----------
        metric : str
            Exact metric identifier to select from the report.
        percent : bool
            False displays comparison minus baseline in native units. True uses
            the reported variance fraction. An undefined fraction is marked N/A.
        ax : Axes or None
            Existing panel. Omit to create a figure.

        Returns:
        -------
        Axes
            A zero-centered comparison with the two scenario names in the title.

        Raises:
        ------
        ValueError
            If the metric is absent, periods repeat or no values are available.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        variance = self._obj
        rows = [row for row in variance.rows if row.metric == metric]
        labels = [row.period for row in rows]
        if len(set(labels)) != len(labels):
            raise ValueError(f"Duplicate periods for {metric!r}.")
        values = [row.variance_fraction if percent else row.abs_var for row in rows]
        if not any(value is not None for value in values):
            raise ValueError(f"No available variance for {metric!r}.")
        title = f"{metric} · {variance.comparison_label} - {variance.baseline_label}"
        ax = _axes(ax, title=title, xlabel="Fiscal period", ylabel="Variance / baseline" if percent else "Variance")
        ax.bar(range(len(labels)), [nan if v is None else v for v in values], width=0.7)
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        for i, value in enumerate(values):
            if value is None:
                ax.update_datalim([(i, 0)])
                ax.text(i, 0, "N/A", ha="center", va="bottom", fontsize=8, color=_INK)
        if percent:
            _percent(ax)
        else:
            _money_axis(ax, 1.0)
        _period_ticks(ax, labels)
        return ax


class NormalizationResultPlots(_ObjectPlots):
    """Charts of a ``NormalizationResult``, reached as ``result.plot``.

    ``result.plot()`` bridges the reported value to the adjusted value.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import NormalizationResult
    >>> result = NormalizationResult.from_json(
    ...     '{"value_type":{"type":"scalar"},"period":"2025Q1","base_value":10.0,"final_value":12.0,'
    ...     '"adjustments":[{"adjustment_id":"a","name":"Restructuring","raw_amount":3.0,'
    ...     '"capped_amount":2.0,"is_capped":true,"adjusted_value":12.0}]}'
    ... )
    >>> ax = result.plot(unit="USD m", ax=Figure().subplots())
    >>> [t.get_text() for t in ax.get_xticklabels()], ax.get_ylabel()
    (['Reported', 'Restructuring', 'Adjusted'], 'Value (USD m)')
    """

    __slots__ = ()
    _obj: NormalizationResult

    def __call__(self, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
        """Bridge one period's reported value to the adjusted value through each applied add-back.

        Each step is the engine's capped amount, so a capped add-back shows what was
        allowed, not what was asked. The final bar is the engine's adjusted value.

        Parameters
        ----------
        unit : str or None
            Unit of the values as the label should show it, such as "USD m" for
            a model entered in millions. Keeps the values unscaled. Defaults to
            the result's currency, with amounts from one million in millions or
            billions, or "Value" for a scalar target.
        ax : Axes or None
            Destination panel. Omit to create a figure.

        Returns:
        -------
        Axes
            Waterfall from the reported value through the add-backs in
            configuration order to the adjusted value, titled with the period.

        Raises:
        ------
        ValueError
            If the period has no adjusted value; the message gives the engine's reason.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        result = self._obj
        base, final = result.base_value, result.final_value
        if base is None or final is None:
            raise ValueError(f"No adjusted value for {result.period}: {result.unavailable}")
        labels = ["Reported", *(a.name for a in result.adjustments)]
        values = [base, *(a.capped_amount for a in result.adjustments)]
        if result.currency:
            factor, shown = _unit([*values, final], result.currency, unit)
        else:
            factor, shown = 1.0, unit or ""
        ylabel = f"Value ({shown})" if shown else "Value"
        ax = _axes(ax, title=f"Normalization · {result.period}", xlabel="", ylabel=ylabel)
        _money_axis(ax, factor)
        return _waterfall(ax, labels, values, ("Adjusted", final), opening=True)


class CapitalStructureCashflowsPlots(_ObjectPlots):
    """Charts of a ``CapitalStructureCashflows``, reached as ``flows.plot``.

    ``flows.plot()`` stacks each period's interest, principal and equity distribution.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder, WaterfallSpec
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("A")
    ...     .notional(Money(100.0, "USD"))
    ...     .issue_date(date(2025, 1, 1))
    ...     .maturity(date(2025, 12, 31))
    ...     .discount_curve_id("OIS")
    ...     .build()
    ... )
    >>> builder = ModelBuilder("issuer").periods("2025Q1..Q4", None)
    >>> _ = builder.value("cash", [(q, 30.0) for q in ("2025Q1", "2025Q2", "2025Q3", "2025Q4")])
    >>> spec = WaterfallSpec(
    ...     priority_of_payments=["fees", "interest", "amortization", "equity"], available_cash_node="cash"
    ... )
    >>> _ = builder.add_debt("A", bond).waterfall(spec)
    >>> flows = Evaluator().evaluate(builder.build()).cs_cashflows
    >>> ax = flows.plot(ax=Figure().subplots())
    >>> [t.get_text() for t in ax.get_xticklabels()], ax.get_ylabel()
    (['2025Q1', '2025Q2', '2025Q3', '2025Q4'], 'Amount (USD)')
    """

    __slots__ = ()
    _obj: CapitalStructureCashflows

    def __call__(self, *, unit: str | None = None, ax: Axes | None = None) -> Axes:
        """Stack each period's cash interest, principal and equity distribution, with principal left unpaid.

        Bars read the consolidated totals in the reporting currency: cash interest,
        principal paid, any call premium paid on prepayments and the waterfall's equity
        distribution. Principal due and unpaid (arrears) sits hatched on top.

        Parameters
        ----------
        unit : str or None
            Unit of the amounts as the label should show it, such as "USD m" for
            a model entered in millions. Keeps the values unscaled. Defaults to
            the reporting currency, with amounts from one million in millions or
            billions.
        ax : Axes or None
            Destination panel. Omit to create a figure. Panels for two cases
            compare on shared axes.

        Returns:
        -------
        Axes
            Stacked bars by reporting period in the result's period order.

        Raises:
        ------
        ValueError
            If the cashflows have no periods or no reporting currency.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        cashflows = self._obj
        periods, currency = cashflows.periods, cashflows.reporting_currency
        if not periods or currency is None:
            raise ValueError("Expected periods consolidated in one reporting currency.")
        equity = cashflows.equity_distribution
        paid = {
            "Interest": [cashflows.get_component("interest_expense_cash", "total", p) for p in periods],
            "Principal": [cashflows.get_component("principal_payment", "total", p) for p in periods],
            "Prepayment premium": [cashflows.get_component("prepayment_premium", "total", p) for p in periods],
            "Equity": [equity[p].amount if p in equity else 0.0 for p in periods],
        }
        if not any(paid["Prepayment premium"]):
            del paid["Prepayment premium"]
        unpaid = [cashflows.get_component("principal_arrears", "total", p) for p in periods]
        ylabel = f"Amount ({unit or currency})"
        ax = _axes(ax, title="Capital structure cashflows", xlabel="Period", ylabel=ylabel)
        x = range(len(periods))
        # Only the stack offsets are graphical; every segment is an engine amount.
        bottom = [0.0] * len(periods)
        for label, values in paid.items():
            ax.bar(x, values, bottom=bottom, width=0.7, label=label)
            bottom = [b + v for b, v in zip(bottom, values, strict=True)]
        if any(unpaid):
            # Periods with nothing unpaid draw no outline.
            unpaid = [value or nan for value in unpaid]
            ax.bar(
                x,
                unpaid,
                bottom=bottom,
                width=0.7,
                fill=False,
                hatch="//",
                edgecolor=_ADVERSE,
                label="Principal unpaid",
            )
        if unit:
            _money_axis(ax, 1.0)
        else:
            _money_axis_drawn(ax, ylabel)
        _period_ticks(ax, list(periods))
        _legend(ax)
        return ax


class CreditAssessmentPlots(_ObjectPlots):
    """Charts of a ``CreditAssessment``, reached as ``assessment.plot``.

    ``assessment.plot()`` compares trailing leverage and interest coverage over time.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import credit_assessment
    >>> b = ModelBuilder("issuer").periods("2025..2025")
    >>> _ = b.value("total_debt", [("2025", 200)]).value("ebitda", [("2025", 50)])
    >>> assessment = credit_assessment(Evaluator().evaluate(b.build()), "2025")
    >>> ax = assessment.plot(ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist()
    [4.0]
    """

    __slots__ = ()
    _obj: CreditAssessment

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare trailing leverage and interest coverage multiples over time.

        Gross and net debt use trailing EBITDA. The engine reports total and cash
        interest coverage separately. For EBITDA less CapEx it divides by trailing cash
        interest if the model has a cash_interest node, otherwise by trailing
        interest_expense. Incomplete windows remain gaps.

        Parameters
        ----------
        ax : Axes or None
            Destination panel. Omit to create a figure.

        Returns:
        -------
        Axes
            Multiples in turns. Lines without any reported value are omitted.

        Raises:
        ------
        ValueError
            If there are no reported leverage or coverage multiples.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        assessment = self._obj
        points = assessment.series
        multiples = {
            "Gross leverage": [p.leverage_ratio for p in points],
            "Net leverage": [p.net_leverage for p in points],
            "Interest coverage": [p.interest_coverage for p in points],
            "Cash interest coverage": [p.cash_interest_coverage for p in points],
            "After CapEx coverage": [p.ebitda_less_capex_coverage for p in points],
        }
        available = {label: values for label, values in multiples.items() if any(v is not None for v in values)}
        if not available:
            raise ValueError("No leverage or coverage multiples available through this period.")
        ax = _axes(ax, title="Leverage and coverage", xlabel="Fiscal period", ylabel="Multiple (x)")
        for label, values in available.items():
            ax.plot(range(len(points)), [nan if v is None else v for v in values], marker="o", label=label)
        _period_ticks(ax, [p.period for p in points])
        ax.margins(y=0.2)
        _legend(ax)
        return ax


class CreditContextReportPlots(_ObjectPlots):
    """Charts of a ``CreditContextReport``, reached as ``report.plot``.

    ``report.plot()`` follows the borrowing's cash debt service coverage, and
    ``report.plot(measure)`` another reported ratio.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import CreditContextSpec, evaluate_credit_context
    >>> from finstack_quant.valuations.instruments import Bond
    >>> b = ModelBuilder("issuer").periods("2025..2025").currency("USD").source_snapshot("plan")
    >>> _ = b.value_money("cfads", [("2025", Money(50, "USD"))])
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("A")
    ...     .notional(Money(500, "USD"))
    ...     .issue_date(date(2024, 1, 1))
    ...     .maturity(date(2029, 1, 1))
    ...     .discount_curve_id("OIS")
    ...     .build()
    ... )
    >>> _ = b.add_debt("A", bond)
    >>> result = Evaluator().evaluate_with_market(b.build(), MarketContext(), "2024-12-31", "2024-12-31")
    >>> spec = CreditContextSpec(
    ...     borrowing_id="A",
    ...     run_id=result.provenance["run_id"],
    ...     currency="USD",
    ...     periods=["2025"],
    ...     measures=["cash_dscr"],
    ...     cfads_node="cfads",
    ...     reference_values=[],
    ... )
    >>> report = evaluate_credit_context(result, spec)
    >>> ax = report.plot(ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist() == [report.rows[0].ratio]
    True
    """

    __slots__ = ()
    _obj: CreditContextReport

    def __call__(self, measure: str = "cash_dscr", *, ax: Axes | None = None) -> Axes:
        """Follow a single borrowing's debt service, interest coverage or collateral ratio.

        Dates are the closing dates of the selected measure's rows. Unmeasured periods
        leave gaps.

        Parameters
        ----------
        measure : str
            Use "cash_dscr" (default), "cash_and_pik_dscr", "cash_dscr_with_fees"
            or "interest_coverage" for multiples. "loan_to_value" and
            "debt_to_enterprise_value" display decimal ratios as percentages.
        ax : Axes or None
            Existing axes for comparing the same measure across borrowings.
            Omit to create a figure.

        Returns:
        -------
        Axes
            The dated ratio in its reported units, labeled by borrowing.

        Raises:
        ------
        ValueError
            If the measure has no usable observations in this report.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        import numpy as np

        report = self._obj
        points = sorted((row for row in report.rows if row.measure == measure), key=lambda row: row.date)
        if not any(row.ratio is not None for row in points):
            raise ValueError(f"No available {measure!r} ratios for {report.borrowing_id!r}.")
        percent = measure in {"loan_to_value", "debt_to_enterprise_value"}
        label = measure.replace("_", " ").title().replace("Dscr", "DSCR").replace("Pik", "PIK")
        ax = _axes(ax, title=label, xlabel="Period end", ylabel="Ratio" if percent else "Multiple (x)")
        dates = np.asarray([row.date for row in points], dtype="datetime64[D]")
        ax.plot(
            dates,
            [nan if row.ratio is None else row.ratio for row in points],
            marker="o",
            label=report.borrowing_id,
        )
        _closing_dates(ax, dates)
        if percent:
            _percent(ax)
        _legend(ax)
        return ax


class CapitalStructureSummaryPlots(_ObjectPlots):
    """Charts of a ``CapitalStructureSummary``, reached as ``summary.plot``.

    ``summary.plot()`` shows debt outstanding by maturity year, and
    ``summary.plot(scheduled=True)`` the scheduled principal payments.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import capital_structure_summary
    >>> from finstack_quant.valuations.instruments import Bond
    >>> b = ModelBuilder("issuer").periods("2025..2025").value("ebitda", [("2025", 100)])
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("A")
    ...     .notional(Money(500, "USD"))
    ...     .issue_date(date(2024, 1, 1))
    ...     .maturity(date(2029, 1, 1))
    ...     .discount_curve_id("OIS")
    ...     .build()
    ... )
    >>> _ = b.add_debt("A", bond)
    >>> model = b.build()
    >>> summary = capital_structure_summary(
    ...     Evaluator().evaluate(model), model, {"period": "2025", "ebitda_node": "ebitda"}
    ... )
    >>> ax = summary.plot(ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Principal (USD)'
    """

    __slots__ = ()
    _obj: CapitalStructureSummary

    def __call__(self, *, scheduled: bool = False, ax: Axes | None = None) -> Axes:
        """Show debt outstanding by maturity year or scheduled principal payments.

        Annual buckets are in the reporting currency and exclude hedges and zero
        balances.

        Parameters
        ----------
        scheduled : bool
            False assigns each outstanding balance to the year of final maturity.
            True uses the amortization-aware principal schedule including bullets.
        ax : Axes or None
            Existing axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Annual bars in the summary currency, preserving gaps between calendar
            years. Amounts from one million read in millions or billions, as the
            axis label states.

        Raises:
        ------
        ValueError
            If the requested maturity schedule is empty or mixes currencies.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        summary = self._obj
        buckets = summary.scheduled_maturity_wall if scheduled else summary.maturity_wall
        if not buckets or any(str(b.amount.currency) != summary.currency for b in buckets):
            raise ValueError("Expected nonempty maturity buckets in the summary currency.")
        title = "Scheduled principal" if scheduled else "Debt by final maturity"
        factor, suffix = _scale(b.amount.amount for b in buckets)
        ax = _axes(
            ax, title=f"{title} · {summary.as_of}", xlabel="Year", ylabel=f"Principal ({summary.currency}{suffix})"
        )
        _money_axis(ax, factor)
        years = [b.year for b in buckets]
        ax.bar(years, [b.amount.amount for b in buckets], width=0.7)
        ax.set_xticks(years[:: max(1, (len(years) + 9) // 10)])
        return ax


class ScoreSeriesPlots(_ObjectPlots):
    """Follow one credit model's scores and reported risk zones over time.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.credit import scoring
    >>> from finstack_quant.statements_analytics import ScoreSeries
    >>> inputs = scoring.ZmijewskiInput(
    ...     net_income_to_total_assets=0.05,
    ...     total_debt_to_total_assets=0.5,
    ...     current_assets_to_current_liabilities=1.5,
    ... )
    >>> score = scoring.zmijewski_score(inputs)
    >>> ax = ScoreSeries(["2025"], [score]).plot(ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist() == [score.score]
    True
    """

    __slots__ = ()
    _obj: ScoreSeries

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Draw model-specific raw scores and risk zones in fiscal period order.

        Parameters
        ----------
        ax : Axes or None
            Existing panel. Omit to create a figure.

        Returns:
        -------
        Axes
            Raw score path with safe, grey and distress markers only for Altman models.

        Raises:
        ------
        ValueError
            The series is empty or combines scores from different models.
        ModuleNotFoundError
            Matplotlib is unavailable.
        """
        scores = self._obj.scores
        if not scores:
            raise ValueError("Provide at least one credit score.")
        if len({s.model for s in scores}) != 1:
            raise ValueError("Select scores from a single model to keep the scale consistent.")
        ax = _axes(ax, title=scores[0].model, xlabel="Fiscal period", ylabel="Raw score")
        ax.plot(range(len(scores)), [s.score for s in scores], color=_MUTED)
        for zone, color, marker in (("safe", _COBALT, "o"), ("grey", _MUTED, "s"), ("distress", _ADVERSE, "X")):
            positions = [i for i, score in enumerate(scores) if score.zone == zone]
            if positions:
                ax.scatter(
                    positions,
                    [scores[i].score for i in positions],
                    marker=marker,
                    color=color,
                    label=zone.title(),
                    zorder=3,
                )
        _period_ticks(ax, self._obj.periods)
        _legend(ax)
        return ax
