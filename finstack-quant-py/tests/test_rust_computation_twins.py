"""Cross-host fixtures for the Rust computations bound in both hosts by slice S21.

The expected values are asserted identically by
``finstack-quant-wasm/tests/facade/rust_computation_twins.test.mjs``.
"""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.cashflows.builder import abs_to_smm
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.portfolio import (
    Constraint,
    MetricExpr,
    Objective,
    PerPositionMetric,
    Portfolio,
    PortfolioError,
    PortfolioOptimizationResult,
    PortfolioOptimizationSpec,
    WeightingScheme,
    optimize_portfolio,
    rebalance_from_spec,
)
from finstack_quant.statements import (
    Evaluator,
    FinancialModelSpec,
    ForecastSpec,
    ModelBuilder,
    MonteCarloConfig,
    MonteCarloResults,
)
from finstack_quant.valuations.instruments import Bond

MODEL = {
    "id": "facade-model",
    "periods": {
        "calendar": "gregorian",
        "periods": [{"id": "2025Q1", "start": "2025-01-01", "end": "2025-04-01", "is_actual": False}],
    },
    "nodes": {"revenue": {"node_id": "revenue", "node_type": "value", "values": {"2025Q1": 100000.0}}},
    "schema_version": 1,
}


def test_abs_to_smm_is_bound_on_builder() -> None:
    assert abs_to_smm(0.015, 1) == 0.015
    assert abs_to_smm(0.015, 11) == 0.01764705882352941
    with pytest.raises(ValueError, match="speed"):
        abs_to_smm(1.5, 1)


def test_dated_schedule_convention_and_missing_node_come_from_rust() -> None:
    model = FinancialModelSpec.from_json(json.dumps(MODEL))
    result = Evaluator().evaluate(model)
    cell = {"status": "value", "value": 100000.0, "source": "value"}
    assert result.to_dated_schedule("revenue", "end") == [
        {"date": datetime.date(2025, 3, 31), "period_id": "2025Q1", "cell": cell}
    ]
    assert result.to_dated_schedule("revenue", "start")[0]["date"] == datetime.date(2025, 1, 1)
    with pytest.raises(KeyError):
        result.to_dated_schedule("ebitda", "end")
    with pytest.raises(ValueError, match="start"):
        result.to_dated_schedule("revenue", "middle")


def test_pricing_flows_negate_an_outflow_magnitude_once_and_require_every_period() -> None:
    document = json.loads(json.dumps(MODEL))
    document["periods"]["periods"].append({
        "id": "2025Q2",
        "start": "2025-04-01",
        "end": "2025-07-01",
        "is_actual": False,
    })
    document["nodes"]["capex"] = {
        "node_id": "capex",
        "node_type": "value",
        "values": {"2025Q1": {"amount": "125.01", "currency": "USD"}},
    }
    result = Evaluator().evaluate(FinancialModelSpec.from_json(json.dumps(document)))
    selection = {
        "node_id": "capex",
        "currency": "USD",
        "sign": "outflow_magnitude",
        "periods": ["2025Q1"],
        "date_convention": "end",
    }
    [(day, amount)] = result.to_pricing_flows(selection)
    assert (day, amount.amount, str(amount.currency)) == (datetime.date(2025, 3, 31), -125.01, "USD")
    with pytest.raises(ValueError, match=r"2025Q2.*missing"):
        result.to_pricing_flows({**selection, "periods": ["2025Q1", "2025Q2"]})
    with pytest.raises(ValueError, match="no implicit FX"):
        result.to_pricing_flows({**selection, "currency": "EUR"})
    with pytest.raises(KeyError):
        result.to_pricing_flows({**selection, "node_id": "ebitda"})


def test_financial_model_content_hash_matches_wasm() -> None:
    model = FinancialModelSpec.from_json(json.dumps(MODEL))
    assert model.content_hash() == "sha256:5d8f9b944f73668fc8590bceef25885b8181c55c1274ca4f77b83f0f313542af"


def test_canonical_model_identity_preserves_exact_metadata() -> None:
    # Independent hashlib vectors over the typed document with one metadata entry.
    model = FinancialModelSpec.from_json(json.dumps(MODEL))
    for n, expected in [
        (-0.0, "sha256:4aa1c3f8acee0bddfea697b2b4b21278c924345200a73707bce4c67c5f1239ad"),
        (0, "sha256:7c73a673e5eff651cf6456b1d09402b0dd838d2fd77d2358a7c4b58522992926"),
        (18446744073709551615, "sha256:508d4da7631ed84501858058e26d9481efc58b315e74f3a93b81a303e3e4d3ab"),
    ]:
        assert model.with_meta("n", n).content_hash() == expected
    for invalid in [18446744073709551616, -9223372036854775809, {1: True, "1": False}]:
        with pytest.raises(ValueError, match=r"invalid value|integer|duplicate"):
            model.with_meta("n", invalid)


def test_breach_probability_survives_from_json_with_path_data() -> None:
    builder_ = ModelBuilder("mc")
    builder_.periods("2025Q1..Q4", "2025Q1")
    model = (
        builder_
        .mixed("revenue")
        .values([("2025Q1", 100.0)])
        .forecast(ForecastSpec.normal(100.0, 10.0, 7))
        .build()
        .build()
    )
    live = Evaluator().evaluate_monte_carlo(model, MonteCarloConfig(200, 42, ["revenue"], include_path_data=True))
    assert live.breach_probability("revenue", 410.0) == 0.28
    restored = MonteCarloResults.from_json(live.to_json())
    assert restored.breach_probability("revenue", 410.0) == 0.28
    without_paths = Evaluator().evaluate_monte_carlo(model, MonteCarloConfig(200, 42, ["revenue"]))
    assert MonteCarloResults.from_json(without_paths.to_json()).breach_probability("revenue", 410.0) is None


def _book() -> dict:
    def zero(instrument_id: str, notional: float, maturity: str) -> dict:
        bond = Bond.zero_coupon(instrument_id, Money(notional, "USD"), "2024-01-15", maturity, "periodic(1)", "USD-OIS")
        return json.loads(bond.to_json())["instrument"]

    return {
        "id": "book",
        "name": "Book",
        "base_currency": "USD",
        "as_of": "2024-01-15",
        "entities": {"E": {"id": "E", "name": None}},
        "positions": [
            {
                "position_id": "A",
                "entity_id": "E",
                "instrument_id": "ZC-A",
                "instrument_spec": zero("ZC-A", 1_000_000.0, "2029-01-15"),
                "quantity": 1.0,
                "unit": "units",
            },
            {
                "position_id": "B",
                "entity_id": "E",
                "instrument_id": "ZC-B",
                "instrument_spec": zero("ZC-B", 500_000.0, "2027-01-15"),
                "quantity": 1.0,
                "unit": "units",
            },
        ],
    }


def test_portfolio_input_errors_keep_their_rust_kind() -> None:
    """Constraint and replay-timeline validation raise ``PortfolioError``, as Rust's kind says."""
    from finstack_quant.portfolio import PositionFilter, replay_portfolio

    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", datetime.date(2024, 1, 15), 0.04, "act_365f"))
    objective = Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.constant(1.0)))
    portfolio = Portfolio.from_json(json.dumps(_book()))
    # Plain constraint variants are validated by the optimizer, for typed and
    # JSON-built constraints alike.
    for constraint, needle in [
        (Constraint.weight_bounds(filter=PositionFilter.all(), min=1.0, max=0.0), "weight bounds"),
        (Constraint.max_turnover(max_turnover=-1.0), "max_turnover"),
        (Constraint.budget(float("nan")), "budget"),
        (Constraint.from_json('{"budget":{"rhs":-1.0}}'), "budget"),
    ]:
        spec = PortfolioOptimizationSpec(portfolio, objective).with_constraint(constraint)
        with pytest.raises(PortfolioError, match=needle):
            optimize_portfolio(spec, market)
    # UnitScaling never gets a synthesized budget.
    unit_spec = PortfolioOptimizationSpec(portfolio, objective).with_weighting(WeightingScheme.UNIT_SCALING)
    with pytest.raises(PortfolioError, match="UnitScaling") as exc_info:
        optimize_portfolio(unit_spec, market)
    assert "MO-9" not in str(exc_info.value)
    with pytest.raises(PortfolioError, match="max_share"):
        Constraint.exposure_limit(key="rating", value="AAA", max_share=2.0)
    with pytest.raises(PortfolioError, match="min_share"):
        Constraint.exposure_minimum(key="rating", value="AAA", min_share=-1.0)

    with pytest.raises(PortfolioError, match="strictly ascending"):
        replay_portfolio(
            portfolio,
            [(datetime.date(2024, 1, 17), market), (datetime.date(2024, 1, 16), market)],
            {"mode": "pv_only"},
        )


def test_infeasible_rebalance_raises_portfolio_error() -> None:
    """``rebalance_from_spec`` raises the Rust-owned ``PortfolioError`` for an infeasible result."""
    from finstack_quant.portfolio import PositionFilter

    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", datetime.date(2024, 1, 15), 0.04, "act_365f"))
    spec = (
        PortfolioOptimizationSpec(
            Portfolio.from_json(json.dumps(_book())),
            Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.constant(1.0))),
        )
        .with_weighting(WeightingScheme.NOTIONAL_WEIGHT)
        .with_constraint(Constraint.budget(1.0))
        .with_constraint(Constraint.weight_bounds(filter=PositionFilter.all(), min=0.0, max=0.1))
    )
    result = optimize_portfolio(spec, market)
    assert result.status.kind == "infeasible"
    assert result.label is None
    with pytest.raises(PortfolioError, match="infeasible"):
        rebalance_from_spec(spec, result)

    labeled = optimize_portfolio(spec.with_label("demo-opt"), market)
    assert labeled.label == "demo-opt"


def test_rebalanced_portfolio_is_identical_after_result_reconstruction() -> None:
    """Rebalancing uses the matching spec for both live and reconstructed results."""
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", datetime.date(2024, 1, 15), 0.04, "act_365f"))
    spec = (
        PortfolioOptimizationSpec(
            Portfolio.from_json(json.dumps(_book())),
            Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.constant(1.0))),
        )
        .with_weighting(WeightingScheme.NOTIONAL_WEIGHT)
        .with_constraint(Constraint.budget(1.0))
    )
    result = optimize_portfolio(spec, market)
    restored = PortfolioOptimizationResult.from_json(result.to_json())
    live_json = rebalance_from_spec(spec, result).to_json()
    restored_json = rebalance_from_spec(spec, restored).to_json()
    assert restored_json == live_json
    assert [p["quantity"] for p in json.loads(restored_json)["positions"]] == [0.0, 3.0]

    foreign = json.loads(restored.to_json())
    foreign["implied_quantities"]["ZZZ"] = 1.0
    with pytest.raises(PortfolioError, match="ZZZ"):
        rebalance_from_spec(spec, PortfolioOptimizationResult.from_json(json.dumps(foreign)))
