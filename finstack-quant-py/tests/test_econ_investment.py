"""Exercise every investment research contract against its registered Rust example."""

from __future__ import annotations

import json
from pathlib import Path
import random
from typing import TypedDict

import pytest

from finstack_quant import econ

_GOLDEN = Path(__file__).resolve().parents[2] / "finstack-quant/econ/tests/golden"


class _Case(TypedDict):
    name: str
    input: str
    input_index: int
    output: str
    output_index: int


_METHODS: list[_Case] = json.loads((_GOLDEN / "investment_methods.json").read_text())


type _Json = dict[str, _Json] | list[_Json] | str | int | float | bool | None


def _compare(actual: _Json, expected: _Json) -> None:
    if isinstance(expected, dict):
        assert isinstance(actual, dict)
        assert actual.keys() == expected.keys()
        for key, value in expected.items():
            _compare(actual[key], value)
    elif isinstance(expected, list):
        assert isinstance(actual, list)
        for left, right in zip(actual, expected, strict=True):
            _compare(left, right)
    elif isinstance(expected, float):
        assert actual == pytest.approx(expected, rel=1e-8, abs=1e-10)
    else:
        assert type(actual) is type(expected)
        assert actual == expected


@pytest.mark.parametrize("case", _METHODS, ids=[f"{c['name']}-{c['input_index']}" for c in _METHODS])
def test_investment_contract(case: _Case) -> None:
    """Replay input and fit examples and reject unrecognized options."""
    method = getattr(econ, case["name"])
    spec = json.loads(econ.schema.get(case["input"]))["examples"][case["input_index"]]
    selector = case["output"]
    expected = json.loads(econ.schema.get(selector))["examples"][case["output_index"]]
    result = method(spec)
    assert not json.loads(econ.schema.validate(selector, json.dumps(result, allow_nan=False)))
    _compare(result, expected)
    with pytest.raises(ValueError, match="unknown_setting"):
        method({**spec, "unknown_setting": True})
    with pytest.raises(TypeError):
        method([spec])


@pytest.mark.parametrize(("two_step", "expected"), [(False, 0.3125), (True, 0.3119050218508013)])
def test_dynamic_panel_issuer_support(two_step: bool, expected: float) -> None:
    """Retain raw moments and peer errors when one slope depends on a single issuer."""
    spec = json.loads(econ.schema.get("dynamic_panel_spec.schema.json"))["examples"][0]
    spec["two_step"] = two_step
    spec["max_lag"] = 3 if two_step else 2
    spec["x"] = [float(f == 1 and t >= 3) for f, t in zip(spec["entities"], spec["periods"], strict=True)]
    spec["y"][1] = spec["y"][0]
    fit = econ.dynamic_panel(spec)
    assert fit["coefficients"][1] == pytest.approx(expected, abs=1e-10, rel=0)
    assert fit["std_errors"][0] is not None
    assert fit["std_errors"][0] > 0
    assert fit["std_errors"][1] is None
    assert fit["uncertainty_unavailable"] == "growth: not identified after an issuer deletion"
    assert fit["ar1"]["statistic"] is not None
    assert fit["ar2"]["statistic"] is not None


def test_published_and_saved_mixed_fits() -> None:
    """Both the published example and a JSON round trip must support prediction."""
    training = json.loads(econ.schema.get("mixed_effects_spec.schema.json"))["examples"][0]
    published = json.loads(econ.schema.get("mixed_effects_fit.schema.json"))["examples"][0]
    saved = json.loads(json.dumps(econ.mixed_effects(training), allow_nan=False))
    query = json.loads(econ.schema.get("predict_mixed_spec.schema.json"))["examples"][0]
    for fit in (published, saved):
        query["fit"] = fit
        query["issuer"] = "A"
        assert econ.predict_mixed(query)["mean"] == pytest.approx(2.25)
        query["issuer"] = "new"
        cold = econ.predict_mixed(query)
        assert cold["offset"] is None
        assert cold["mean"] == pytest.approx(4.0)
        fit["random"]["effects"][0]["weight"] = 0.1
        with pytest.raises(ValueError, match="mixed fit"):
            econ.predict_mixed(query)


def test_exported_penalized_intercept() -> None:
    """Two representations of the same training level must give the same predictions."""
    spec = json.loads(econ.schema.get("penalized_spec.schema.json"))["examples"][0]
    spec["splits"]["origins"] = []
    spec.update(lambdas=[0.01], x=[[0.1 + 0.2]] * 4 + [[0.3]] * 4, y=[0.0] * 4 + [1.0] * 4)
    model = econ.penalized(spec)["model"]
    assert model["coefficients"] == [0.0]
    predicted = econ.predict_penalized({"model": model, "names": spec["names"], "x": spec["x"]})
    assert predicted["mean"] == pytest.approx([0.5] * 8)


@pytest.mark.slow
def test_single_shock_null_replay() -> None:
    """Availability, not coverage, is the estimand for an unsupported one-date shock."""
    rng = random.Random(6)
    spec = json.loads(econ.schema.get("local_projection_spec.schema.json"))["examples"][0]
    spec["options"].update(horizons=[0], bootstrap=None, bandwidth=0, lags=0)
    for _ in range(2000):
        spec["rows"] = [
            {"period": t, "controls": [], "shock": float(t == 0), "outcome": rng.gauss(0, 1)} for t in range(101)
        ]
        response = econ.local_projection(spec)["responses"][0]
        assert response["effect"] is not None
        assert response["std_error"] is response["pointwise"] is response["simultaneous"] is None
        assert response["unavailable"]


def test_perfect_benchmark_and_trackers_keep_descriptive_results() -> None:
    """A perfect benchmark and exact market trackers cannot support relative tests."""
    spec = json.loads(econ.schema.get("predictive_spec.schema.json"))["examples"][0]
    spec["returns"] = [0.01] * 48
    forecast = econ.predictive(spec)
    assert len(forecast["forecasts"]) == 22
    assert "out_of_sample_r2" in forecast
    assert forecast["out_of_sample_r2"] is None
    assert forecast.get("comparison_unavailable") == (
        "Historical-mean squared error is zero or unresolved at input precision"
    )
    events = json.loads(econ.schema.get("event_study_spec.schema.json"))["examples"][0]
    sessions = list(range(300))
    market = [(i % 9 - 4) * 0.01 for i in sessions]
    assets = [{"issuer": str(i), "returns": market.copy(), "announcements": [62 + i]} for i in range(100)]
    events.update(sessions=sessions, market=market, assets=assets, estimation=60, gap=0, before=1, after=1)
    fit = econ.event_study(events)
    assert fit["matched"] == 100
    assert "mean_car" in fit
    assert fit["mean_car"] == pytest.approx(0.0, abs=1e-14)
    assert "std_error" in fit
    assert fit["std_error"] is None
    assert "p_value" in fit
    assert fit["p_value"] is None
    assert "lower" in fit
    assert fit["lower"] is None
    assert "upper" in fit
    assert fit["upper"] is None
    assert fit.get("unavailable") == "Clustered CAR variance is unresolved at market and security return precision"
    for i, asset in enumerate(events["assets"]):
        asset["returns"][62 + i] += (i + 1) * 1e-6
    assert econ.event_study(events).get("std_error") == pytest.approx(2.901149197588312e-6, abs=1e-14)
