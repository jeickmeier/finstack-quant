"""Cross-host golden for ``evaluate_risk_budget_from_decomposition``.

The WASM twin is
``finstack-quant-wasm/tests/facade/risk_budget_from_decomposition_parity.test.mjs``:
both hosts read the same pinned decomposition and compare to the same result.

The independent normal calculation is documented in the read-only fixture.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.models.factor.risk import (
    PositionRiskDecomposition,
    RiskBudgetResult,
    evaluate_risk_budget,
    evaluate_risk_budget_from_decomposition,
    position_component_var,
    position_risk_report,
)

FIXTURE = Path(__file__).parent / "fixtures" / "risk_budget_from_decomposition.json"
PINNED = json.loads(FIXTURE.read_text(encoding="utf-8"))
REFERENCE = PINNED["reference"]
TARGETS = PINNED["targets"]
ABS_TOL = REFERENCE["absolute_tolerance"]


def _decomposition() -> PositionRiskDecomposition:
    return position_risk_report({
        "position_ids": ["A", "B"],
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": [0.6, 0.4], "covariance": [[0.04, 0.0], [0.0, 0.01]]},
    }).decomposition


def _assert_budget(result: RiskBudgetResult) -> None:
    actual = json.loads(result.to_json())
    assert actual["has_breach"] is REFERENCE["has_breach"]
    assert actual["total_overbudget"] == pytest.approx(REFERENCE["total_overbudget"], abs=ABS_TOL)
    for row, reference in zip(actual["positions"], REFERENCE["positions"], strict=True):
        assert row["position_id"] == reference["position_id"]
        assert row["breach"] is reference["breach"]
        for key in ("actual_component_var", "target_component_var", "utilization", "excess"):
            assert row[key] == pytest.approx(reference[key], abs=ABS_TOL)


def test_result_matches_the_record_pinned_for_both_hosts() -> None:
    decomposition = _decomposition()
    assert decomposition.portfolio_var == pytest.approx(REFERENCE["portfolio_var"], abs=ABS_TOL)
    assert decomposition.portfolio_es == pytest.approx(REFERENCE["portfolio_es"], abs=ABS_TOL)
    _assert_budget(evaluate_risk_budget_from_decomposition(decomposition, TARGETS, 1.1))
    replayed = PositionRiskDecomposition.from_json(json.dumps(PINNED["decomposition"]))
    wire = evaluate_risk_budget_from_decomposition(replayed, TARGETS, 1.1)
    _assert_budget(wire)
    assert json.loads(wire.to_json()) == PINNED["result"]


def test_component_lookup_and_both_budget_entry_points() -> None:
    decomposition = _decomposition()
    for position in REFERENCE["positions"]:
        assert position_component_var(decomposition, position["position_id"]) == pytest.approx(
            position["actual_component_var"], abs=ABS_TOL
        )
    _assert_budget(evaluate_risk_budget_from_decomposition(decomposition, TARGETS, 1.2))
    _assert_budget(
        evaluate_risk_budget(["A", "B"], [-0.1872534196352007, -0.0208059355150223], TARGETS, -0.20805935515022303, 1.2)
    )


def test_rejects_targets_that_do_not_cover_every_position() -> None:
    with pytest.raises(ValueError, match="target_var_share length"):
        evaluate_risk_budget_from_decomposition(_decomposition(), [1.0], 1.2)
