"""Admitted horizon CDS replay through the public calibration and scenario APIs."""

import json
from pathlib import Path

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario

ROOT = Path(__file__).resolve().parents[2] / "finstack-quant"


def test_horizon_credit_replay_reprices_the_qualified_par_quotes() -> None:
    case = json.loads((ROOT / "scenarios/tests/data/hazard_replay.json").read_text())
    envelope = json.loads((ROOT / "calibration/examples/market_bootstrap/03_single_name_hazard.json").read_text())
    source = calibrate(envelope).market
    result = apply_scenario(ScenarioSpec.from_json(json.dumps(case["scenario"])), source, case["as_of"])
    curve = result.market.get_hazard("ISSUER-A-CDS")
    roll = result.report.time_roll
    assert roll is not None
    assert roll["new_date"] == "2026-06-08"
    delivery = result.report.actions[3]["curve"]
    assert delivery is not None
    assert len(delivery["par_spreads"]) == 5
    # Independent horizon quote and survival budgets from the Rust controls.
    for row, (quote_id, date, bp, survival) in zip(delivery["par_spreads"], case["controls"], strict=True):
        assert row["id"] == quote_id
        assert row["pillar_date"] == date
        assert abs(row["delta_bp"] - 25.0) < 1e-8
        assert abs(row["after_bp"] - bp) < 1e-4
        assert abs(curve.sp(date) - survival) < 1e-6


def test_separate_credit_run_rejects_a_stale_discount_dependency() -> None:
    """Separate rates and credit actions do not share the original market."""
    envelope = json.loads((ROOT / "calibration/examples/market_bootstrap/03_single_name_hazard.json").read_text())
    source = calibrate(envelope).market
    rates = ScenarioSpec("rates", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", 35.0)])
    credit = ScenarioSpec("credit", [OperationSpec.curve_parallel_bp("par_cds", "ISSUER-A-CDS", 25.0, "USD-OIS")])
    # The original 10Y quote is 155 bp. A standalone 25 bp shift binds
    # the same contract and discount dependency before the market changes.
    admitted = apply_scenario(credit, source, "2026-05-08")
    delivery = admitted.report.actions[0]["curve"]
    assert delivery is not None
    ten_year = delivery["par_spreads"][-1]
    assert ten_year["id"] == "ISSUER-A-CDS-10Y"
    assert ten_year["before_bp"] == 155.0
    assert ten_year["after_bp"] == 180.0

    shifted = apply_scenario(rates, source, "2026-05-08").market
    with pytest.raises(
        ValueError, match="zero-shock hazard replay differs from the original evaluator, dependencies or accepted fit"
    ):
        apply_scenario(credit, shifted, "2026-05-08")
