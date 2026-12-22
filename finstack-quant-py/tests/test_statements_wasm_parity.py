"""Cross-host goldens for the statements and statements-analytics parity surface.

Mirrors ``finstack-quant-wasm/tests/facade/statements_parity.test.mjs`` and
``statements_analytics_parity.test.mjs``. All three read their inputs from
``tests/fixtures/statements_parity_inputs.json`` and assert the outputs pinned
in ``tests/fixtures/statements_parity_expected.json``, so the Python bindings
and the WASM facade are checked against the same numbers and JSON documents.

The shared snapshot checks serialization. Separate worked cases below check amounts.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from finstack_quant import statements as st, statements_analytics as sa
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.rating_scales import RatingScaleRegistry

FIXTURES = Path(__file__).parent / "fixtures"
INPUTS: dict[str, Any] = json.loads((FIXTURES / "statements_parity_inputs.json").read_text())
EXPECTED_PATH = FIXTURES / "statements_parity_expected.json"

MODEL = st.FinancialModelSpec.from_json(json.dumps(INPUTS["model"]))
Q1, Q2 = "2025Q1", "2025Q2"


def doc(obj: Any) -> Any:
    """The JSON document of a typed binding object."""
    return json.loads(obj.to_json())


def money(value: Money | None) -> dict[str, Any] | None:
    return None if value is None else {"amount": float(value.amount), "currency": str(value.currency)}


def test_statement_result_get_or_requires_a_numeric_fallback() -> None:
    builder = st.ModelBuilder("fallback")
    builder.periods("2025Q1..Q2")
    builder.value_scalar("revenue", {Q1: 100.0})
    result = st.Evaluator().evaluate(builder.build())

    assert math.isnan(result.get_or("revenue", Q2, math.nan))
    assert result.get_or("revenue", Q1, math.nan) == 100.0
    with pytest.raises(TypeError, match="default must be numeric, not bool"):
        result.get_or("revenue", Q2, True)
    with pytest.raises(TypeError, match="default must be numeric, not bool"):
        result.get_or("revenue", Q2, np.bool_(False))  # type: ignore[arg-type]


def test_mixed_node_values_accepts_money() -> None:
    builder = st.ModelBuilder("mixed-money")
    builder.periods("2025Q1..Q2", Q1)
    initial = Money(100.25, "USD")
    model = builder.mixed("cash").values({Q1: initial}).build().build()
    result = st.Evaluator().evaluate(model).get_money("cash", Q1)
    assert result is not None
    assert result.amount == initial.amount
    assert str(result.currency) == "USD"


def built_model() -> st.FinancialModelSpec:
    builder = st.ModelBuilder("built")
    builder.periods("2025Q1..Q2", "2025Q1")
    builder.value_scalar("revenue", {Q1: 100.0})
    builder.forecast("revenue", st.ForecastSpec.growth(0.05))
    builder.compute("profit", "revenue * 0.5")
    builder.value_money("cash", {Q1: Money(100.0, "USD"), Q2: Money(110.0, "USD")})
    builder.rollup("cash", "period_end")
    builder.with_meta("currency", "USD")
    mixed = builder.mixed("capex")
    mixed.values({Q1: 10.0})
    mixed.formula("revenue * 0.1")
    mixed.name("Capex")
    mixed.rollup("formula")
    return mixed.build().build()


def statements_cases() -> dict[str, Any]:
    result = st.Evaluator().evaluate(MODEL)

    stochastic = st.Evaluator().evaluate(st.FinancialModelSpec.from_json(json.dumps(INPUTS["stochastic_model"])))

    built = built_model()
    built_result = st.Evaluator().evaluate(built)

    config = st.NormalizationConfig.from_json(json.dumps(INPUTS["normalization_config"]))
    normalized = st.normalize(result, config)
    assert isinstance(normalized, list)
    assert normalized
    assert all(isinstance(row, st.NormalizationResult) for row in normalized)

    one_off = st.Adjustment.fixed("one_off", "One-off cost", {Q1: 5.0})
    synergy = st.Adjustment.fraction("synergy", "Synergies", "revenue", 0.1)
    extended = st.NormalizationConfig("profit", "adjusted_profit")
    extended.add_adjustment(one_off)
    extended.add_adjustment(synergy.with_cap({"type": "reference", "base_node": "revenue", "fraction": 0.05}))

    suite = st.CheckSuiteSpec.from_json(json.dumps(INPUTS["check_suite"]))
    evaluator = st.Evaluator()
    evaluator.with_checks(suite)
    report = evaluator.evaluate(MODEL).check_report
    assert report is not None

    cs = st.CapitalStructureCashflows.from_json(json.dumps(INPUTS["cs_cashflows"]))

    registry = st.Registry.with_builtins()
    first = registry.metric_ids()[0]

    rollup_model = st.FinancialModelSpec.from_json(json.dumps(INPUTS["rollup_model"]))
    rollup_spec = st.RollupSpec.declared_methods(rollup_model, "annual")

    rollup_results = st.Evaluator().evaluate(rollup_model)
    rolled_up = doc(rollup_results.rollup(rollup_model, rollup_spec))
    empty_spec = st.RollupSpec("annual")
    override_spec = st.RollupSpec("annual", {"cash": "sum"})

    return {
        "rollup.declared_methods": doc(rollup_spec),
        "rollup.annual": rolled_up["cells"],
        "rollup.empty_spec": doc(rollup_results.rollup(rollup_model, empty_spec))["cells"],
        "rollup.spec_overrides": doc(rollup_results.rollup(rollup_model, override_spec))["cells"]["cash"],
        "rollup.periods": rolled_up["periods"],
        "result.get": result.get("profit", Q2),
        "result.get_missing": result.get("nope", Q2),
        "result.get_or": result.get_or("profit", Q2, -1.0),
        "result.get_cell": result.get_cell("profit", Q2),
        "result.get_cell_missing": result.get_cell("nope", Q2),
        "result.all_periods": [list(pair) for pair in result.all_periods("profit")],
        "result.get_node": result.numeric_series("profit"),
        "result.get_node_missing": result.numeric_series("nope"),
        "result.node_ids": result.node_ids(),
        "result.get_scalar": result.get_scalar("margin", Q1),
        "result.get_money": money(built_result.get_money("cash", Q2)),
        "result.get_money_of_scalar": money(built_result.get_money("revenue", Q2)),
        "result.get_scalar_of_money": built_result.get_scalar("cash", Q2),
        "model.has_node": [MODEL.has_node("profit"), MODEL.has_node("nope")],
        "model.get_node": doc(MODEL.get_node("profit")),
        "model.node_ids": MODEL.node_ids(),
        "builder.node_ids": built.node_ids(),
        "builder.content_hash": built.content_hash(),
        "builder.values": [
            built_result.get("revenue", Q2),
            built_result.get("profit", Q2),
            built_result.get("capex", Q1),
            built_result.get("capex", Q2),
        ],
        "normalize": [doc(row) for row in normalized],
        "stochastic.values": {
            node: [stochastic.get(node, period) for period in ("2025Q2", "2025Q3", "2025Q4")]
            for node in stochastic.node_ids()
        },
        "stochastic.streams": stochastic.provenance["forecast_streams"],
        "forecast_specs": [
            doc(spec)
            for spec in (
                st.ForecastSpec.forward_fill(),
                st.ForecastSpec.growth(0.05),
                st.ForecastSpec.curve([0.05, 0.04]),
                st.ForecastSpec.normal(100.0, 10.0, 7),
                st.ForecastSpec.log_normal(0.0, 0.2, 7),
                st.ForecastSpec.overrides({Q2: 125.0}),
                st.ForecastSpec.seasonal([1.0, 2.0, 3.0, 4.0], 4, "additive"),
                st.ForecastSpec.time_series([1.0, 2.0, 3.0], "linear"),
                st.ForecastSpec.fade_to_target(50.0, "linear"),
                st.ForecastSpec.mean_reverting(100.0, 0.5, 5.0, 11),
                st.ForecastSpec.bootstrap([1.0, 2.0, 3.0], "growth", 13),
            )
        ],
        "adjustments": [
            doc(one_off),
            doc(synergy),
            doc(synergy.with_cap({"type": "reference", "base_node": "revenue", "fraction": 0.05})),
            doc(synergy.with_cap({"type": "absolute", "amount": 3.0})),
            doc(one_off.with_category("non_recurring")),
        ],
        "normalization_config.add_adjustment": doc(extended),
        "check_report": {
            "has_errors": report.has_errors(),
            "has_warnings": report.has_warnings(),
            "errors": [[f.check_id, f.period] for f in report.findings_by_severity("error")],
            "warnings": len(report.findings_by_severity("warning")),
        },
        "builtin_check_names": st.CheckSuiteSpec.builtin_check_names(),
        "cs": {
            "interest": cs.get_component("interest_expense", "TL-A", Q1),
            "interest_cash": cs.get_component("interest_expense_cash", "TL-A", Q1),
            "interest_pik": cs.get_component("interest_expense_pik", "TL-A", Q1),
            "principal": cs.get_component("principal_payment", "TL-A", Q1),
            "debt_balance": cs.get_component("debt_balance", "TL-A", Q1),
            "fees": cs.get_component("fees", "TL-A", Q1),
            "accrued_interest": cs.get_component("accrued_interest", "TL-A", Q1),
            "total_interest": cs.get_component("interest_expense", "total", Q1),
            "total_principal": cs.get_component("principal_payment", "total", Q1),
            "total_debt_balance": cs.get_component("debt_balance", "total", Q1),
            "total_fees": cs.get_component("fees", "total", Q1),
        },
        "registry": {
            "count": len(registry.metric_ids()),
            "first": first,
            "has": [registry.has(first), registry.has("fin.no_such_metric")],
            "definition": doc(registry.get(first)),
            "dependencies": registry.get_dependencies(first),
        },
    }


def capital_structure_cases() -> dict[str, Any]:
    """Debt stack over a real evaluation: two classes, a pari passu pair and a swap."""
    model = st.FinancialModelSpec.from_json(json.dumps(INPUTS["capital_structure_model"]))
    results = st.Evaluator().evaluate_with_market(
        model,
        MarketContext.from_json(json.dumps(INPUTS["capital_structure_market"])),
        INPUTS["capital_structure_as_of"],
        "full_snapshot",
    )
    return {
        "full_year": doc(
            sa.capital_structure_summary(
                results, model, {"period": "2025Q4", "ebitda_node": "ebitda", "cash_node": "cash"}
            )
        ),
        "short_window": doc(
            sa.capital_structure_summary(results, model, {"period": "2025Q3", "ebitda_node": "ebitda"})
        ),
    }


def relative_value_cases() -> dict[str, Any]:
    """Comps table, regression scatter and score; a table with no usable dimension; a partial filter."""
    subject, universe = INPUTS["relative_value_subject"], INPUTS["relative_value_universe"]
    return {
        "full": doc(sa.relative_value_report(subject, universe, INPUTS["relative_value_config"])),
        "table_only": doc(sa.relative_value_report(subject, universe, INPUTS["relative_value_table_only_config"])),
        "partial_filter": doc(
            sa.relative_value_report(subject, universe, INPUTS["relative_value_partial_filter_config"])
        ),
    }


def analytics_cases() -> dict[str, Any]:
    result = st.Evaluator().evaluate(MODEL)
    tracer = sa.DependencyTracer(MODEL)

    cork_model = st.ModelBuilder("cork")
    cork_model.periods("2025Q1..Q2", None)
    cork_model.value_scalar("cash", {Q1: 100.0, Q2: 120.0})
    cork_model.value_scalar("inflow", {Q1: 0.0, Q2: 20.0})
    cork_spec = cork_model.build()
    cork_result = st.Evaluator().evaluate(cork_spec)
    corkscrew = sa.CorkscrewExtension(sa.CorkscrewConfig.from_json(json.dumps(INPUTS["corkscrew_config"])))
    scorecard = sa.CreditScorecardExtension(
        sa.ScorecardConfig.from_json(json.dumps(INPUTS["scorecard_config"])),
        RatingScaleRegistry.from_json(json.dumps(INPUTS["rating_scales"])),
    )

    def evaluated(model: st.FinancialModelSpec, node: str, period: str) -> float | None:
        return st.Evaluator().evaluate(model).get(node, period)

    roll_builder = st.ModelBuilder.from_spec(MODEL)
    assert sa.add_roll_forward(roll_builder, "debt", ["revenue"], ["cogs"], 10.0) is None
    rolled = roll_builder.build()
    vintage_builder = st.ModelBuilder.from_spec(MODEL)
    assert sa.add_vintage_buildup(vintage_builder, "book", "revenue", [1.0, 0.5]) is None
    vintage = vintage_builder.build()
    cash_builder = st.ModelBuilder.from_spec(MODEL)
    assert sa.add_noi_buildup(cash_builder, "total_rev", ["revenue"], "total_exp", ["cogs"], "noi") is None
    assert sa.add_ncf_buildup(cash_builder, "noi", ["cogs"], "ncf") is None
    ncf = cash_builder.build()
    lease = sa.LeaseSpec.from_json(json.dumps(INPUTS["lease"]))
    rent_builder = st.ModelBuilder.from_spec(MODEL)
    assert sa.add_rent_roll(rent_builder, [lease]) is None
    rent_roll = rent_builder.build()
    property_builder = st.ModelBuilder.from_spec(MODEL)
    assert sa.add_property_operating_statement(property_builder, [lease], [], ["cogs"], []) is None
    property_model = property_builder.build()

    exposure = sa.Exposure(
        id="E1",
        currency="USD",
        ead=1000.0,
        lgd=0.4,
        eir=0.05,
        remaining_maturity_years=3.0,
    )
    schedule = [tuple(knot) for knot in INPUTS["pd_schedule"]]
    stressed = [(0.0, 0.0), (1.0, 0.03), (2.0, 0.075), (3.0, 0.135)]

    dcf_builder = st.ModelBuilder("dcf")
    dcf_builder.periods("2025..2026", None).source_snapshot("dcf-parity-forecast")
    dcf_builder.value_money("ufcf", {"2025": Money(100.0, "USD"), "2026": Money(110.0, "USD")})
    dcf_builder.with_meta("currency", "USD")
    dcf_model = dcf_builder.build()
    dcf = sa.evaluate_dcf(
        dcf_model,
        sa.CorporateDcfRequest(
            cut=sa.StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
            inputs=sa.DcfInputs(wacc=0.10, terminal_value=sa.TerminalValueSpec.gordon_growth(0.02)),
            options=sa.DcfOptions(equity_bridge=sa.EquityBridge(total_debt=0.0, cash=0.0)),
            projection=sa.DcfProjection(
                terminal_date="2026-12-31", normalized_annual_fcff=sa.TerminalFcffBasis.trailing_additive()
            ),
        ),
    )

    with pytest.raises(ValueError, match=r"unknown field.*wacc"):
        sa.run_corporate_analysis(
            MODEL,
            {
                "wacc": 0.10,
            },
        )

    samples: list[list[float]] = INPUTS["comps_samples"]
    lbo_model = st.FinancialModelSpec.from_json(json.dumps(INPUTS["lbo_model"]))

    def lbo(commitment: str | None = None, exit_multiple: str | None = None) -> Any:
        """The shared dated buyout, with an optional sponsor commitment (USD) and exit multiple."""
        request = json.loads(json.dumps(INPUTS["lbo_request"]))
        if commitment is not None:
            request["funding"]["sponsor_commitment"] = {"amount": commitment, "currency": "USD"}
        if exit_multiple is not None:
            request["exit"]["multiple"] = exit_multiple
        return doc(sa.evaluate_lbo(lbo_model, sa.LboRequest.from_json(json.dumps(request))))

    scenario_set = sa.ScenarioSet.from_json(json.dumps(INPUTS["scenario_set"]))
    scenario_results = sa.evaluate_scenario_set(MODEL, scenario_set)
    down = scenario_results.get("down")
    assert down is not None

    subject = sa.CompanyMetrics.from_json(json.dumps(INPUTS["subject"]))
    universe = [sa.CompanyMetrics.from_json(json.dumps(row)) for row in INPUTS["universe"]]
    peer_filter = sa.PeerFilter.from_json(json.dumps(INPUTS["peer_filter"]))

    sensitivity_config = sa.SensitivityConfig.from_json(json.dumps(INPUTS["sensitivity_config"]))
    sensitivity = sa.run_sensitivity(MODEL, sensitivity_config)
    extended = sa.SensitivityConfig.from_json(json.dumps(INPUTS["sensitivity_config"]))
    extended.add_parameter(sa.ParameterSpec("cogs", Q2, 50.0, [45.0, 55.0]))
    with pytest.raises(ValueError, match="scenario index 9 out of range"):
        sensitivity.get_value(9, "profit", Q2)

    return {
        "tracer": {
            "direct": tracer.direct_dependencies("margin"),
            "all": tracer.all_dependencies("margin"),
            "dependents": tracer.dependents("revenue"),
            "tree": doc(tracer.dependency_tree("margin")),
            "text": tracer.dependency_tree_text("margin"),
            "detailed": tracer.dependency_tree_detailed(result, "margin", Q1),
        },
        "corkscrew": {
            "config": doc(corkscrew.config),
            "report": doc(corkscrew.execute(cork_spec, cork_result)),
        },
        "scorecard": {
            "config": doc(scorecard.config),
            "report": doc(scorecard.execute(MODEL, result)),
        },
        "templates": {
            "roll_forward.node_ids": rolled.node_ids(),
            "roll_forward.end": [evaluated(rolled, "debt_end", Q1), evaluated(rolled, "debt_end", Q2)],
            "vintage.book": [evaluated(vintage, "book", Q1), evaluated(vintage, "book", Q2)],
            "noi": [evaluated(ncf, "noi", Q1), evaluated(ncf, "noi", Q2)],
            "ncf": [evaluated(ncf, "ncf", Q1), evaluated(ncf, "ncf", Q2)],
            "rent_roll.node_ids": rent_roll.node_ids(),
            "property.node_ids": property_model.node_ids(),
            "property.noi": [evaluated(property_model, "noi", Q1), evaluated(property_model, "noi", Q2)],
        },
        "ecl": {
            "stage": str(sa.classify_stage(exposure, 0.03, 0.02).stage),
            "single": sa.compute_ecl(exposure, schedule, stage="stage1").ecl,
            "lifetime": sa.compute_ecl(exposure, schedule, stage="stage2").ecl,
            "weighted": sa.compute_ecl_weighted(
                exposure,
                [
                    sa.EclScenario(id="base", weight="0.6", pd_schedule=schedule),
                    sa.EclScenario(id="stress", weight="0.4", pd_schedule=stressed),
                ],
                stage="stage2",
            ).ecl,
        },
        "dcf": {
            "enterprise_value": float(dcf.enterprise_value.amount),
            "equity_value": float(dcf.equity_value.amount),
            "currency": str(dcf.enterprise_value.currency),
        },
        "corporate": {
            "node_count": sa.run_corporate_analysis(MODEL).statement.node_count,
            "equity": sa.run_corporate_analysis(MODEL).equity,
        },
        "terminal_specs": [
            doc(sa.TerminalValueSpec.gordon_growth(0.02)),
            doc(sa.TerminalValueSpec.exit_multiple(8.5)),
            doc(sa.TerminalValueSpec.h_model(0.08, 0.02, 5.0)),
        ],
        "scenario_diff": doc(sa.scenario_diff(scenario_results, "base", "down", ["profit"], [Q2])),
        "variance_bridge": doc(sa.variance_bridge(result, down, "profit", Q2, ["revenue"], "base", "down")),
        "scenario_get": [down.get("profit", Q2), scenario_results.get("nope") is None],
        "scenario_trace": scenario_set.trace("down"),
        "pl_summary_text": sa.pl_summary_report(result, ["revenue", "profit"], [Q1, Q2]).to_text(),
        "company_get": [subject.get("ebitda"), subject.get("rule_of_40"), subject.get("nope")],
        "peer_accepts": [peer_filter.accepts(row) for row in universe],
        "peer_set": [
            row["id"] for row in doc(sa.PeerSet.from_universe(subject, universe, peer_filter, "ltm")[0])["peers"]
        ],
        "sensitivity": {
            "config": doc(extended),
            "parameter_value": sensitivity.get_parameter_value(0, f"revenue@{Q2}"),
            "parameter_missing": sensitivity.get_parameter_value(0, f"cogs@{Q2}"),
            "value": sensitivity.get_value(0, "profit", Q2),
        },
        "capital_structure_summary": capital_structure_cases(),
        "relative_value_report": relative_value_cases(),
        "explanation_text": sa.explain_formula(MODEL, result, "profit", Q1).to_text(),
        "forecast_summary": sa.backtest_forecast([100.0, 110.0], [98.0, 112.0]).summary(),
        # Execution goldens for the comps statistics, the LBO and the DCF tornado
        # (audit finding F240). The empty and one-element samples pin the Rust
        # "no statistic" answers on both hosts.
        "comps_stats": {
            "peer_stats": [None if stats is None else doc(stats) for stats in map(sa.peer_stats, samples)],
            "percentile_rank": [sa.percentile_rank(sample, 2.5) for sample in samples],
            "z_score": [sa.z_score(sample, 2.5) for sample in samples],
        },
        # The record's worked example (STATEMENTS-ANALYTICS-VALUATION-03): uses 820, debt proceeds 500,
        # required sponsor cash 320. Sizing only, a 300 commitment (a 20 gap), a 320 commitment
        # (funded, 2.125x), and a 3x exit whose negative residual is floored to zero proceeds.
        "lbo": {
            "sized": lbo(),
            "short": lbo(commitment="300"),
            "funded": lbo(commitment="320"),
            "insolvent": lbo(commitment="320", exit_multiple="3"),
            # The LBO model check suite (three-statement and credit checks) run by the dated
            # request, on a dated variant of the model the retired evaluator's check golden used.
            "checked": doc(
                sa.evaluate_lbo(
                    st.FinancialModelSpec.from_json(json.dumps(INPUTS["lbo_checked_model"])),
                    sa.LboRequest.from_json(json.dumps(INPUTS["lbo_checked_request"])),
                )
            ),
        },
    }


def assert_matches(actual: Any, expected: Any, path: str) -> None:
    """Deep equality with a relative tolerance on floats (native vs wasm32)."""
    if isinstance(expected, float) or (isinstance(actual, float) and isinstance(expected, int)):
        assert isinstance(actual, (int, float)), f"{path}: {actual!r} is not a number"
        assert math.isclose(actual, expected, rel_tol=1e-12, abs_tol=1e-12), f"{path}: {actual!r} != {expected!r}"
    elif isinstance(expected, dict):
        assert isinstance(actual, dict), f"{path}: {actual!r} is not an object"
        assert sorted(actual) == sorted(expected), f"{path}: keys {sorted(actual)} != {sorted(expected)}"
        for key, value in expected.items():
            assert_matches(actual[key], value, f"{path}.{key}")
    elif isinstance(expected, list):
        assert isinstance(actual, list), f"{path}: {actual!r} is not an array"
        assert len(actual) == len(expected), f"{path}: length {len(actual)} != {len(expected)}"
        for index, value in enumerate(expected):
            assert_matches(actual[index], value, f"{path}[{index}]")
    else:
        assert actual == expected, f"{path}: {actual!r} != {expected!r}"


def jsonable(value: Any) -> Any:
    """Round-trip through JSON so tuples and the like compare as the WASM side sees them."""
    return json.loads(json.dumps(value))


@pytest.mark.parametrize(
    ("section", "cases"), [("statements", statements_cases), ("statements_analytics", analytics_cases)]
)
def test_python_matches_the_cross_host_golden(section: str, cases: Any) -> None:
    actual = jsonable(cases())
    if section == "statements":
        # Authored 100/120 revenues less 40/50 costs. Builder forecast is
        # 5% growth, 50% margin and 10% capex on a starting revenue of 100.
        assert actual["result.get"] == 70.0
        assert actual["result.get_scalar"] == 0.6
        assert actual["builder.values"] == [105.0, 52.5, 10.0, 10.5]
    else:
        # USD, 10% ACT/365.25 from January 1. Discount 100 over 364 days,
        # 110 plus the Gordon value of 1402.50 over 729. Sub-cent PV precision.
        assert actual["dcf"]["enterprise_value"] == pytest.approx(1341.4281163299675, abs=1e-8)
        assert actual["dcf"]["equity_value"] == pytest.approx(1341.4281163299675, abs=1e-8)
        # Uses 820, debt 500, proceeds 680. Peer sample [1, 2, 3, 4, 5.5].
        assert actual["lbo"]["funded"]["exit"]["funded_moic"] == 2.125
        assert actual["lbo"]["short"]["exit"]["funded_moic"] is None
        assert actual["lbo"]["insolvent"]["exit"]["funded_moic"] == 0.0
        stats = actual["comps_stats"]["peer_stats"][0]
        assert (stats["mean"], stats["median"], stats["q1"], stats["q3"]) == (3.1, 3.0, 2.0, 4.0)
        # 400 loss basis, 2/3/4 percentage points of annual marginal PD.
        # Quarter-midpoint PV at 5%. The stress case uses 3/4.5/6 points.
        assert actual["ecl"]["single"] == pytest.approx(7.807926574140965, abs=1e-11)
        assert actual["ecl"]["lifetime"] == pytest.approx(33.126146531106, abs=1e-11)
        assert actual["ecl"]["weighted"] == pytest.approx(39.7513758373272, abs=1e-11)
    expected = json.loads(EXPECTED_PATH.read_text())[section]
    assert_matches(actual, expected, section)


@pytest.mark.parametrize("scope", ["TL-A", "total"])
@pytest.mark.parametrize(
    ("component", "expected"),
    [
        ("interest_expense", 35.0),
        ("interest_expense_cash", 30.0),
        ("interest_expense_pik", 5.0),
        ("interest_income", 0.0),
        ("principal_payment", 100.0),
        ("debt_balance", 900.0),
        ("fees", 2.0),
        ("accrued_interest", 1.5),
    ],
)
def test_cashflow_component_lookup(scope: str, component: str, expected: float) -> None:
    cashflows = st.CapitalStructureCashflows.from_json(json.dumps(INPUTS["cs_cashflows"]))
    assert cashflows.get_component(component, scope, Q1) == expected


def test_cashflow_component_errors() -> None:
    cashflows = st.CapitalStructureCashflows.from_json(json.dumps(INPUTS["cs_cashflows"]))
    for component, scope, period in [("unknown", "TL-A", Q1), ("fees", "missing", Q1), ("fees", "total", Q2)]:
        with pytest.raises(RuntimeError):
            cashflows.get_component(component, scope, period)
    with pytest.raises(ValueError, match="period"):
        cashflows.get_component("fees", "total", "bad period")


def test_cashflow_lookup_preserves_currency_guards() -> None:
    payload = json.loads(json.dumps(INPUTS["cs_cashflows"]))
    payload["reporting_currency"] = None
    payload["totals"] = {}
    payload["totals_by_currency"] = {"USD": {}, "EUR": {}}
    cashflows = st.CapitalStructureCashflows.from_json(json.dumps(payload))
    assert cashflows.get_component("interest_expense", "TL-A", Q1) == 35.0
    with pytest.raises(RuntimeError, match="No total cashflow data"):
        cashflows.get_component("fees", "total", Q1)
    payload["by_instrument"]["TL-A"][Q1]["interest_expense_pik"]["currency"] = "EUR"
    cashflows = st.CapitalStructureCashflows.from_json(json.dumps(payload))
    with pytest.raises(RuntimeError, match="Currency mismatch"):
        cashflows.get_component("interest_expense", "TL-A", Q1)


def test_dated_dcf_reuses_results_for_grid_and_paths() -> None:
    """Pin the qualified DCF route and the same rectangular grid used by WASM."""
    from datetime import date

    day = date(2024, 12, 31)
    market = MarketContext()
    builder = st.ModelBuilder("qualified-dcf").periods("2025..2025").currency("USD")
    builder.source_snapshot("forecast-at-2024-close")
    builder.value_money("ufcf", [("2025", Money(100, "USD"))])
    model = builder.build()
    evaluation = st.Evaluator()
    results = evaluation.evaluate_with_market(model, market, day, day)
    request = sa.CorporateDcfRequest(
        cut=sa.StatementValuationCut(day, day, "USD"),
        inputs=sa.DcfInputs(wacc=0.10, terminal_value=sa.TerminalValueSpec.gordon_growth(0.02)),
        options=sa.DcfOptions(equity_bridge=sa.EquityBridge(total_debt=50.0, cash=0.0)),
        projection=sa.DcfProjection(
            terminal_date="2026-01-01",
            normalized_annual_fcff=sa.TerminalFcffBasis.authored(Money(100, "USD")),
            stable_growth_ceiling=0.08,
        ),
    )
    valuation = sa.evaluate_dcf_from_results(model, results, request)
    base = valuation.enterprise_value.amount
    assert base == pytest.approx(1249.77910868, abs=1e-7)
    [valuation_row] = valuation.to_arrow().to_records()
    assert valuation_row["currency"] == "USD"
    assert valuation_row["enterprise_value"] == pytest.approx(1249.77910868, abs=1e-7)
    assert valuation_row["diluted_shares"] is None
    assert valuation_row["equity_value_per_share"] is None
    axes = sa.DcfSensitivityGridSpec([0.09, 0.10], [0.015, 0.02, 0.095])
    grid_res = sa.dcf_sensitivity_grid(model, results, request, axes)
    grid = grid_res.to_pandas()
    arrow = grid_res.to_arrow()
    assert arrow.num_rows == 2
    assert arrow.column_names() == ["wacc", "0.015", "0.02", "0.095"]
    assert grid_res.to_pyarrow().column("0.095").null_count == 2
    assert grid_res.to_polars().height == 2
    assert grid.shape == (2, 3)
    assert grid.index.to_list() == [0.09, 0.10]
    assert grid.index.name == "wacc"
    assert grid.columns.to_list() == ["0.015", "0.02", "0.095"]
    # ACT/365.25 discounted explicit 100 at 365 days, then growing
    # perpetuity on 100 at 366 days. Same precision as the base case.
    assert grid.iloc[0, :2].tolist() == pytest.approx([1333.11905728, 1428.34030104], abs=1e-7)
    assert grid.iloc[1, :2].tolist() == pytest.approx([1176.26408586, 1249.77910868], abs=1e-7)
    assert grid.iloc[:, 2].isna().all()
    # Gordon inversion of the same worksheet: equity 1,450 plus debt 50 is EV
    # 1,500, so TV = (EV - PV of the flow) grown to day 366 and
    # g = (0.1 TV - 100) / (TV + 100) = 3.33453252442%.
    controls = {"driver_tolerance": 1e-12, "max_iterations": 100}
    spec = sa.DcfGoalSeekSpec(
        driver="terminal_growth",
        target="equity_value",
        target_value=Money(1450, "USD"),
        target_tolerance=Money(0.0001, "USD"),
        **controls,
    )
    assert spec.search is None
    implied = sa.dcf_goal_seek(model, request, spec, market)
    assert implied.solved_value == pytest.approx(0.0333453252442008, abs=1e-10)
    assert implied.achieved_value == implied.valuation.equity_value
    assert str(implied.residual.currency) == "USD"
    # The request's 8% growth ceiling is below WACC less 10 bp.
    assert implied.search == {"kind": "bracket", "lower": -0.1, "upper": 0.08}
    assert sa.DcfGoalSeekResult.from_json(implied.to_json()).to_json() == implied.to_json()
    per_share = sa.DcfGoalSeekSpec(
        driver="wacc", target="equity_value_per_share", target_value=145.0, target_tolerance=1e-6, **controls
    )
    with pytest.raises(ValueError, match="needs positive shares_outstanding"):
        sa.dcf_goal_seek(model, request, per_share)
    with pytest.raises(ValueError, match="must be an amount with a currency"):
        sa.DcfGoalSeekSpec(driver="wacc", target="equity_value", target_value=1.0, target_tolerance=0.1, **controls)
    unreachable = sa.DcfGoalSeekSpec(
        driver="terminal_growth",
        target="enterprise_value",
        target_value=Money(5000, "USD"),
        target_tolerance=Money(0.01, "USD"),
        search={"kind": "bracket", "lower": -0.1, "upper": 0.05},
        **controls,
    )
    # Worksheet EV: 499.9259 at -10% growth and 1,999.6323 at 5%.
    with pytest.raises(ValueError, match=r"it is 499\.92587\d* at -0\.1 and 1999\.63234\d* at 0\.05"):
        sa.dcf_goal_seek(model, request, unreachable)
    config = st.MonteCarloConfig(3, 7, ["ufcf"], [0.5], include_path_data=True)
    paths = evaluation.evaluate_monte_carlo(model, config, market, day, day)
    dist = sa.evaluate_dcf_monte_carlo(model, results, paths, request)
    sample = dist.to_pandas()
    quantiles = dist.quantiles_to_table()
    assert quantiles.num_rows == 1
    assert quantiles.column_names() == ["probability", "enterprise_value", "equity_value", "currency"]
    assert quantiles.to_records() == [
        {
            "probability": 0.5,
            "enterprise_value": pytest.approx(1249.77910868, abs=1e-7),
            "equity_value": pytest.approx(1199.77910868, abs=1e-7),
            "currency": "USD",
        }
    ]
    assert sample.columns.to_list() == ["path_id", "enterprise_value", "equity_value", "currency"]
    assert sample["path_id"].to_list() == [0, 1, 2]
    assert sample["enterprise_value"].to_list() == pytest.approx([1249.77910868] * 3, abs=1e-7)
    assert sample["equity_value"].to_list() == pytest.approx([1199.77910868] * 3, abs=1e-7)
    replacement = MarketContext().insert_price("NEW-QUOTE", 0.03)
    other_paths = evaluation.evaluate_monte_carlo(model, config, replacement, day, day)
    with pytest.raises(ValueError, match="market snapshot"):
        sa.evaluate_dcf_monte_carlo(model, results, other_paths, request)
