"""Check investment schema replay, independent financial controls and error handling."""

from __future__ import annotations

import json
from pathlib import Path
import random
from typing import TypedDict

import pytest

from finstack_quant import econ

_DATA = Path(__file__).resolve().parents[2] / "finstack-quant/econ/tests/data"


class _Case(TypedDict):
    name: str
    input: str
    input_index: int
    output: str
    output_index: int


_METHODS: list[_Case] = json.loads((_DATA / "investment/investment_methods.json").read_text())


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
    """Check wire compatibility with the registered examples and reject unrecognized options."""
    method = getattr(econ, case["name"])
    spec = json.loads(econ.schema.get(case["input"]))["examples"][case["input_index"]]
    selector = case["output"]
    expected = json.loads(econ.schema.get(selector))["examples"][case["output_index"]]
    result = method(spec)
    if isinstance(result, (econ.RegimeFit, econ.EvaluateSignalsFit)):
        result = json.loads(result.to_json())
    assert not json.loads(econ.schema.validate(selector, json.dumps(result, allow_nan=False)))["has_errors"]
    _compare(result, expected)
    with pytest.raises(ValueError, match="unknown_setting"):
        method({**spec, "unknown_setting": True})
    with pytest.raises(TypeError):
        method([spec])


@pytest.mark.parametrize("name", ["breaks", "bvar", "competing_risks"])
def test_investment_estimates(name: str) -> None:
    """Independent partition, evidence and likelihood controls shared with WASM."""
    controls = json.loads((_DATA / "investment_fit_controls.json").read_text())
    spec = json.loads(econ.schema.get(f"{name}_spec.schema.json"))["examples"][0]
    result = getattr(econ, name)(spec)
    for field, expected in controls[name].items():
        _compare(result[field], expected)


# plm::pgmm, vcovHC and mtest from econ/tests/reference/dynamic_panel.R.
# Allow absolute 1e-10 for differences between the linear algebra backends.
@pytest.mark.parametrize(
    ("two_step", "max_lag", "expected", "error", "ar1", "ar2"),
    [
        (False, 2, 0.3125, 0.4742017579247805, -1.08418306882644, 0.1246779854256282),
        (True, 3, 0.3119050218508013, 0.4276558630062606, -1.156651589592382, 0.09142025812537949),
    ],
)
def test_dynamic_panel_issuer_support(
    two_step: bool, max_lag: int, expected: float, error: float, ar1: float, ar2: float
) -> None:
    """Retain raw moments and peer errors when one slope depends on a single issuer."""
    spec = json.loads(econ.schema.get("dynamic_panel_spec.schema.json"))["examples"][0]
    spec["two_step"] = two_step
    spec["max_lag"] = max_lag
    spec["x"] = [0, 0, 1, 1, 1, 1] + [0] * 66
    spec["y"][1] = -3.75
    fit = econ.dynamic_panel(spec)
    assert fit["coefficients"][1] == pytest.approx(expected, abs=1e-10, rel=0)
    assert fit["std_errors"][0] == pytest.approx(error, abs=1e-10, rel=0)
    assert fit["std_errors"][1] is None
    assert fit["uncertainty_unavailable"] == "growth: not identified after an issuer deletion"
    assert fit["ar1"]["statistic"] == pytest.approx(ar1, abs=1e-10, rel=0)
    assert fit["ar2"]["statistic"] == pytest.approx(ar2, abs=1e-10, rel=0)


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
    spec.update(lambdas=[0.01], x=[[0.30000000000000004]] * 4 + [[0.3]] * 4, y=[0.0] * 4 + [1.0] * 4)
    model = econ.penalized(spec)["model"]
    assert model["coefficients"] == [0.0]
    predicted = econ.predict_penalized({"model": model, "names": spec["names"], "x": spec["x"]})
    assert predicted["mean"] == pytest.approx([0.5] * 8)


@pytest.mark.slow
def test_single_shock_null_replay() -> None:
    """Check coefficient availability for an unsupported one-date shock."""
    rng = random.Random(6)
    spec = json.loads(econ.schema.get("local_projection_spec.schema.json"))["examples"][0]
    spec["spec"].update(horizons=[0], bootstrap=None, bandwidth=0, lags=0)
    estimates = []
    for _ in range(2000):
        spec["rows"] = [
            {"period": t, "controls": [], "shock": shock, "outcome": rng.gauss(0, 1)}
            for t, shock in enumerate([1.0] + [0.0] * 100)
        ]
        response = econ.local_projection(spec)["responses"][0]
        assert response["effect"] is not None
        assert response["std_error"] is response["pointwise"] is response["simultaneous"] is None
        assert response["unavailable"]
        estimates.append(response["effect"])
    # NumPy OLS with an intercept and one impulse on draws 1, 1000 and 2000.
    assert [estimates[0], estimates[999], estimates[1999]] == pytest.approx(
        [0.49413078788539533, 0.19797140382033143, 0.2596444624467597], abs=1e-12, rel=0
    )


def test_projection_rejects_removed_options_field() -> None:
    """Reject the removed options field on local/panel projection specs and fit schema."""
    local = json.loads(econ.schema.get("local_projection_spec.schema.json"))["examples"][0]
    with pytest.raises(ValueError, match="options"):
        econ.local_projection({**local, "options": local["spec"]})
    panel = json.loads(econ.schema.get("panel_projection_spec.schema.json"))["examples"][0]
    with pytest.raises(ValueError, match="options"):
        econ.panel_projection({**panel, "options": panel["spec"]})
    fit = json.loads(econ.schema.get("projection_fit.schema.json"))["examples"][0]
    errors = json.loads(
        econ.schema.validate(
            "projection_fit.schema.json",
            json.dumps({**fit, "options": fit["spec"]}, allow_nan=False),
        )
    )
    assert any("options" in err.get("message", "") for err in errors["diagnostics"])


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
    market = [-0.04, -0.03, -0.02, -0.01, 0.0, 0.01, 0.02, 0.03, 0.04] * 33 + [-0.04, -0.03, -0.02]
    assets = [
        {"issuer": str(i), "returns": market.copy(), "announcements": [session]}
        for i, session in enumerate(range(62, 162))
    ]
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
    # Announcement date returns incorporate shocks of one to one hundred
    # millionths on consecutive dates. The CARs have mean 50.5 millionths.
    observed = [
        0.040001,
        -0.039998,
        -0.029997,
        -0.019996,
        -0.009995,
        6e-06,
        0.010007,
        0.020008,
        0.030009,
        0.04001,
        -0.039989,
        -0.029988,
        -0.019987,
        -0.009986,
        1.5e-05,
        0.010016,
        0.020017,
        0.030018,
        0.040019,
        -0.03998,
        -0.029979,
        -0.019978,
        -0.009977,
        2.4e-05,
        0.010025,
        0.020026,
        0.030027,
        0.040028,
        -0.039971,
        -0.02997,
        -0.019969,
        -0.009968,
        3.3e-05,
        0.010034,
        0.020035,
        0.030036,
        0.040037,
        -0.039962,
        -0.029961,
        -0.01996,
        -0.009959,
        4.2e-05,
        0.010043,
        0.020044,
        0.030045,
        0.040046,
        -0.039953,
        -0.029952,
        -0.019951,
        -0.00995,
        5.1e-05,
        0.010052,
        0.020053,
        0.030054,
        0.040055,
        -0.039944,
        -0.029943,
        -0.019942,
        -0.009941,
        6e-05,
        0.010061,
        0.020062,
        0.030063,
        0.040064,
        -0.039935,
        -0.029934,
        -0.019933,
        -0.009932,
        6.9e-05,
        0.01007,
        0.020071,
        0.030072,
        0.040073,
        -0.039926,
        -0.029925,
        -0.019924,
        -0.009923,
        7.8e-05,
        0.010079,
        0.02008,
        0.030081,
        0.040082,
        -0.039917,
        -0.029916,
        -0.019915,
        -0.009914,
        8.7e-05,
        0.010088,
        0.020089,
        0.03009,
        0.040091,
        -0.039908,
        -0.029907,
        -0.019906,
        -0.009905,
        9.6e-05,
        0.010097,
        0.020098,
        0.030099,
        0.0401,
    ]
    for asset, reported in zip(events["assets"], observed, strict=True):
        asset["returns"][asset["announcements"][0]] = reported
    shifted = econ.event_study(events)
    assert shifted["mean_car"] == pytest.approx(0.0000505, abs=1e-14, rel=0)
    assert shifted.get("std_error") == pytest.approx(2.901149197588312e-6, abs=1e-14)
