"""Check typed hierarchy evidence through the public scenario API."""

import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.scenarios import ApplicationReport, HierarchyTarget, ScenarioSpec, apply_scenario

_CASE = Path(__file__).resolve().parents[2] / "finstack-quant/scenarios/tests/data/hierarchy_overlap.json"


def test_hierarchy_overlap_and_strict_restore() -> None:
    case = json.loads(_CASE.read_text())
    market = MarketContext()
    for curve_id in ("A", "B"):
        market.insert(DiscountCurve.flat(curve_id, "2025-01-15", 0.04, "act_365f"))
    market.set_hierarchy(case["hierarchy"])
    spec = ScenarioSpec.from_json(json.dumps(case["scenario"]))
    result = apply_scenario(spec, market, "2025-01-15")
    assert result.market.hierarchy == case["hierarchy"]
    assert result.report.hierarchy_selections == case["selections"]
    assert result.report.expanded_operations == 6
    # Offline one-year factors and absolute tolerance rationale in hierarchy_overlap.json.
    assert result.market.get_discount("A").df(1.0) == pytest.approx(0.9559974818330999, abs=1e-14)
    assert result.market.get_discount("B").df(1.0) == pytest.approx(0.958390465520947, abs=1e-14)
    report = json.loads(result.report.to_json())
    report["hierarchy_selections"][0]["matched_depth"] = 2
    with pytest.raises(ValueError, match="matched path and depth"):
        ApplicationReport.from_json(json.dumps(report))


def test_hierarchy_rejects_duplicate_keys_and_extra_binding_fields() -> None:
    with pytest.raises(ValueError, match=r"duplicate|Duplicate"):
        HierarchyTarget.from_json('{"path":["Rates"],"path":["Credit"]}')
    market = MarketContext()
    invalid = json.loads(_CASE.read_text())["hierarchy"]
    invalid["roots"][0]["node"]["children"][0]["node"]["targets"][0]["currency"] = "USD"
    with pytest.raises(ValueError, match='string "currency", expected "kind" or "id"'):
        market.set_hierarchy(invalid)
    assert market.hierarchy is None


def test_first_direct_failure_precedes_later_hierarchy_binding() -> None:
    case = json.loads(_CASE.with_name("first_error.json").read_text())
    market = MarketContext().insert_equity_quote("SPX", 100.0, "USD")
    market.set_hierarchy(case["hierarchy"])
    spec = ScenarioSpec.from_json(json.dumps(case["scenario"]))
    with pytest.raises(KeyError, match="Market data not found: FIRST"):
        apply_scenario(spec, market, "2025-01-15")
    assert market.get_price("SPX") == 100.0


def test_hierarchy_uses_unicode_white_space_for_segments_and_keys() -> None:
    valid = {"roots": [{"name": "\ufeff", "node": {"tags": {"\ufeff": "USD"}}}]}
    market = MarketContext().set_hierarchy(valid)
    assert market.hierarchy == valid
    for invalid in [
        {"roots": [{"name": "\u0085", "node": {}}]},
        {"roots": [{"name": "Rates", "node": {"tags": {"\u0085": "USD"}}}]},
    ]:
        with pytest.raises(ValueError, match="whitespace-only"):
            market.set_hierarchy(invalid)
        assert market.hierarchy == valid
