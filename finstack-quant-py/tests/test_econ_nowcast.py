"""Check release timing, failed historical refits and attribution on the public forecast API."""

from collections import Counter
import importlib.util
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


def test_releases_as_of_selects_versions_visible_on_the_cutoff_day() -> None:
    def release(key: str, name: str, available: int, value: float) -> dict[str, object]:
        fields = {"id": key, "entity": "macro", "name": name, "period": 8001}
        return {**fields, "period_end": 91, "available": available, "value": value}

    releases = [
        release("b2", "rate", 130, 0.05),
        release("a1-revised", "output", 121, 0.03),
        release("a1", "output", 120, 0.02),
    ]
    spec = {"releases": releases, "entity": "macro", "names": ["output", "rate"], "last": 8001, "cutoff": 120}
    assert econ.releases_as_of(spec=spec) == [
        {"period": 8001, "values": [0.02, None], "ids": ["a1", None], "available": [120, None]}
    ]
    assert econ.releases_as_of(spec={**spec, "cutoff": 130}) == [
        {"period": 8001, "values": [0.03, 0.05], "ids": ["a1-revised", "b2"], "available": [121, 130]}
    ]
    with pytest.raises(ValueError, match="duplicate ID"):
        econ.releases_as_of({**spec, "releases": [*releases, releases[-1]]})


def test_quarterly_borrower_replay_records_every_attempt() -> None:
    path = Path(__file__).resolve().parents[1] / "examples/scripts/quarterly_borrower.py"
    module = importlib.util.spec_from_file_location("quarterly_borrower", path)
    assert module is not None
    assert module.loader is not None
    example = importlib.util.module_from_spec(module)
    module.loader.exec_module(example)

    fixture = json.loads(example.FIXTURE.read_text(encoding="utf-8"))
    decisions = [d for d in fixture["decisions"] if d["id"] >= "2023-01-01"]
    simulation = {**fixture["simulation"], "replications": 49}
    schedule, forecasts = example.replay(example.Archive(fixture), decisions, simulation)
    assert (len(schedule), len(forecasts)) == (51, 408)
    for row in forecasts:
        assert (row["value"] is None) == ("reason" in row)
    # The Rust and JavaScript tests expect the same counts.
    assert Counter(row["model"] for row in forecasts if row["value"] is not None) == {
        "management": 39,
        "seasonal": 39,
        "supplied": 5,
        "dynamic": 51,
        "arima": 51,
        "quantile": 50,
        "equal": 36,
        "inverse_mse": 7,
    }
    # Independent seasonal OLS on conditional VAR means, in USD.
    dynamic = next(r for r in forecasts if (r["schedule_id"], r["model"]) == ("2025-09-30-h1", "dynamic"))
    assert dynamic["value"] == pytest.approx(6164987.4789035935, abs=0.001)
