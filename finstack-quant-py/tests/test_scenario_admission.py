"""Checked scenario admission, block ordering and delivered-effect accounting."""

import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.scenarios import ApplicationReport, OperationSpec, ScenarioSpec, apply_scenario, compose_scenarios


def test_explicit_identity_priorities_and_ties() -> None:
    first = ScenarioSpec("a+b", [OperationSpec.equity_price_pct(["A"], 10.0)])
    last = ScenarioSpec("c", [OperationSpec.equity_price_pct(["A"], -10.0)], priority=10)
    middle = ScenarioSpec("b+c", [OperationSpec.equity_price_pct(["A"], 5.0)], priority=5)
    block = compose_scenarios("block", [last, first])
    nested = compose_scenarios("whole", [middle, block, first])
    assert (nested.id, nested.priority, nested.resolution_mode) == ("whole", 0, "most_specific_wins")
    assert [json.loads(op.to_json())["pct"] for op in nested.operations] == [10.0, -10.0, 10.0, 5.0]
    assert compose_scenarios("empty", []).id == "empty"
    with pytest.raises(ValueError, match="ID"):
        compose_scenarios(" ", [])
    with pytest.raises(ValueError, match="resolution_mode"):
        compose_scenarios("mixed", [first, ScenarioSpec("empty", [], resolution_mode="cumulative")])


def test_duplicate_attributes_and_boolean_moves_are_rejected_before_coercion() -> None:
    with pytest.raises(ValueError, match="duplicate attribute"):
        OperationSpec.instrument_price_pct_by_attr([("sector", "health"), ("sector", "tech")], -5.0)
    with pytest.raises(TypeError, match="bool"):
        OperationSpec.curve_parallel_bp("discount", "USD-OIS", True)
    with pytest.raises(TypeError, match="bool"):
        OperationSpec.curve_node_bp("discount", "USD-OIS", [("1Y", False)], "exact")
    with pytest.raises(TypeError, match="bool"):
        ScenarioSpec("priority", [], priority=True)


def test_detachment_selectors_distinguish_booleans_from_whole_basis_points() -> None:
    for selectors in ([True], [False], [700, True]):
        with pytest.raises(TypeError, match="bool"):
            OperationSpec.base_corr_bucket_pts("CDX", 0.0, selectors)
    operation = OperationSpec.base_corr_bucket_pts("CDX", 0.0, [1])
    operation.validate()
    selectors = json.loads(operation.to_json())["detachment_bp"]
    assert selectors == [1]
    assert type(selectors[0]) is int


def test_structured_credit_requires_a_model_at_construction_and_scenario_ingress() -> None:
    with pytest.raises(ValueError, match="at least one of prepayment_spec"):
        OperationSpec.structured_credit_assumptions()
    with pytest.raises(ValueError, match="at least one of prepayment_spec"):
        ScenarioSpec.from_json('{"id":"empty","operations":[{"kind":"structured_credit_assumptions"}]}')


def test_standalone_operation_wire_rejects_invalid_fields_and_nonfinite_sizes() -> None:
    for operation in (
        OperationSpec.equity_price_pct(["A"], float("nan")),
        OperationSpec.curve_node_bp("discount", "USD-OIS", [("1Y", float("inf"))], "exact"),
    ):
        with pytest.raises(ValueError, match="finite"):
            operation.to_json()
        with pytest.raises(ValueError, match="finite"):
            operation.__reduce__()
    with pytest.raises(ValueError, match="-100%"):
        OperationSpec.from_json('{"kind":"equity_price_pct","ids":["A"],"pct":-125}')
    with pytest.raises(ValueError, match="duplicate"):
        OperationSpec.from_json('{"kind":"equity_price_pct","ids":["A"],"pct":1,"pct":2}')
    wipeout = OperationSpec.from_json('{"kind":"equity_price_pct","ids":["A"],"pct":-100}')
    assert json.loads(wipeout.to_json()) == {"kind": "equity_price_pct", "ids": ["A"], "pct": -100.0}


def test_cancellation_keeps_deliveries_but_only_invalidates_changed_levels() -> None:
    # SCENARIOS-017 independent example. Integer prices, doubling and halving
    # are exact in binary64. The zero instruction is admitted but unchanged.
    market = MarketContext().insert_equity_quote("A", 100.0, "USD").insert_equity_quote("B", 80.0, "USD")
    spec = ScenarioSpec(
        "cancel",
        [
            OperationSpec.equity_price_pct(["A", "B"], 100.0),
            OperationSpec.equity_price_pct(["A"], -50.0),
            OperationSpec.equity_price_pct(["B"], 0.0),
        ],
    )
    applied = apply_scenario(spec, market, "2025-01-15")
    assert applied.market.get_price("A") == 100.0
    assert applied.market.get_price("B") == 160.0
    assert market.get_price("B") == 80.0
    report = applied.report
    assert (report.user_operations, report.expanded_operations) == (3, 3)
    assert report.operations_applied == 4
    assert (report.changed_actions, report.unchanged_actions, report.changed_effects) == (2, 1, 3)
    assert report.changes["market_targets"] == [{"kind": "equity_price", "spot_id": "B"}]
    assert [
        (row["operation_index"], row["phase"], row["shock_start"], row["shock_count"], row["changed_effects"])
        for row in report.actions
    ] == [(0, "market", 0, 2, 2), (1, "market", 2, 1, 1), (2, "market", 3, 1, 0)]
    assert [shock["level_change"] for shock in report.applied_shocks] == [
        {"before": 100.0, "after": 200.0},
        {"before": 80.0, "after": 160.0},
        {"before": 200.0, "after": 100.0},
        {"before": 160.0, "after": 160.0},
    ]
    wire = json.loads(report.to_json())
    assert ApplicationReport.from_json(report.to_json()).changed_effects == 3
    for key in (
        "user_operations",
        "expanded_operations",
        "operations_applied",
        "changed_actions",
        "unchanged_actions",
        "changed_effects",
    ):
        with pytest.raises(ValueError, match="action"):
            ApplicationReport.from_json(json.dumps({**wire, key: 0}))
    for mutation in (
        {"market_targets": []},
        {"market_targets": [{"kind": "equity_price", "spot_id": "A"}]},
        {"changed_instrument_indices": [0]},
        {"statement_nodes": ["income"]},
        {"full_reprice_reason": "fx_routing", "all_dirty": True},
        {"refresh_reporting_fx": True},
    ):
        tampered = json.loads(report.to_json())
        tampered["changes"].update(mutation)
        with pytest.raises(ValueError, match="invalidation"):
            ApplicationReport.from_json(json.dumps(tampered))
    for key in ("operation_index", "shock_start", "shock_count", "changed_effects"):
        tampered = json.loads(report.to_json())
        tampered["actions"][1][key] = 0
        with pytest.raises(ValueError, match="action"):
            ApplicationReport.from_json(json.dumps(tampered))


@pytest.mark.parametrize(
    "operation",
    [
        {"kind": "curve_node_bp", "curve_kind": "discount", "curve_id": "USD-OIS", "nodes": [["5Y", 10]]},
        {"kind": "vol_index_node_pts", "curve_id": "VIX", "nodes": [["1M", 2]]},
        {"kind": "commodity_curve_node_pct", "curve_id": "WTI", "nodes": [["1Y", 5]]},
    ],
)
def test_scenario_json_requires_explicit_match_mode(operation: dict[str, object]) -> None:
    with pytest.raises(ValueError, match="match_mode"):
        ScenarioSpec.from_json(json.dumps({"id": "missing", "operations": [operation]}))


def test_standalone_curve_delivery_binds_owner_and_shock_unit() -> None:
    market = MarketContext()
    market.insert(DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f"))
    spec = ScenarioSpec("rates", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", 25.0)])
    report = apply_scenario(spec, market, "2025-01-15").report
    encoded = report.to_json()
    wire = json.loads(encoded)
    assert wire["applied_shocks"][0]["shock"]["unit"] == "bp"
    wire["applied_shocks"][0]["shock"]["unit"] = "percent"
    with pytest.raises(ValueError, match="action"):
        ApplicationReport.from_json(json.dumps(wire))
    wire = json.loads(encoded)
    wire["applied_shocks"][0]["applies_to"]["target"]["curve_kind"] = "forward"
    wire["changes"]["market_targets"][0]["curve_kind"] = "forward"
    with pytest.raises(ValueError, match="action"):
        ApplicationReport.from_json(json.dumps(wire))
    wire = json.loads(encoded)
    assert wire["actions"][0]["curve"]["request"]["bp"] == 25.0
    wire["actions"][0]["curve"]["request"]["bp"] = 30.0
    wire["applied_shocks"][0]["shock"]["value"] = 30.0
    with pytest.raises(ValueError, match="action"):
        ApplicationReport.from_json(json.dumps(wire))
