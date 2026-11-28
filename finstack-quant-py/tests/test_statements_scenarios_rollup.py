"""Forecast overrides, capital-structure scenarios, result rollups and formula-check data gaps."""

from __future__ import annotations

from datetime import date
import json

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.statements import (
    CheckSuiteSpec,
    Evaluator,
    FinancialModelSpec,
    ForecastSpec,
    ModelBuilder,
    NodeSpec,
    NodeType,
    RollupSpec,
)
from finstack_quant.statements_analytics import (
    ScenarioSet,
    evaluate_scenario_set,
    evaluate_scenario_set_with_market,
)
from finstack_quant.valuations.instruments import Bond

QUARTERS = [f"2025Q{q}" for q in range(1, 5)]


def _forecast_model() -> object:
    builder = ModelBuilder("forecast-scenarios")
    builder.periods("2025Q1..Q4", "2025Q1")
    builder.value("revenue", [("2025Q1", 100.0)])
    builder.forecast("revenue", ForecastSpec.growth(0.05))
    builder.compute("cogs", "revenue * 0.4")
    return builder.build()


def _bond_model() -> object:
    builder = ModelBuilder("bond-scenarios")
    builder.add_debt(
        "BOND",
        Bond.fixed(
            "BOND", Money(10_000.0, Currency("USD")), 0.05, date(2025, 1, 1), date(2030, 1, 1), "short_front", "USD-OIS"
        ),
    )
    builder.periods("2025Q1..Q4", None)
    builder.value("revenue", [(q, 1_000.0) for q in QUARTERS])
    builder.compute("interest", "cs.interest_expense.total")
    return builder.build()


def test_scenario_forecast_overrides_replace_the_forecast_spec() -> None:
    scenarios = ScenarioSet(
        {
            "base": {},
            "curve": {"revenue": ForecastSpec.curve([0.10, 0.0, -0.10])},
            "flat_cogs": {"cogs": ForecastSpec.forward_fill()},
        },
        parents={"flat_cogs": "curve"},
    )
    results = evaluate_scenario_set(_forecast_model(), scenarios)

    curve = [results.get("curve").get("revenue", q) for q in QUARTERS]
    assert curve == pytest.approx([100.0, 110.0, 110.0, 99.0])
    base_q4 = results.get("base").get("revenue", "2025Q4")
    assert base_q4 == pytest.approx(100.0 * 1.05**3)
    # The child inherits the parent's revenue curve and freezes COGS.
    child = results.get("flat_cogs")
    assert child.get("revenue", "2025Q4") == pytest.approx(99.0)
    assert [child.get("cogs", q) for q in QUARTERS] == pytest.approx([40.0] * 4)

    # The overrides survive the strict wire format.
    doc = json.loads(scenarios.to_json())
    assert doc["scenarios"]["curve"]["forecast_overrides"]["revenue"]["method"] == "curve_pct"
    assert ScenarioSet.from_json(scenarios.to_json()).names == ["base", "curve", "flat_cogs"]


def test_invalid_forecast_override_is_a_value_error() -> None:
    typo = ForecastSpec.from_json('{"method": "growth_pct", "params": {"rate": 0.05}}')
    spec_doc = json.loads(typo.to_json())
    spec_doc["params"]["rat"] = 0.1
    # A typed specification rejects the unknown parameter when it is read.
    with pytest.raises(ValueError, match="rat"):
        ScenarioSet.from_json(json.dumps({"scenarios": {"typo": {"forecast_overrides": {"revenue": spec_doc}}}}))


def test_scenarios_carry_capital_structure_cashflows() -> None:
    model = _bond_model()
    scenarios = ScenarioSet({"base": {}, "down": {"revenue": 900.0}})

    plain = evaluate_scenario_set(model, scenarios)
    priced = evaluate_scenario_set_with_market(model, scenarios, MarketContext(), "2025-01-01", "full_snapshot")

    for results in (plain, priced):
        for name in ("base", "down"):
            result = results.get(name)
            assert result.cs_cashflows is not None
            # The semi-annual coupon from 1 January pays on 1 July (Q3).
            assert result.get("interest", "2025Q3") == pytest.approx(250.0, rel=0.05)
    assert Evaluator().evaluate(model).cs_cashflows is not None


def test_market_scenarios_keep_pricing_date_and_observation_cutoff_separate() -> None:
    builder = ModelBuilder("scenario-cutoff")
    builder.periods("2025Q1..Q2", "2025Q1")
    builder.value("revenue", [("2025Q1", 100.0)])
    scenarios = ScenarioSet({"base": {}})
    market = MarketContext()
    as_of = "2025-06-30"
    publication = date(2025, 4, 25)

    builder.source_snapshot("quarterly-filings")
    builder.availability_dates("revenue", [("2025Q1", publication)])
    model = builder.build()
    with pytest.raises(TypeError, match="observation_cutoff"):
        evaluate_scenario_set_with_market(model, scenarios, market, as_of)
    document = json.loads(model.to_json())
    snapshot = document.pop("source_snapshot")
    with pytest.raises(ValueError, match="source_snapshot"):
        evaluate_scenario_set_with_market(
            FinancialModelSpec.from_json(json.dumps(document)), scenarios, market, as_of, publication
        )
    document["source_snapshot"] = snapshot
    document["nodes"]["revenue"].pop("availability_dates")
    with pytest.raises(ValueError, match="availability date"):
        evaluate_scenario_set_with_market(
            FinancialModelSpec.from_json(json.dumps(document)), scenarios, market, as_of, publication
        )

    before = evaluate_scenario_set_with_market(model, scenarios, market, as_of, "2025-04-24").get("base")
    on = evaluate_scenario_set_with_market(model, scenarios, market, as_of, publication).get("base")
    full = evaluate_scenario_set_with_market(model, scenarios, market, as_of, "full_snapshot").get("base")

    assert before.get("revenue", "2025Q1") is None
    assert on.get("revenue", "2025Q1") == full.get("revenue", "2025Q1") == 100.0
    assert before.provenance["observation_cutoff"] == {"through": "2025-04-24"}
    assert before.provenance["valuation_date"] == as_of
    assert full.provenance["observation_cutoff"] == "full_snapshot"


def test_quarterly_results_roll_up_to_annual() -> None:
    builder = ModelBuilder("rollup")
    builder.periods("2025Q1..Q4", None)
    builder.value("revenue", list(zip(QUARTERS, [100.0, 110.0, 120.0, 130.0], strict=True)))
    builder.value("cash", list(zip(QUARTERS, [10.0, 20.0, 30.0, 40.0], strict=True)))
    builder.compute("ebitda", "revenue * 0.3")
    builder.compute("margin", "ebitda / revenue")
    model = builder.build()
    quarterly = Evaluator().evaluate(model)

    methods = {"revenue": "sum", "cash": "period_end", "ebitda": "sum", "margin": "formula"}
    spec = RollupSpec("annual", methods)
    annual = quarterly.rollup(model, spec)

    assert annual.get("revenue", "2025") == pytest.approx(460.0)
    assert annual.get("ebitda", "2025") == pytest.approx(138.0)
    assert annual.get("cash", "2025") == pytest.approx(40.0)
    assert annual.get("margin", "2025") == pytest.approx(0.3)
    # A spec loaded from JSON gives the same rollup; JSON text is not a spec.
    assert quarterly.rollup(model, RollupSpec.from_json(spec.to_json())).get("cash", "2025") == pytest.approx(40.0)
    assert RollupSpec.from_json(spec.to_json()).methods == methods
    with pytest.raises(TypeError, match="RollupSpec"):
        quarterly.rollup(model, spec.to_json())
    # Nothing is summed by default: a line with no method fails the rollup.
    with pytest.raises(ValueError, match=r"revenue, ebitda.*no rollup method"):
        quarterly.rollup(model, RollupSpec("annual", {"cash": "period_end", "margin": "formula"}))
    # The rolled result names its source run, methods and periods.
    assert annual.provenance is None
    provenance = annual.rollup_provenance
    assert provenance["source_run"] == quarterly.provenance
    assert provenance["frequency"] == "annual"
    assert provenance["methods"] == methods
    assert provenance["source_periods"] == {"2025": QUARTERS}
    assert quarterly.rollup_provenance is None

    builder = ModelBuilder("partial")
    builder.periods("2025Q2..Q4", None)
    builder.value("revenue", [(q, 1.0) for q in QUARTERS[1:]])
    partial = builder.build()
    partial_results = Evaluator().evaluate(partial)
    with pytest.raises(ValueError, match="incomplete"):
        partial_results.rollup(partial, spec)
    with pytest.raises(ValueError, match="closing"):
        RollupSpec("annual", {"cash": "closing"})


def test_formula_check_reports_insufficient_data_instead_of_failing() -> None:
    builder = ModelBuilder("checks")
    builder.periods("2025Q1..Q2", None)
    builder.value("revenue", [("2025Q1", 100.0), ("2025Q2", 120.0)])
    model = builder.build()
    suite = CheckSuiteSpec.from_json(
        json.dumps({
            "name": "growth",
            "builtin_checks": [],
            "formula_checks": [
                {
                    "id": "growth_cap",
                    "name": "Growth below 50%",
                    "category": "internal_consistency",
                    "severity": "error",
                    "mode": "predicate",
                    "scope": "all_periods",
                    "formula": "revenue / lag(revenue, 1) - 1 < 0.5",
                    "message_template": "Growth above 50% in {period}",
                }
            ],
        })
    )
    report = Evaluator().with_checks(suite).evaluate(model).check_report

    # The period could not be judged: the report is incomplete, not passed.
    assert report.outcome == "incomplete"
    assert not report.passed
    assert report.total_findings == 1
    (finding,) = report.findings_by_severity("warning")
    assert finding.period == "2025Q1"
    assert "incomplete for 2025Q1" in finding.message


def _declared_model() -> object:
    builder = ModelBuilder("declared")
    builder.periods("2025Q1..Q4", None)
    for node_id, node_type, rollup, tags, formula in [
        ("revenue", NodeType.value(), "sum", ["income_statement"], None),
        ("cash", NodeType.value(), "period_end", [], None),
        ("tagged_balance", NodeType.value(), "sum", ["balance_sheet"], None),
        ("margin", NodeType.calculated(), "formula", [], "cash / revenue"),
    ]:
        values = None
        if formula is None:
            values = dict(zip(QUARTERS, [10.0, 20.0, 30.0, 40.0], strict=True))
        builder.insert_node(
            NodeSpec(
                node_id=node_id,
                node_type=node_type,
                values=values,
                formula_text=formula,
                tags=tags,
                rollup=rollup,
            )
        )
    return builder.build()


def test_a_line_declares_its_rollup_method_on_the_node() -> None:
    model = _declared_model()
    assert model.get_node("cash").rollup == "period_end"
    assert model.get_node("revenue").rollup == "sum"
    quarterly = Evaluator().evaluate(model)

    annual = quarterly.rollup(model, RollupSpec("annual"))
    assert annual.get("cash", "2025") == pytest.approx(40.0)
    assert annual.get("margin", "2025") == pytest.approx(40.0 / 100.0)
    # A tag decides nothing: this balance-tagged line declares sum, so it sums.
    assert annual.get("tagged_balance", "2025") == pytest.approx(100.0)

    # A spec entry overrides the declaration.
    assert quarterly.rollup(model, RollupSpec("annual", {"cash": "sum"})).get("cash", "2025") == pytest.approx(100.0)

    # declared_methods lists declarations only and rolls up to the same numbers.
    listed = RollupSpec.declared_methods(model, "annual")
    assert listed.methods == {"revenue": "sum", "cash": "period_end", "tagged_balance": "sum", "margin": "formula"}
    assert quarterly.rollup(model, listed).get("margin", "2025") == annual.get("margin", "2025")


def test_builder_lines_roll_up_with_their_declared_method() -> None:
    values = list(zip(QUARTERS, [10.0, 20.0, 30.0, 40.0], strict=True))
    builder = ModelBuilder("builder-declared")
    builder.periods("2025Q1..Q4", None)
    builder.value("flow", values).rollup("flow", "sum")
    builder.value("balance", values).rollup("balance", "period_end")
    builder.compute("ratio", "balance / flow").rollup("ratio", "formula")
    mixed = builder.mixed("mixed_balance").values(values).rollup("period_end")
    builder = mixed.build()
    model = builder.mixed("mixed_flow").values(values).rollup("sum").build().build()
    assert model.get_node("mixed_balance").rollup == "period_end"

    annual = Evaluator().evaluate(model).rollup(model, RollupSpec("annual"))
    assert annual.get("flow", "2025") == pytest.approx(100.0)
    assert annual.get("balance", "2025") == pytest.approx(40.0)
    assert annual.get("ratio", "2025") == pytest.approx(0.4)
    assert annual.get("mixed_balance", "2025") == pytest.approx(40.0)


def test_builder_rollup_rejects_unknown_nodes_and_methods() -> None:
    builder = ModelBuilder("rejects")
    builder.periods("2025Q1..Q4", None)
    with pytest.raises(ValueError, match="ghost"):
        builder.rollup("ghost", "sum")
    builder.value("cash", [(QUARTERS[0], 1.0)])
    with pytest.raises(ValueError, match="closing"):
        builder.rollup("cash", "closing")
    with pytest.raises(ValueError, match="closing"):
        builder.mixed("other").rollup("closing")


def test_rollup_rejects_a_declared_formula_without_a_formula() -> None:
    builder = ModelBuilder("no-formula")
    builder.periods("2025Q1..Q4", None)
    builder.insert_node(
        NodeSpec(
            node_id="revenue",
            node_type=NodeType.value(),
            values=dict(zip(QUARTERS, [1.0, 2.0, 3.0, 4.0], strict=True)),
            rollup="formula",
        )
    )
    model = builder.build()
    with pytest.raises(ValueError, match="'revenue'"):
        Evaluator().evaluate(model).rollup(model, RollupSpec("annual"))
    with pytest.raises(ValueError, match="closing"):
        NodeSpec(node_id="revenue", node_type=NodeType.value(), rollup="closing")
