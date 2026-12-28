"""Native samples for statement analytics results without self-contained examples."""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path
from typing import Any

from finstack_quant import statements as st, statements_analytics as sa
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.covenants import CovenantEngine, CovenantForecastConfig, CovenantTemplate


def _statement_analytics() -> tuple[object, ...]:
    model = (
        st
        .ModelBuilder("pickle-statements")
        .source_snapshot("approved-quarterly-forecast")
        .periods("2025Q1..Q2", None)
        .value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
        .value("cost", [("2025Q1", 60.0), ("2025Q2", 65.0)])
        .compute("profit", "revenue - cost")
        .build()
    )
    scenarios = sa.ScenarioSet({"base": {}, "downside": {"revenue": 90.0}}, {"downside": "base"})
    results = sa.evaluate_scenario_set(model, scenarios)
    baseline, downside = results.get("base"), results.get("downside")
    if baseline is None or downside is None:
        raise AssertionError("The statement scenario fixture must evaluate both scenarios")
    variance_config = sa.VarianceConfig("base", "downside", ["profit"], ["2025Q2"])
    variance = sa.run_variance(baseline, downside, variance_config)
    scenario_diff = sa.scenario_diff(results, "base", "downside", ["profit"], ["2025Q2"])
    bridge = sa.variance_bridge(baseline, downside, "profit", "2025Q2", ["revenue", "cost"], "base", "downside")
    sensitivity = sa.run_sensitivity(
        model,
        sa.SensitivityConfig("diagonal", [sa.ParameterSpec("revenue", "2025Q2", 110.0, [100.0, 120.0])], ["profit"]),
    )
    corporate = sa.run_corporate_analysis(model)
    pl_report = sa.pl_summary_report(baseline, ["revenue", "cost", "profit"], ["2025Q1", "2025Q2"])
    explanation = sa.explain_formula(model, corporate.statement, "profit", "2025Q2")
    solve = sa.goal_seek(
        model,
        sa.GoalSeekSpec(
            target={"kind": "cell", "node": "profit", "period": "2025Q1"},
            target_value=60.0,
            target_tolerance=1e-7,
            driver={"kind": "cell", "node": "revenue", "period": "2025Q1"},
            driver_tolerance=1e-10,
            max_iterations=100,
            search={"kind": "bracket", "lower": 0.0, "upper": 200.0},
            as_of="2024-12-31",
            observed_through="2024-12-31",
            update_model=True,
        ),
    )
    return (
        variance_config,
        variance,
        variance.rows[0],
        scenario_diff,
        bridge,
        bridge.steps[0],
        sensitivity,
        corporate,
        pl_report,
        explanation.breakdown[0],
        solve,
    )


def _lbo_and_credit(inputs: dict[str, Any]) -> tuple[object, ...]:
    lbo_model = st.FinancialModelSpec.from_json(json.dumps(inputs["lbo_model"]))
    lbo = sa.evaluate_lbo(lbo_model, sa.LboRequest.from_json(json.dumps(inputs["lbo_request"])))

    capital_model = st.FinancialModelSpec.from_json(
        json.dumps({**inputs["capital_structure_model"], "source_snapshot": "approved-borrower-forecast"})
    )
    market = MarketContext.from_json(json.dumps(inputs["capital_structure_market"]))
    cutoff = inputs["capital_structure_as_of"]
    results = st.Evaluator().evaluate_with_market(capital_model, market, cutoff, cutoff)
    summary = sa.capital_structure_summary(
        results, capital_model, {"period": "2025Q4", "ebitda_node": "ebitda", "cash_node": "cash"}
    )
    recovery = sa.recovery_waterfall(
        results,
        capital_model,
        {
            "summary_config": {"period": "2025Q4", "ebitda_node": "ebitda", "cash_node": "cash"},
            "cases": [{"name": "base_2x", "valuation": {"kind": "ebitda_multiple", "multiple": 2.0}}],
        },
    )
    provenance = results.provenance
    if provenance is None:
        raise AssertionError("The credit context fixture requires point-in-time provenance")
    context = sa.evaluate_credit_context(
        results,
        sa.CreditContextSpec(
            borrowing_id="SR-A",
            run_id=provenance["run_id"],
            currency="USD",
            periods=["2025Q4"],
            measures=["loan_to_value"],
            reference_values=[
                {
                    "measure": "loan_to_value",
                    "date": "2025-12-31",
                    "amount": Money(1_000_000, "USD"),
                    "source_id": "property-appraisal",
                }
            ],
        ),
    )
    return lbo, lbo.exit, lbo.funding, summary, recovery, context, context.rows[0]


def _dcf() -> tuple[object, ...]:
    cutoff = date(2024, 12, 31)
    market = MarketContext()
    model = (
        st
        .ModelBuilder("pickle-dcf")
        .periods("2025..2025")
        .currency("USD")
        .source_snapshot("approved-annual-forecast")
        .value_money("ufcf", [("2025", Money(100, "USD"))])
        .build()
    )
    evaluator = st.Evaluator()
    results = evaluator.evaluate_with_market(model, market, cutoff, cutoff)
    request = sa.CorporateDcfRequest(
        cut=sa.StatementValuationCut(cutoff, cutoff, "USD"),
        inputs=sa.DcfInputs(wacc=0.10, terminal_value=sa.TerminalValueSpec.gordon_growth(0.02), net_debt_override=50),
        projection=sa.DcfProjection(
            terminal_date="2026-01-01",
            normalized_annual_fcff=sa.TerminalFcffBasis.authored(Money(100, "USD")),
            stable_growth_ceiling=0.08,
        ),
    )
    grid = sa.dcf_sensitivity_grid(
        model, results, request, sa.DcfSensitivityGridSpec([0.09, 0.10], [0.015, 0.02, 0.095])
    )
    config = st.MonteCarloConfig(3, 7, ["ufcf"], [0.5], include_path_data=True)
    paths = evaluator.evaluate_monte_carlo(model, config, market, cutoff, cutoff)
    return grid, sa.evaluate_dcf_monte_carlo(model, results, paths, request)


def _covenants() -> tuple[object, ...]:
    from finstack_quant.covenants import ConsequenceConflictPolicy

    cutoff = date(2024, 12, 31)
    model = (
        st
        .ModelBuilder("pickle-covenants")
        .periods("2025Q1..Q2", None)
        .source_snapshot("approved-forecast")
        .value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
        .value("ebitda", [("2025Q1", 100.0), ("2025Q2", 100.0)])
        .build()
    )
    results = st.Evaluator().evaluate_with_market(model, MarketContext(), cutoff, cutoff)
    spec = sa.StatementCovenantSpec(
        scope="incurrence",
        covenant_ids=["max_total_leverage"],
        periods=["2025Q1", "2025Q2"],
        observed_through=cutoff,
        bindings={
            "total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}},
            "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
        },
    )
    terms = lambda label: {  # noqa: E731
        "label": label,
        "scope": "incurrence",
        "test_frequency": {"count": 3, "unit": "months"},
        "is_active": True,
        "cure_period_days": None,
        "consequences": [],
    }
    policy = ConsequenceConflictPolicy(
        rate_increase="cumulative",
        cash_sweep="max_fraction",
        cash_trap="max_fraction",
        accelerate_maturity="earliest_date",
    )
    engine = CovenantEngine.from_template(
        CovenantTemplate.cov_lite(
            total_leverage={
                "terms": terms("max_total_leverage"),
                "threshold": 4.0,
                "metric_id": "total_leverage",
                "denominator_metric_id": "ebitda",
            },
            senior_leverage={
                "terms": terms("max_senior_leverage"),
                "threshold": 2.5,
                "metric_id": "senior_leverage",
                "denominator_metric_id": "ebitda",
            },
            negative_restriction={"terms": terms("negative"), "description": "No liens"},
            conflict_policy=policy,
        )
    )
    config = CovenantForecastConfig.analytic("incurrence", 0.20, cutoff, 0.05)
    forecast = sa.forecast_statement_covenants(engine, model, results, spec, config)
    cushions = sa.compute_covenant_cushions(forecast.assessment, results)
    return forecast, forecast.assessment, cushions[0]


def _templates() -> tuple[object, ...]:
    b = st.ModelBuilder("pickle-templates")
    b.periods("2025..2025", None)
    b.value("revenue", [("2025", 365.0)])
    b.value("cogs", [("2025", 365.0)])
    b.value("dso", [("2025", 40.0)])
    b.value("dio", [("2025", 20.0)])
    b.value("dpo", [("2025", 30.0)])
    b.value("ebit", [("2025", 100.0)])
    b.value("ebitda", [("2025", 100.0)])
    b.value("interest_expense", [("2025", 50.0)])
    wc = sa.add_working_capital_schedule(b)
    tax = sa.add_leveraged_tax_schedule(
        b,
        {
            "ebit_node": "ebit",
            "interest_expense_node": "interest_expense",
            "ati_node": "ebitda",
            "statutory_tax_rate": 0.25,
        },
    )
    return wc, tax


def _credit_loss_and_comps() -> tuple[object, ...]:
    exposure = sa.Exposure(
        id="loan",
        currency="USD",
        ead=1_000_000.0,
        lgd=0.45,
        eir=0.06,
        remaining_maturity_years=2.0,
    )
    scenario = sa.EclScenario(id="base", weight="1", pd_schedule=[(0.0, 0.0), (2.0, 0.04)])
    weighted = sa.compute_ecl_weighted(exposure, [scenario], stage="stage2")
    outcome = weighted.scenario_breakdown[0]
    result = outcome.result
    if result is None:
        raise AssertionError("The stage-two ECL fixture must produce a measured result")
    peers = [sa.CompanyMetrics(f"P{i}", {"pe": float(10 * i)}) for i in (1, 2, 3)]
    peer_set = sa.PeerSet(sa.CompanyMetrics("SUBJ", {"pe": 30.0}), peers, "ltm")
    score = sa.score_relative_value(
        peer_set, [sa.ScoringDimension("pe", "custom:pe", weight=1.0, direction="higher_is_rich")]
    )
    return outcome, result, result.buckets[0], score.dimensions[0]


def statement_pickle_values() -> tuple[object, ...]:
    """Build native statement analytics values using deterministic public workflows."""
    inputs_path = Path(__file__).parent / "fixtures" / "statements_parity_inputs.json"
    inputs = json.loads(inputs_path.read_text(encoding="utf-8"))
    return (
        *_statement_analytics(),
        *_lbo_and_credit(inputs),
        *_dcf(),
        *_covenants(),
        *_templates(),
        *_credit_loss_and_comps(),
    )
