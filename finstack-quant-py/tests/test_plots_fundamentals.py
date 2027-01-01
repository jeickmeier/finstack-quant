"""Charted borrower, statement and covenant values must match native results."""

from __future__ import annotations

from datetime import date

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.markers import MarkerStyle
from matplotlib.ticker import PercentFormatter
import numpy as np
import pandas as pd
import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.covenants import (
    Covenant,
    CovenantEngine,
    CovenantForecastConfig,
    CovenantSpec,
    CovenantType,
    SpringingCondition,
    ThresholdSchedule,
    forecast_covenant,
)
from finstack_quant.reporting import plots
from finstack_quant.statements import Evaluator, ModelBuilder, MonteCarloConfig, StatementResult
from finstack_quant.statements_analytics import (
    CreditContextSpec,
    ScoreSeries,
    StatementCovenantSpec,
    VarianceConfig,
    assess_statement_covenants,
    capital_structure_summary,
    credit_assessment,
    evaluate_credit_context,
    run_variance,
)
from tests._bond_factory import make_fixed_bond


def test_statement_amounts_margins_and_forecast_boundary() -> None:
    builder = ModelBuilder("issuer").periods("2025..2027", "2025")
    builder.value_money("sales", [("2025", Money(110, "USD")), ("2027", Money(90, "USD"))])
    builder.value_money("overseas", [("2025", Money(40, "EUR"))])
    builder.value("margin", [("2025", 0.15), ("2027", 0.08)])
    result = Evaluator().evaluate(builder.build())
    fig = Figure()
    left, right = fig.subplots(1, 2)
    assert result.plot(["sales"], ax=left) is left
    np.testing.assert_allclose([p.get_height() for p in left.patches], [110, np.nan, 90])
    assert left.get_ylabel() == "USD"
    assert [tick.get_text() for tick in left.get_xticklabels()] == ["2025", "2026", "2027"]
    result.plot(["margin"], percent=True, ax=right)
    assert isinstance(right.yaxis.get_major_formatter(), PercentFormatter)
    np.testing.assert_allclose(right.lines[0].get_ydata(), [0.15, np.nan, 0.08])
    np.testing.assert_array_equal(right.lines[1].get_xdata(), [0.5, 0.5])
    FigureCanvasAgg(fig).draw()
    for nodes in ([], ["sales", "sales"], ["absent"], ["sales", "overseas"], ["sales", "margin"]):
        with pytest.raises(ValueError, match=r"Select|No observed"):
            result.plot(nodes, ax=left)
    with pytest.raises(ValueError, match="scalar fractions"):
        result.plot(["sales"], percent=True, ax=right)


def test_variance_distinguishes_zero_from_undefined() -> None:
    def case(amount: float) -> StatementResult:
        builder = ModelBuilder("case").periods("2025..2027")
        builder.value("ebitda", [("2025", 0), ("2026", amount), ("2027", 60)])
        return Evaluator().evaluate(builder.build())

    config = VarianceConfig("Plan", "Actual", ["ebitda"], ["2025", "2026", "2027"])
    report = run_variance(case(100), case(70), config)
    first, second = Figure().subplots(1, 2)
    report.plot("ebitda", ax=first)
    np.testing.assert_allclose([p.get_height() for p in first.patches], [row.abs_var for row in report.rows])
    report.plot("ebitda", percent=True, ax=second)
    np.testing.assert_allclose([p.get_height() for p in second.patches], [np.nan, -0.30, 0])
    assert second.texts[0].get_text() == "N/A"
    with pytest.raises(ValueError, match="No available variance"):
        report.plot("revenue", ax=first)


def test_credit_ratios_do_not_fill_short_trailing_windows() -> None:
    builder = ModelBuilder("annual").periods("2025Q1..Q4")
    builder.value("ebitda", [(f"2025Q{q}", 25) for q in range(1, 5)])
    builder.value("total_debt", [(f"2025Q{q}", 400) for q in range(1, 5)])
    result = Evaluator().evaluate(builder.build())
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="No leverage"):
        credit_assessment(result, "2025Q3").plot(ax=ax)
    assert not ax.has_data()
    assessment = credit_assessment(result, "2025Q4")
    assessment.plot(ax=ax)
    assert len(ax.lines) == 1
    np.testing.assert_allclose(ax.lines[0].get_ydata(), [np.nan, np.nan, np.nan, assessment.leverage_ratio])


def test_cash_coverage_and_maturities_keep_borrowing_and_currency() -> None:
    builder = ModelBuilder("issuer").periods("2025..2026").currency("USD").source_snapshot("plan")
    builder.value_money("cfads", [("2025", Money(55, "USD")), ("2026", Money(75, "USD"))])
    for name, amount, year in (("Senior", 500, 2029), ("Junior", 400, 2031)):
        bond = make_fixed_bond(
            name, Money(amount, "USD"), 0.05, date(2024, 1, 1), date(year, 1, 1), "short_front", "OIS"
        )
        builder.add_debt(name, bond)
    model = builder.build()
    results = Evaluator().evaluate_with_market(model, MarketContext(), "2024-12-31", "2024-12-31")
    spec = CreditContextSpec(
        borrowing_id="Senior",
        run_id=results.provenance["run_id"],
        currency="USD",
        periods=["2025", "2026"],
        measures=["cash_dscr"],
        cfads_node="cfads",
        reference_values=[],
    )
    coverage = evaluate_credit_context(results, spec)
    fig = Figure()
    first, second, third = fig.subplots(1, 3)
    coverage.plot(ax=first)
    assert first.lines[0].get_label() == "Senior"
    assert [tick.get_text() for tick in first.get_xticklabels()] == ["2025", "2026"]
    np.testing.assert_allclose(first.lines[0].get_ydata(), [row.ratio for row in coverage.rows])
    with pytest.raises(ValueError, match="No available"):
        coverage.plot("loan_to_value", ax=first)
    summary = capital_structure_summary(results, model, {"period": "2025", "ebitda_node": "cfads"})
    summary.plot(ax=second)
    assert second.get_ylabel() == "Principal (USD)"
    np.testing.assert_array_equal(second.get_xticks(), [2029, 2031])
    assert [p.get_height() for p in second.patches] == [b.amount.amount for b in summary.maturity_wall]
    summary.plot(scheduled=True, ax=third)
    assert [p.get_height() for p in third.patches] == [b.amount.amount for b in summary.scheduled_maturity_wall]
    FigureCanvasAgg(fig).draw()


def test_springing_covenant_keeps_gaps_and_threshold_schedule() -> None:
    terms = Covenant(CovenantType.max_debt_to_ebitda(5), "Leverage", "maintenance", "3M", True, None)
    terms = terms.with_springing_condition(SpringingCondition("utilization", "minimum", 0.35))
    spec = (
        CovenantSpec
        .with_metric(terms, "ratio")
        .with_denominator_metric("ebitda")
        .with_threshold_schedule(ThresholdSchedule([("2026-07-01", 4.5)]))
    )
    frame = pd.DataFrame(
        {"ratio": [4.2, 4.9, 4.7], "ebitda": [100.0, 100.0, 100.0], "utilization": [0.55, 0.2, 0.6]},
        index=pd.to_datetime(["2026-03-31", "2026-06-30", "2026-09-30"]),
    )
    forecast = forecast_covenant(spec, frame, CovenantForecastConfig.deterministic("maintenance"))
    fig = Figure()
    path, cushion, breach = fig.subplots(3, 1, sharex=True)
    assert forecast.plot(ax=path) is path
    np.testing.assert_allclose(path.lines[0].get_ydata(), [4.2, np.nan, 4.7])
    np.testing.assert_allclose(path.lines[1].get_ydata(), np.asarray(forecast.thresholds, dtype=float))
    np.testing.assert_array_equal(path.lines[0].get_xdata(), np.asarray(forecast.test_dates, dtype="datetime64[D]"))
    forecast.plot.headroom(ax=cushion)
    np.testing.assert_allclose(cushion.lines[0].get_ydata(), [0.8, np.nan, -0.2])
    forecast.plot.breach_probability(ax=breach)
    np.testing.assert_allclose(breach.lines[0].get_ydata(), [0.0, np.nan, 1.0])
    assert isinstance(breach.yaxis.get_major_formatter(), PercentFormatter)
    config = CovenantForecastConfig.monte_carlo("maintenance", 0.2, "2025-12-31", 512, 42, False, 0.05)
    simulated = forecast_covenant(spec, frame, config)
    simulated.plot.breach_probability(ax=breach)
    np.testing.assert_allclose(
        breach.lines[1].get_ydata(), [simulated.breach_probability[0], np.nan, simulated.breach_probability[2]]
    )
    assert "±1 SE" in breach.get_legend_handles_labels()[1]
    FigureCanvasAgg(fig).draw()


def test_assessed_covenant_preserves_missing_evidence() -> None:
    b = ModelBuilder("credit").periods("2025..2027").source_snapshot("forecast")
    b.value("icr", [("2025", 3.0), ("2027", 2.0)])
    b.value("interest", [("2025", 10.0), ("2026", 10.0), ("2027", 10.0)])
    model = b.build()
    cutoff = "2024-12-31"
    results = Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    cov = Covenant(CovenantType.min_interest_coverage(2.5), "Coverage", "maintenance", "1Y", True, None)
    engine = CovenantEngine([CovenantSpec.with_metric(cov, "icr").with_denominator_metric("interest")])
    scope = StatementCovenantSpec(
        scope="maintenance",
        covenant_ids=["Coverage"],
        periods=["2025", "2026", "2027"],
        observed_through=cutoff,
        bindings={
            "icr": {"node": "icr", "unit": {"kind": "ratio"}},
            "interest": {"node": "interest", "unit": {"kind": "ratio"}},
        },
    )
    assessment = assess_statement_covenants(engine, model, results, scope)
    ax = assessment.plot(ax=Figure().subplots())
    np.testing.assert_allclose(ax.lines[0].get_ydata(), [0.5, np.nan, -0.5])
    assert ax.lines[0].get_label() == "Coverage"
    with pytest.raises(ValueError, match="No numeric headroom"):
        assessment.plot(covenant_id="unknown", ax=ax)


def test_statement_breach_distinguishes_period_and_horizon_probabilities() -> None:
    builder = ModelBuilder("case").periods("2025Q1..Q4", "2025Q1")
    builder.value("leverage", [(f"2025Q{i}", value) for i, value in enumerate([4, 5, 6, 3], 1)])
    config = MonteCarloConfig(32, 7, ["leverage"], [0.5], include_path_data=True)
    simulation = Evaluator().evaluate_monte_carlo(builder.build(), config)
    breach = simulation.evaluate_breach({"metric": "leverage", "direction": "above", "threshold": 5.0})
    assert breach is not None
    ax = breach.plot(ax=Figure().subplots())
    np.testing.assert_allclose(ax.lines[0].get_ydata(), [0, 1, 0])
    np.testing.assert_allclose(ax.lines[1].get_ydata(), [breach.overall_probability] * 2)
    assert [tick.get_text() for tick in ax.get_xticklabels()] == list(breach.by_period)


@pytest.mark.parametrize("values", [[3.2, -1.0, 4.8], [-1.0, -2.0]])
def test_breaches_survive_undefined_leverage(values: list[float]) -> None:
    cov = Covenant(
        CovenantType.max_debt_to_ebitda(4.5), "Leverage", "maintenance", "3M", True, None
    ).with_indeterminate_policy("contractual_breach")
    spec = CovenantSpec.with_metric(cov, "ratio").with_denominator_metric("ebitda")
    frame = pd.DataFrame(
        {"ratio": values, "ebitda": [-10.0] * len(values)},
        index=pd.date_range("2026-03-31", periods=len(values), freq="QE"),
    )
    forecast = forecast_covenant(spec, frame, CovenantForecastConfig.deterministic("maintenance"))
    assert None in forecast.projected_values
    assert forecast.outcomes[1] == "breached"
    with pytest.raises(ValueError, match="No active covenant tests"):
        forecast.plot.breach_probability(ax=Figure().subplots())


@pytest.mark.parametrize(("cash_interest", "expected"), [(None, 6.0), (5.0, 12.0)])
def test_after_capex_coverage_respects_engine_interest_basis(cash_interest: float | None, expected: float) -> None:
    builder = ModelBuilder("issuer").periods("2025..2025")
    builder.value("ebitda", [("2025", 100)]).value("capex", [("2025", 40)]).value("interest_expense", [("2025", 10)])
    if cash_interest is not None:
        builder.value("cash_interest", [("2025", cash_interest)])
    assessment = credit_assessment(Evaluator().evaluate(builder.build()), "2025")
    ax = assessment.plot(ax=Figure().subplots())
    assert ax.lines[-1].get_label() == "After CapEx coverage"
    assert ax.lines[-1].get_ydata()[0] == assessment.ebitda_less_capex_coverage == expected


def test_altman_scores_show_zone_markers_and_legend() -> None:
    from finstack_quant.models.credit import scoring

    # Original five-factor Altman Z, with only the equity-to-liabilities ratio varying.
    scores = [
        scoring.altman_z_score(
            scoring.AltmanZScoreInput(
                working_capital_to_total_assets=0.10,
                retained_earnings_to_total_assets=0.20,
                ebit_to_total_assets=0.15,
                market_equity_to_total_liabilities=equity,
                sales_to_total_assets=0.50,
            )
        )
        for equity in (0.10, 1.50, 3.00)
    ]
    ax = ScoreSeries(["2024", "2025", "2026"], scores).plot(ax=Figure().subplots())
    legend = ax.get_legend()
    assert legend is not None
    assert [text.get_text() for text in legend.get_texts()] == ["Safe", "Grey", "Distress"]
    # Fixed scores from the 1968 coefficients, including 0.999 for asset turnover.
    expected = [("o", 2, 3.1945), ("s", 1, 2.2945), ("X", 0, 1.4545)]
    for points, (symbol, period, score) in zip(ax.collections, expected, strict=True):
        marker = MarkerStyle(symbol)
        path = marker.get_path().transformed(marker.get_transform())
        np.testing.assert_array_equal(points.get_paths()[0].vertices, path.vertices)
        np.testing.assert_allclose(points.get_offsets(), [[period, score]], rtol=0, atol=1e-12)


def test_probit_scores_keep_order_without_synthetic_zones() -> None:
    from finstack_quant.models.credit import scoring

    scores = [
        scoring.zmijewski_score(
            scoring.ZmijewskiInput(
                net_income_to_total_assets=net_income,
                total_debt_to_total_assets=0.6,
                current_assets_to_current_liabilities=1.5,
            )
        )
        for net_income in (0.05, -0.5)
    ]
    periods = ["2025", "2026"]
    series = ScoreSeries(periods, scores)
    assert series.periods == periods
    assert series.to_pandas()["period"].tolist() == periods
    assert series.to_polars()["period"].to_list() == periods
    assert series.to_pyarrow()["period"].to_pylist() == periods
    assert series.to_arrow().to_dict()["period"] == periods
    assert not hasattr(plots, "credit_scores")
    ax = series.plot(ax=Figure().subplots())
    assert ax.get_title() == scores[0].model
    np.testing.assert_allclose(ax.lines[0].get_ydata(), [s.score for s in scores])
    assert not ax.get_legend_handles_labels()[1]
    with pytest.raises(ValueError, match="distinct fiscal period"):
        ScoreSeries(["2025"], scores)
    with pytest.raises(ValueError, match="twice"):
        ScoreSeries(["2025", "2025"], scores)
    with pytest.raises(ValueError, match="at least one"):
        ScoreSeries([], []).plot(ax=ax)


def test_check_summary_distinguishes_missing_evidence_and_failed_checks() -> None:
    from finstack_quant.statements_analytics import run_checks, run_three_statement_checks

    b = ModelBuilder("balance").periods("2024Q1..Q2", None)
    b.value("total_assets", [("2024Q1", 80), ("2024Q2", 100)])
    b.value("total_liabilities", [("2024Q1", 61), ("2024Q2", 60)])
    b.value("total_equity", [("2024Q1", 20), ("2024Q2", 40)])
    model = b.build()
    result = run_three_statement_checks(model, "full_snapshot")
    ax = Figure().subplots()
    assert result.plot(ax=ax) is ax
    assert [tick.get_text() for tick in ax.get_yticklabels()] == ["Passed", "Failed", "Incomplete", "Unevaluated"]
    assert [bar.get_width() for bar in ax.patches] == [2, 1, 2, 7]
    assert result.total_checks == 12
    empty = run_checks(model, "full_snapshot", {"name": "empty", "builtin_checks": [], "formula_checks": []})
    with pytest.raises(ValueError, match="no checks"):
        empty.plot(ax=ax)
