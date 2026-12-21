"""Check release timing, failed historical refits and attribution on the public forecast API."""

import json
from pathlib import Path

import pytest

from finstack_quant import econ


def test_factor_refit_attempts_and_attribution() -> None:
    path = Path(__file__).resolve().parents[2] / "finstack-quant/econ/examples/quarterly_borrower.json"
    data = json.loads(path.read_text())
    day = next(d for d in data["decisions"] if d["origin"] == 8102 and d["slot"] == "close")
    settings = {
        "series": [{"name": name, "aggregation": "monthly"} for name in ("orders", "inputs", "fixing")]
        + [{"name": d["name"], "aggregation": "average"} for d in data["drivers"]],
        "factors": 1,
        "max_iterations": 80,
        "tolerance": 0.001,
    }
    spec = {
        "entity": "macro",
        "targets": ["output", "cost", "rate"],
        "releases": data["releases"],
        "monthly": data["nowcast"]["monthly"],
        "rules": [],
        "factor": settings,
        "calendar": data["calendar"],
        "first": day["origin"],
        "last": day["origin"],
        "period_end": day["period_end"],
        "cutoff": day["cutoff"],
        "previous_cutoff": 20320,
        "min_history": data["nowcast"]["min_history"],
        "min_errors": data["nowcast"]["min_errors"],
    }
    full = econ.nowcast(spec)
    assert full["errors"] == 50
    assert full["covariance"] is not None
    # Dense Gaussian conditioning in R using the factors.R design with
    # three monthly indicators and three quarterly averages. No revisions
    # were released between the two cutoffs. Allow 1e-12 for EM rounding.
    expected = [
        (0.007081143895319046, 0.00006211604876625761, -0.00003681693253176042, 0.007106443011553543),
        (0.007809125821652981, 0.00004280071225719068, -0.00002404673390715012, 0.007827879800003022),
        (0.04186064380922482, 0.00002225346507402082, -0.00001178169781199112, 0.04187111557648685),
    ]
    for row, (prior, news, refit, value) in zip(full["rows"], expected, strict=True):
        update = row["update"]
        assert row["update_reason"] is None
        assert update is not None
        assert update["prior"] == pytest.approx(prior, abs=1e-12)
        assert update["revision"] == pytest.approx(0, abs=1e-12)
        assert update["news"] == pytest.approx(news, abs=1e-12)
        assert update["refit"] == pytest.approx(refit, abs=1e-12)
        assert row["value"] == pytest.approx(value, abs=1e-12)
    settings["max_iterations"] = 24
    limited = econ.nowcast(spec)
    assert limited["means"] == full["means"]
    assert limited["errors"] == 31
    assert len(limited["attempts"]) == 62
    failed = [a for a in limited["attempts"] if a["status"] == "convergence"]
    assert len(failed) == 19
    assert all(a["reason"] and len(a["outcome_ids"]) == 3 for a in failed)
    assert limited["covariance"] is None
    assert limited["reason"]
    assert any(a["status"] == "insufficient_history" for a in limited["attempts"])


def _macro_path() -> dict:
    return {
        "name": "base",
        "names": ["rate", "output"],
        "first": 10,
        "mean": [0.045, 0.007, 0.044, 0.004, 0.043, 0.005],
        "covariance": [0.0] * 36,
        "lags": 1,
        "spectral_radius": 0.5,
        "coefficients": [],
        "innovation_covariance": [],
        "innovations": [],
        "n_obs": 0,
        "restrictions": [],
        "fixed_parameters": True,
    }


def test_splice_drivers_appends_path_means_in_fit_order() -> None:
    rows = econ.splice_drivers(
        spec={
            "names": ["output", "rate"],
            "drivers": [(8, [0.010, 0.047]), (9, [0.009, 0.046])],
            "path": _macro_path(),
            "end": 11,
        }
    )
    assert [(period, list(values)) for period, values in rows] == [
        (8, [0.010, 0.047]),
        (9, [0.009, 0.046]),
        (10, [0.007, 0.045]),
        (11, [0.004, 0.044]),
    ]
    with pytest.raises(ValueError, match="end 13"):
        econ.splice_drivers({"names": ["output"], "path": _macro_path(), "end": 13})
    with pytest.raises(ValueError, match="no driver named"):
        econ.splice_drivers({"names": ["cost"], "path": _macro_path(), "end": 10})
