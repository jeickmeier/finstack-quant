"""Statements behaviour Rust owns for both hosts.

Mirrors ``finstack-quant-wasm/tests/facade/statements_rust_owned.test.mjs``:
the same inputs go through the Python bindings and must produce the same
results (model ingest and validation, ``GoalSeekResult``, ``DependencyTree``,
``DcfOptions`` inputs, non-finite sentinels, strict mappings).
"""

from __future__ import annotations

import json
import pickle
from typing import TYPE_CHECKING

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.statements import (
    CheckConfig,
    CheckSuiteSpec,
    EcfSweepSpec,
    Evaluator,
    FinancialModelSpec,
    FormulaCheckSpec,
    PikToggleSpec,
)
from finstack_quant.statements_analytics import (
    CompanyMetrics,
    CorporateDcfRequest,
    DcfInputs,
    DcfOptions,
    DcfProjection,
    DcfShockReport,
    DependencyTracer,
    DependencyTree,
    EquityBridge,
    ForecastMetrics,
    GoalSeekResult,
    GoalSeekSpec,
    StatementValuationCut,
    TerminalValueSpec,
    ThreeStatementPolicy,
    backtest_forecast,
    compute_multiple,
    dcf_sensitivity_on_results,
    evaluate_dcf,
    explain_formula,
    goal_seek,
    percentile_rank,
    run_checks,
    run_credit_underwriting_checks,
)

if TYPE_CHECKING:
    from finstack_quant._wire.statements_analytics import DcfSensitivityShocks


def usd(amount: float) -> dict[str, str]:
    return {"amount": str(amount), "currency": "USD"}


Q1 = {"id": "2025Q1", "start": "2025-01-01", "end": "2025-04-01", "is_actual": False}
Q2 = {"id": "2025Q2", "start": "2025-04-01", "end": "2025-07-01", "is_actual": False}


def goal_seek_model() -> FinancialModelSpec:
    document = json.dumps({
        "id": "goal-seek",
        "source_snapshot": "goal-seek-test-forecast",
        "schema_version": 1,
        "periods": {"calendar": "gregorian", "periods": [Q1]},
        "nodes": {
            "revenue": {"node_id": "revenue", "node_type": "value", "values": {"2025Q1": 100}},
            "profit": {"node_id": "profit", "node_type": "calculated", "formula_text": "revenue * 0.5"},
        },
    })
    return FinancialModelSpec.from_json(document)


def dcf_model() -> FinancialModelSpec:
    document = json.dumps({
        "id": "dcf",
        "source_snapshot": "dcf-test-forecast",
        "schema_version": 1,
        "meta": {"currency": "USD"},
        "periods": {
            "calendar": "gregorian",
            "periods": [
                {"id": "2025", "start": "2025-01-01", "end": "2026-01-01", "is_actual": False},
                {"id": "2026", "start": "2026-01-01", "end": "2027-01-01", "is_actual": False},
            ],
        },
        "nodes": {
            "ufcf": {"node_id": "ufcf", "node_type": "value", "values": {"2025": usd(100), "2026": usd(110)}},
            "ebitda": {"node_id": "ebitda", "node_type": "value", "values": {"2025": usd(50), "2026": usd(60)}},
        },
    })
    return FinancialModelSpec.from_json(document)


EXIT_MULTIPLE = TerminalValueSpec.exit_multiple(8.0, 999.0)


def test_goal_seek_returns_the_rust_result_with_one_update_model_owner() -> None:
    updated = goal_seek(
        goal_seek_model(),
        GoalSeekSpec(
            target={"kind": "cell", "node": "profit", "period": "2025Q1"},
            target_value=60.0,
            target_tolerance=1e-7,
            driver={"kind": "cell", "node": "revenue", "period": "2025Q1"},
            driver_tolerance=1e-10,
            max_iterations=100,
            search={"kind": "bracket", "lower": 0.0, "upper": 200_000.0},
            as_of="2024-12-31",
            observed_through="2024-12-31",
            update_model=True,
        ),
    )
    assert updated.solved_value == pytest.approx(120.0)
    assert updated.model is not None
    wire = json.loads(updated.to_json())
    assert wire["target_value"] == 60.0
    assert wire["achieved_value"] == pytest.approx(60.0, abs=1e-12)
    assert wire["solved_run"]["run_id"] != wire["original_run"]["run_id"]
    # Solve diagnostics: the residual of the reported driver, its tolerance and the evaluation count.
    assert updated.target_tolerance == pytest.approx(1e-7)
    assert abs(updated.residual) <= updated.target_tolerance
    assert updated.evaluations >= 3
    solved = Evaluator().evaluate(updated.model)
    assert solved.get("profit", "2025Q1") == pytest.approx(60.0, abs=1e-12)
    assert updated.residual == pytest.approx(0.0, abs=1e-12)
    restored = GoalSeekResult.from_json(updated.to_json())
    assert (restored.residual, restored.evaluations, restored.achieved_value) == (
        updated.residual,
        updated.evaluations,
        updated.achieved_value,
    )
    assert wire["model"]["nodes"]["revenue"]["values"]["2025Q1"] == pytest.approx(120.0)
    assert GoalSeekResult.from_json(updated.to_json()).solved_value == pytest.approx(120.0)
    assert pickle.loads(pickle.dumps(updated)).solved_value == pytest.approx(120.0)  # noqa: S301 - trusted in-process round trip

    bare = goal_seek(
        goal_seek_model(),
        GoalSeekSpec(
            target={"kind": "cell", "node": "profit", "period": "2025Q1"},
            target_value=60.0,
            target_tolerance=1e-7,
            driver={"kind": "cell", "node": "revenue", "period": "2025Q1"},
            driver_tolerance=1e-10,
            max_iterations=100,
            search={"kind": "bracket", "lower": 1.0, "upper": 200.0},
            as_of="2024-12-31",
            observed_through="2024-12-31",
            update_model=False,
        ),
    )
    assert bare.model is None
    assert json.loads(bare.to_json())["model"] is None
    assert GoalSeekResult.from_json(bare.to_json()).model is None

    wire["model"]["periods"]["periods"] = []
    with pytest.raises(ValueError, match="at least one period"):
        GoalSeekResult.from_json(json.dumps(wire))

    # update_model has no binding-invented default: the Rust GoalSeekSpec requires it.
    with pytest.raises(ValueError, match="update_model"):
        goal_seek(
            goal_seek_model(),
            GoalSeekSpec(
                target={"kind": "cell", "node": "profit", "period": "2025Q1"},
                target_value=60.0,
                target_tolerance=1e-7,
                driver={"kind": "cell", "node": "revenue", "period": "2025Q1"},
                driver_tolerance=1e-10,
                max_iterations=100,
                search={"kind": "bracket", "lower": 0.0, "upper": 200_000.0},
                as_of="2024-12-31",
                observed_through="2024-12-31",
            ),
        )


def _dcf_request(options: DcfOptions) -> CorporateDcfRequest:
    return CorporateDcfRequest(
        cut=StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
        inputs=DcfInputs(wacc=0.1, terminal_value=EXIT_MULTIPLE),
        projection=DcfProjection(terminal_date="2026-12-31"),
        options=options,
    )


def test_dcf_shocks_take_the_rust_dcf_options() -> None:
    model = dcf_model()
    results = Evaluator().evaluate_with_market(model, MarketContext(), "2025-01-01", "2025-01-01")
    shocks: DcfSensitivityShocks = {
        "wacc": {"low": "0.01", "high": "0.01"},
        "terminal": {"parameter": "exit_multiple", "shocks": {"kind": "absolute", "low": "1", "high": "1"}},
    }

    # The forecast has no balance sheet. Supply the dated claims directly.
    claims = EquityBridge(total_debt=0.0, cash=0.0)
    explicit = dcf_sensitivity_on_results(model, results, _dcf_request(DcfOptions(equity_bridge=claims)), shocks)
    request = _dcf_request(DcfOptions(equity_bridge=claims, exit_multiple_metric_node="ebitda"))
    by_node = dcf_sensitivity_on_results(model, results, request, shocks)
    # Eight turns of 999 or the final 60 of EBITDA, with the 364/729-day cashflows below.
    assert explicit.baseline_enterprise_value.amount == pytest.approx(6789.427910516, abs=1e-8)
    assert by_node.baseline_enterprise_value.amount == pytest.approx(578.7329482387905, abs=1e-8)

    pair = next(pair for pair in by_node.pairs if pair.parameter_id == "exit_multiple")
    assert (pair.low.level, pair.high.level) == (7, 9)
    low, high = pair.low.change, pair.high.change
    assert low is not None
    assert high is not None
    # One turn of 60 EBITDA, discounted at 10% for 729 ACT/365.25 days.
    assert low.amount == pytest.approx(-49.606189795, abs=1e-8)
    assert high.amount == pytest.approx(49.606189795, abs=1e-8)
    restored = DcfShockReport.from_json(by_node.to_json())
    assert restored.to_json() == by_node.to_json()
    assert pickle.loads(pickle.dumps(by_node)).to_json() == by_node.to_json()  # noqa: S301
    table = by_node.to_arrow().to_pyarrow()
    assert table["direction"].to_pylist() == ["low", "high", "low", "high"]
    with pytest.raises(ValueError, match="exit_multiple_bump"):
        DcfOptions.from_json('{"exit_multiple_bump":{"relative":0.1}}')


def test_evaluate_dcf_exports_the_working_behind_enterprise_value() -> None:
    request = _dcf_request(DcfOptions(equity_bridge=EquityBridge(total_debt=25.0, cash=0.0)))
    result = evaluate_dcf(dcf_model(), request)
    assert result.wacc == 0.1
    rows = result.periods
    assert [row["period_id"] for row in rows] == ["2025", "2026"]
    assert [row["date"] for row in rows] == ["2025-12-31", "2026-12-31"]
    assert [row["free_cash_flow"] for row in rows] == [100.0, 110.0]
    # Hand worksheet, ACT/365.25, 364 and 729 days from January 1.
    # Use binary precision for raw rows, sub-cent precision for money.
    for row, years, factor, pv in zip(
        rows,
        [0.9965776865160849, 1.995893223819302],
        [0.909387485924007, 0.8267698299091351],
        [90.9387485924007, 90.94468129000485],
        strict=True,
    ):
        assert row["discount_years"] == pytest.approx(years, rel=1e-14)
        assert row["discount_factor"] == pytest.approx(factor, rel=1e-14)
        assert row["present_value"] == pytest.approx(pv, rel=1e-14)
    assert result.pv_explicit.amount == pytest.approx(181.883429882, abs=1e-8)
    assert result.enterprise_value.amount == pytest.approx(6789.427910516, abs=1e-8)
    assert result.terminal_value.amount == 7992.0
    assert result.terminal_discount_years == pytest.approx(1.995893223819302, rel=1e-14)
    assert result.terminal_value_pv.amount == pytest.approx(6607.544480634, abs=1e-8)
    # Gross debt and cash are reported separately and net to net debt.
    bridge = result.equity_bridge
    assert (bridge.total_debt, bridge.cash) == (25.0, 0.0)
    assert result.net_debt.amount == 25.0
    assert result.equity_value.amount == pytest.approx(6764.427910516, abs=1e-8)

    frame = result.to_pandas()
    assert result.to_polars().height == 1
    assert result.to_arrow().num_rows == 1
    assert list(frame.columns[-7:]) == [
        "wacc",
        "pv_explicit",
        "terminal_value",
        "total_debt",
        "cash",
        "terminal_discount_years",
        "implied_exit_multiple",
    ]
    assert frame["pv_explicit"].iloc[0] == pytest.approx(181.883429882, abs=1e-8)
    restored = type(result).from_json(result.to_json())
    assert [row["period_id"] for row in restored.periods] == ["2025", "2026"]
    assert [row["present_value"] for row in restored.periods] == pytest.approx([row["present_value"] for row in rows])
    assert restored.equity_bridge.total_debt == 25.0


def test_explain_formula_reports_the_cell_source() -> None:
    document = json.dumps({
        "id": "explain",
        "schema_version": 1,
        "periods": {"calendar": "gregorian", "periods": [{**Q1, "is_actual": True}, Q2]},
        "nodes": {
            "revenue": {
                "node_id": "revenue",
                "node_type": "mixed",
                "values": {"2025Q1": 100},
                "forecast": {"method": "growth_pct", "params": {"rate": 0.05}},
            },
            "cogs": {"node_id": "cogs", "node_type": "calculated", "formula_text": "revenue * 0.4"},
            "gross_profit": {"node_id": "gross_profit", "node_type": "calculated", "formula_text": "revenue - cogs"},
        },
    })
    model = FinancialModelSpec.from_json(document)
    results = Evaluator().evaluate(model)

    actual = explain_formula(model, results, "revenue", "2025Q1")
    assert (actual.source, actual.forecast, actual.breakdown) == ("value", None, [])

    forecast = explain_formula(model, results, "revenue", "2025Q2")
    assert forecast.final_value == pytest.approx(105.0)
    assert forecast.source == "forecast"
    assert forecast.forecast == {"method": "growth_pct", "params": {"rate": 0.05}}
    assert "Source: forecast" in forecast.to_text()

    # A sum/difference formula is a signed step trace that reconciles to the value.
    profit = explain_formula(model, results, "gross_profit", "2025Q2")
    assert profit.source == "formula"
    assert [(step.component, step.operation) for step in profit.breakdown] == [("revenue", "+"), ("cogs", "-")]
    assert [step.value for step in profit.breakdown] == [105.0, 42.0]
    assert profit.final_value == 63.0
    # Any other formula lists its components without an operation.
    cogs = explain_formula(model, results, "cogs", "2025Q2")
    assert [(step.component, step.operation) for step in cogs.breakdown] == [("revenue", None)]


def test_model_ingest_is_rust_from_json() -> None:
    empty = json.dumps({
        "id": "empty",
        "schema_version": 1,
        "periods": {"calendar": "gregorian", "periods": []},
        "nodes": {},
    })
    with pytest.raises(ValueError, match="at least one period"):
        FinancialModelSpec.from_json(empty)
    # Model JSON text is not a model: it goes through the loader.
    with pytest.raises(TypeError, match="FinancialModelSpec"):
        DependencyTracer(empty)
    with pytest.raises(ValueError, match="validation failed") as malformed:
        FinancialModelSpec.from_json("{")
    assert "JSON parse error" in malformed.value.report["diagnostics"][0]["message"]


def test_capital_structure_sub_specs_validate() -> None:
    with pytest.raises(ValueError, match="sweep_fraction"):
        EcfSweepSpec(cash_measure="ebitda", sweep_fraction=5.0, facilities="all_eligible").validate()
    EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities="all_eligible").validate()
    with pytest.raises(ValueError, match="elections"):
        PikToggleSpec(liquidity_metric="cash", threshold=1.0, elections=[]).validate()
    PikToggleSpec(
        liquidity_metric="cash", threshold=1.0, elections=[{"instrument_id": "TL", "pik_fraction": "1"}]
    ).validate()


def test_compute_multiple_treats_none_as_missing() -> None:
    metrics = CompanyMetrics("subject", {"enterprise_value": 8500.0, "ebitda": 1000.0, "revenue": None})
    assert compute_multiple(metrics, "ev_ebitda") == 8.5
    incomplete = CompanyMetrics("subject", {"enterprise_value": 8500.0, "ebitda": None})
    assert compute_multiple(incomplete, "ev_ebitda") is None
    assert percentile_rank(values=[1.0, 2.0, 3.0, 4.0], value=2.5) == 0.5


def test_non_finite_values_use_the_nan_sentinel() -> None:
    metrics = backtest_forecast([0.0, 0.0], [1.0, 2.0])
    # An undefined MAPE (every actual is zero) is Rust `None` / JSON null, as in WASM; it is not a NaN sentinel.
    assert json.loads(metrics.to_json())["mape"] is None
    assert metrics.mape_effective_n == 0
    restored = ForecastMetrics.from_json(metrics.to_json())
    assert restored.mape is None
    assert pickle.loads(pickle.dumps(metrics)).mape is None  # noqa: S301 - trusted in-process round trip

    document = json.dumps({
        "id": "lag",
        "schema_version": 1,
        "periods": {"calendar": "gregorian", "periods": [Q1, Q2]},
        "nodes": {
            "revenue": {"node_id": "revenue", "node_type": "value", "values": {"2025Q1": 100, "2025Q2": 110}},
            "lagged": {"node_id": "lagged", "node_type": "calculated", "formula_text": "lag(revenue, 1)"},
        },
    })
    model = FinancialModelSpec.from_json(document)
    results = Evaluator().evaluate(model)
    with pytest.raises(KeyError, match=r"is unavailable \(missing_input\)"):
        explain_formula(model, results, "lagged", "2025Q1")
    # Statement warnings are the serde objects WASM returns, not Debug text.
    assert results.warnings == [{"non_finite_value": {"node_id": "lagged", "period": "2025Q1", "value": "nan"}}]


def test_policies_reject_unknown_keys_and_the_removed_node_keys() -> None:
    with pytest.raises(ValueError, match="coverage_min_warning"):
        run_credit_underwriting_checks(goal_seek_model(), "full_snapshot", {"coverage_min_warning": 2.0})
    with pytest.raises(ValueError, match="debt_node"):
        run_credit_underwriting_checks(goal_seek_model(), "full_snapshot", {"debt_node": "revenue"})


def test_check_specs_have_no_python_only_defaults_or_grammar() -> None:
    fields = {
        "id": "x",
        "name": "x",
        "category": "internal_consistency",
        "severity": "error",
        "mode": "predicate",
        "scope": "all_periods",
        "formula": "revenue > 0",
        "message_template": "m",
    }
    for required in ("category", "severity", "mode", "scope"):
        with pytest.raises(ValueError, match=required):
            FormulaCheckSpec(**{key: value for key, value in fields.items() if key != required})
    spec = FormulaCheckSpec(**fields)
    assert json.loads(spec.to_json()) == fields
    assert (spec.mode, spec.scope, spec.eligibility, spec.tolerance) == ("predicate", "all_periods", None, None)
    with pytest.raises(ValueError, match="dict"):
        CheckSuiteSpec("s", builtin_checks=["non_finite"])  # type: ignore[list-item]
    suite = CheckSuiteSpec("s", builtin_checks=[{"type": "non_finite", "nodes": "all"}], formula_checks=[spec])
    report = run_checks(goal_seek_model(), "full_snapshot", suite)
    assert report.total_findings == 0
    with pytest.raises(ValueError, match="cash_node"):
        ThreeStatementPolicy(cash_node="cash")  # type: ignore[call-arg]
    assert json.loads(CheckConfig().to_json()) == json.loads(CheckConfig(0.0, 0.0, 0.0, "info").to_json())


def test_dependency_tree_is_the_rust_tree_and_text_is_named() -> None:
    tracer = DependencyTracer(goal_seek_model())
    tree = tracer.dependency_tree("profit")
    assert isinstance(tree, DependencyTree)
    assert json.loads(tree.to_json()) == {
        "node_id": "profit",
        "formula": "revenue * 0.5",
        "children": [{"node_id": "revenue", "formula": None, "children": []}],
    }
    assert tracer.dependency_tree_text("profit") == "profit (revenue * 0.5)\n└── revenue\n"
    assert DependencyTree.from_json(tree.to_json()).children[0].node_id == "revenue"
