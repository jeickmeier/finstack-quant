"""Cross-host pin for ``evaluate_risk_budget_from_decomposition``.

The WASM twin is
``finstack-quant-wasm/tests/facade/risk_budget_from_decomposition_parity.test.mjs``:
both hosts read the same pinned decomposition and compare to the same result.
``goldens/python/test_factor.py`` checks the same portfolio against independent values.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.models.factor.risk import PositionRiskDecomposition, evaluate_risk_budget_from_decomposition

FIXTURE = Path(__file__).parent / "fixtures" / "risk_budget_from_decomposition.json"
PINNED = json.loads(FIXTURE.read_text(encoding="utf-8"))


def _decomposition() -> PositionRiskDecomposition:
    return PositionRiskDecomposition.from_json(json.dumps(PINNED["decomposition"]))


def test_result_matches_the_record_pinned_for_both_hosts() -> None:
    result = evaluate_risk_budget_from_decomposition(_decomposition(), PINNED["targets"], 1.1)
    assert json.loads(result.to_json()) == PINNED["result"]


def test_rejects_targets_that_do_not_cover_every_position() -> None:
    with pytest.raises(ValueError, match="target_var_share length"):
        evaluate_risk_budget_from_decomposition(_decomposition(), {"A": 1.0}, 1.2)
