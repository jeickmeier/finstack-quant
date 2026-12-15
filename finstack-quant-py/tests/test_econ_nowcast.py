"""Check release timing, failed historical refits and attribution on the public forecast API."""

import json
from pathlib import Path

import pytest

from finstack_quant import econ


def test_factor_refit_attempts_and_attribution() -> None:
    path = Path(__file__).resolve().parents[2] / "finstack-quant/econ/examples/quarterly_borrower.json"
    spec = json.loads(path.read_text())
    day = next(d for d in spec["decisions"] if d["origin"] == 8102 and d["slot"] == "close")
    spec.update(
        decisions=[dict(day, horizons=[1], previous_cutoff=20320)],
        models=["dynamic"],
        targets=[t for t in spec["targets"] if t["name"] == "fcf"],
        scenarios=[],
        combinations=[],
        simulation=None,
    )
    settings = {
        "series": [{"name": name, "aggregation": "monthly"} for name in ("orders", "inputs", "fixing")]
        + [{"name": d["name"], "aggregation": "average"} for d in spec["drivers"]],
        "factors": 1,
        "max_iterations": 80,
        "tolerance": 0.001,
    }
    spec["nowcast"].update(rules=[], factor=settings)
    full = econ.forecast(spec)["decisions"][0]["nowcast"]
    assert full["errors"] == 50
    assert full["covariance"] is not None
    for row in full["rows"]:
        update = row["update"]
        assert row["update_reason"] is None
        assert sum(update[k] for k in ("prior", "revision", "news", "refit")) == pytest.approx(row["value"], abs=1e-12)
    settings["max_iterations"] = 24
    decision = econ.forecast(spec)["decisions"][0]
    limited = decision["nowcast"]
    assert limited["means"] == full["means"]
    assert limited["errors"] == 31
    assert len(limited["attempts"]) == 62
    failed = [a for a in limited["attempts"] if a["status"] == "convergence"]
    assert len(failed) == 19
    assert all(a["reason"] and len(a["outcome_ids"]) == 3 for a in failed)
    assert limited["covariance"] is None
    assert limited["reason"]
    assert not decision["paths"]
    assert any(a["status"] == "insufficient_history" for a in limited["attempts"])
