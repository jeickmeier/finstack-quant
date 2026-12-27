from __future__ import annotations

import json

import pytest

from finstack_quant.scenarios import (
    CurveKind,
    OperationSpec,
    ScenarioSpec,
    TemplateMetadata,
    build_from_template,
    build_template_component,
    compose_scenarios,
    list_builtin_template_metadata,
)


def _time_roll_scenario(
    scenario_id: str,
    period: str,
    priority: int,
) -> ScenarioSpec:
    operation = OperationSpec.time_roll_forward(period)
    return ScenarioSpec(
        scenario_id,
        [operation],
        priority=priority,
        resolution_mode="cumulative",
    )


def test_scenario_spec_runtime_doc_describes_resolution_contract() -> None:
    doc = ScenarioSpec.__doc__
    assert doc
    assert "resolution_mode" in doc
    assert "most_specific_wins" in doc
    assert "cumulative" in doc
    assert "ValueError" in doc


def test_scenario_spec_rejects_retired_hazard_bump_mode() -> None:
    with pytest.raises(ValueError, match=r"unknown field.*hazard_bump_mode"):
        ScenarioSpec.from_json('{"id":"legacy","operations":[],"hazard_bump_mode":"first_order_shift"}')


def test_scenario_spec_exposes_resolution_mode() -> None:
    spec = ScenarioSpec(
        "cumulative-shock",
        [],
        resolution_mode="cumulative",
    )
    assert spec.resolution_mode == "cumulative"
    with pytest.raises(ValueError, match=r"invalid resolution_mode 'nope'.*most_specific_wins.*cumulative"):
        ScenarioSpec("bad", [], resolution_mode="nope")


def test_scenario_spec_preserves_typed_operations() -> None:
    operation = OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0)
    spec = ScenarioSpec("rates", [operation])

    assert len(spec.operations) == 1
    assert spec.operations[0].kind == "curve_parallel_bp"
    assert spec.operations[0] == operation
    assert '"curve_kind":"discount"' in spec.to_json()


def test_scenario_spec_json_roundtrip_is_typed_and_equal() -> None:
    built = ScenarioSpec("typed", [], name="Typed")
    parsed = ScenarioSpec.from_json(built.to_json())

    assert isinstance(parsed, ScenarioSpec)
    assert parsed.id == "typed"
    assert parsed.name == "Typed"
    assert parsed.operations == []
    assert parsed == built
    assert parsed != ScenarioSpec("other", [])


def test_template_helpers_return_typed_values() -> None:
    metadata = list_builtin_template_metadata()

    assert isinstance(metadata, list)
    assert metadata
    for template in metadata:
        assert isinstance(template, TemplateMetadata)
        assert template == TemplateMetadata.from_json(template.to_json())
        built = build_from_template(template.id)
        assert isinstance(built, ScenarioSpec)
        assert built.id == template.id
        assert len(template.components) == 5
        for component_id in template.components:
            component = build_template_component(template.id, component_id)
            assert isinstance(component, ScenarioSpec)
            assert component.id == component_id


def test_missing_template_and_component_raise_key_error() -> None:
    with pytest.raises(KeyError, match="no-such-template"):
        build_from_template("no-such-template")
    with pytest.raises(KeyError, match="no-such-component"):
        build_template_component("gfc_2008", "no-such-component")


def test_compose_scenarios_rejects_duplicate_time_rolls() -> None:
    specs = [
        _time_roll_scenario("roll_1m", "1M", 0),
        _time_roll_scenario("roll_3m", "3M", 1),
    ]

    with pytest.raises(ValueError, match="TimeRollForward"):
        compose_scenarios(specs)


def test_time_roll_period_is_validated_eagerly() -> None:
    bad = OperationSpec.time_roll_forward("three months")
    with pytest.raises(ValueError, match="tenor"):
        bad.validate()
    with pytest.raises(ValueError, match="Operation 0"):
        ScenarioSpec("bad-roll", [bad])


def test_node_shock_match_mode_defaults_to_interpolate() -> None:
    curve_default = OperationSpec.curve_node_bp("discount", "USD-OIS", [("5Y", 10.0)])
    vol_default = OperationSpec.vol_index_node_pts("VIX", [("1M", 2.0)])

    assert '"match_mode":"interpolate"' in curve_default.to_json()
    assert '"match_mode":"interpolate"' in vol_default.to_json()
    assert curve_default == OperationSpec.curve_node_bp("discount", "USD-OIS", [("5Y", 10.0)], match_mode="interpolate")
    assert vol_default == OperationSpec.vol_index_node_pts("VIX", [("1M", 2.0)], match_mode="interpolate")
    assert 'defaults to ``"interpolate"``' in (OperationSpec.curve_node_bp.__doc__ or "").casefold()
    assert 'defaults to ``"interpolate"``' in (OperationSpec.vol_index_node_pts.__doc__ or "").casefold()


def test_retarget_binds_template_placeholders_and_keeps_unbound_ones() -> None:
    template = build_template_component("gfc_2008", "gfc_2008_credit")
    bound = template.retarget({"USD-HY": "ACME-HZD", "USD-SOFR": "USD-OIS", "NOT-IN-TEMPLATE": "X"})
    ops = [json.loads(op.to_json()) for op in bound.operations]
    assert [(op["curve_id"], op["discount_curve_id"]) for op in ops] == [
        ("USD-IG", "USD-OIS"),
        ("ACME-HZD", "USD-OIS"),
    ]
    assert bound.id == template.id
    with pytest.raises(ValueError, match="Operation 0"):
        template.retarget({"USD-SOFR": " "})
