"""Check the curve-fit binding against independent controls and a transport snapshot.

The SciPy worksheet documented in curve_fit_controls.json supplies numerical
controls for the fixed, support, shared-sector and constrained Huber fits.
The separate curve_fit_wasm_parity.json records the full Python wire contract
for comparison with the WASM facade, including errors and unavailable results.
Both hosts consume the same fixed training and query data.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import CurveQuery, Diagnostics, FittedModel, ModelSpec, PublishedCurve, fit

GOLDEN_PATH = Path(__file__).parent / "data" / "curve_fit_wasm_parity.json"
CONTROLS = json.loads(GOLDEN_PATH.with_name("curve_fit_controls.json").read_text())
SECTORS = ["FIN", "TECH", "UTIL"]
EXCEPTIONS: dict[str, type[Exception]] = {"KeyError": KeyError, "ValueError": ValueError}


def frame(table: dict[str, Any]) -> pd.DataFrame:
    """The columns of a ``TableEnvelope`` wire dict as a data frame."""
    return pd.DataFrame({column["name"]: column["data"]["values"] for column in table["columns"]})


def assert_matches(actual: Any, expected: Any, relative: float, path: str = "$") -> None:
    """Equal structure, order, strings and flags; numbers within ``relative``."""
    if isinstance(expected, dict):
        assert isinstance(actual, dict), path
        assert list(actual) == list(expected), path
        for key, value in expected.items():
            assert_matches(actual[key], value, relative, f"{path}.{key}")
    elif isinstance(expected, list):
        assert isinstance(actual, list), path
        assert len(actual) == len(expected), path
        for index, value in enumerate(expected):
            assert_matches(actual[index], value, relative, f"{path}[{index}]")
    elif isinstance(expected, (bool, str)) or expected is None:
        assert type(actual) is type(expected), path
        assert actual == expected, path
    else:
        assert isinstance(actual, (int, float)), path
        assert not isinstance(actual, bool), path
        assert abs(actual - expected) <= relative * max(1.0, abs(actual), abs(expected)), (path, actual, expected)


@pytest.fixture(scope="module")
def golden() -> dict[str, Any]:
    return json.loads(GOLDEN_PATH.read_text())


@pytest.fixture(scope="module")
def model(golden: dict[str, Any]) -> FittedModel:
    return fit(ModelSpec(golden["spec"]), frame(golden["data"]))


@pytest.fixture(scope="module")
def published(golden: dict[str, Any], model: FittedModel) -> PublishedCurve:
    return model.publish(golden["as_of"])


@pytest.mark.parametrize(
    ("style", "spec"),
    [("separate", "spec"), ("support", "support_spec"), ("joint", "joint_spec"), ("constrained", "constrained_spec")],
)
def test_huber_estimates(golden: dict[str, Any], style: str, spec: str) -> None:
    """Compare to a direct SciPy minimization, independent of the host snapshot."""
    control = CONTROLS[style]
    fitted = fit(ModelSpec(golden[spec]), frame(golden["data"]))
    published = fitted.publish(golden["as_of"])
    diagnostics = fitted.get_diagnostics()
    cohorts = diagnostics.cohorts
    assert [c["weight_sum"] for c in cohorts] == [78.0, 54.0, 3.0, 0.0]
    assert [c["effective_sample_size"] for c in cohorts] == pytest.approx(
        [37.90654205607476, 33.51724137931034, 3.0, 0.0], abs=1e-12, rel=0
    )
    assert [c["scale"] for c in cohorts[:2]] == pytest.approx(control["scales"], abs=1e-10, rel=0)
    assert [c["threshold"] for c in cohorts[:2]] == pytest.approx(control["thresholds"], abs=1e-10, rel=0)
    assert [c["degrees_of_freedom"] for c in cohorts[:2]] == pytest.approx(control["df"], rel=0, abs=1e-7)
    if control["shared_df"] is None:
        assert diagnostics.shared_degrees_of_freedom is None
    else:
        assert diagnostics.shared_degrees_of_freedom == pytest.approx(control["shared_df"], rel=0, abs=1e-7)
    assert fitted.predict(frame(golden["probe"])) == pytest.approx(control["predictions"], abs=1e-5, rel=0)
    for cohort, nodes, effects in zip(published.cohorts[:2], control["nodes"], control["effects"], strict=True):
        curve = cohort["curve"]
        assert curve is not None
        assert [n["value"] for n in curve["nodes"]] == pytest.approx(nodes, abs=1e-5, rel=0)
        assert [e["value"] for e in curve["effects"]] == pytest.approx(effects, abs=1e-5, rel=0)


def test_all_cohort_outcomes(model: FittedModel, published: PublishedCurve) -> None:
    outcomes = [cohort["outcome"] for cohort in model.get_diagnostics().cohorts]
    assert outcomes == [
        {"status": "converged"},
        {"status": "converged"},
        {"status": "unidentified", "check": "distinct_x"},
        {"status": "no_data"},
    ]
    curves = [cohort["curve"] is not None for cohort in published.cohorts]
    assert curves == [True, True, False, False]


def test_diagnostics_match_the_shared_golden(golden: dict[str, Any], model: FittedModel) -> None:
    relative = golden["tolerance"]["relative"]
    diagnostics = model.get_diagnostics()
    assert isinstance(diagnostics, Diagnostics)
    assert_matches(json.loads(diagnostics.to_json()), golden["expected"]["diagnostics"], relative)
    assert_matches(diagnostics.cohorts, golden["expected"]["diagnostics"]["cohorts"], relative)


def test_the_published_curve_matches_the_shared_golden(golden: dict[str, Any], published: PublishedCurve) -> None:
    relative = golden["tolerance"]["relative"]
    assert_matches(json.loads(published.to_json()), golden["expected"]["published"], relative)
    assert_matches(published.cohorts, golden["expected"]["published"]["cohorts"], relative)
    assert published.as_of.isoformat() == golden["as_of"]
    assert published.spec == ModelSpec(golden["spec"])


def test_predictions_match_the_shared_golden(golden: dict[str, Any], model: FittedModel) -> None:
    predicted = model.predict(frame(golden["probe"]))
    assert_matches(predicted, golden["expected"]["predicted"], golden["tolerance"]["relative"])


def test_queries_match_the_shared_golden(golden: dict[str, Any], published: PublishedCurve) -> None:
    cases = golden["expected"]["queries"]
    assert len(cases) == 110
    controls = CONTROLS["separate"]["queries"]
    for case, expected in zip(cases, controls, strict=True):
        query = case["query"]
        assert_matches(published.value(query), case["value"], golden["tolerance"]["relative"], str(query))
        typed = CurveQuery(query["cohort"], query["x"], query["levels"])
        assert published.value(typed) == published.value(query)
        assert published.value(typed) == pytest.approx(expected, abs=1e-5, rel=0)


def test_the_stored_curve_loads_and_serves_its_queries(golden: dict[str, Any]) -> None:
    stored = PublishedCurve.from_json(json.dumps(golden["expected"]["published"]))
    for case, estimate in zip(golden["expected"]["queries"], CONTROLS["separate"]["queries"], strict=True):
        assert stored.value(case["query"]) == pytest.approx(estimate, abs=1e-5, rel=0)
        assert_matches(stored.value(case["query"]), case["value"], golden["tolerance"]["relative"], str(case["query"]))


@pytest.mark.parametrize(("which", "spec_key"), [("published", "spec"), ("strict", "strict_spec")])
def test_errors_match_the_shared_golden(golden: dict[str, Any], which: str, spec_key: str) -> None:
    curve = fit(ModelSpec(golden[spec_key]), frame(golden["data"])).publish(golden["as_of"])
    cases = golden["expected"]["errors"][which]
    assert cases
    for case in cases:
        with pytest.raises(EXCEPTIONS[case["exception"]]) as raised:
            curve.value(case["query"])
        assert type(raised.value) is EXCEPTIONS[case["exception"]]
        assert raised.value.args[0] == case["message"]


def test_the_joint_fit_matches_the_shared_golden(golden: dict[str, Any], model: FittedModel) -> None:
    relative = golden["tolerance"]["relative"]
    expected = golden["expected"]["joint"]
    joint = fit(ModelSpec(golden["joint_spec"]), frame(golden["data"]))
    diagnostics = joint.get_diagnostics()
    assert_matches(json.loads(diagnostics.to_json()), expected["diagnostics"], relative)
    assert_matches(
        diagnostics.shared_degrees_of_freedom, expected["diagnostics"]["shared_degrees_of_freedom"], relative
    )
    published = joint.publish(golden["as_of"])
    assert_matches(json.loads(published.to_json()), expected["published"], relative)
    assert_matches(joint.predict(frame(golden["probe"])), expected["predicted"], relative)

    # The golden's joint fit shares its sector effect: both fitted cohorts
    # publish one set of effects, a sector only the first cohort holds among
    # them, and the shared coefficients are counted once.
    first, second = (cohort["curve"]["effects"] for cohort in published.cohorts[:2])
    assert first == second
    assert [effect["level"] for effect in first] == SECTORS
    assert [c["binding_rows"] for c in diagnostics.cohorts] == [0, 0, None, None]
    assert model.get_diagnostics().shared_degrees_of_freedom is None
    assert [cohort["outcome"] for cohort in diagnostics.cohorts] == [
        cohort["outcome"] for cohort in model.get_diagnostics().cohorts
    ]


def test_the_support_knot_fit_matches_the_shared_golden(golden: dict[str, Any]) -> None:
    relative = golden["tolerance"]["relative"]
    expected = golden["expected"]["support"]
    support = fit(ModelSpec(golden["support_spec"]), frame(golden["data"]))
    assert_matches(json.loads(support.get_diagnostics().to_json()), expected["diagnostics"], relative)
    published = support.publish(golden["as_of"])
    assert_matches(json.loads(published.to_json()), expected["published"], relative)
    assert_matches(support.predict(frame(golden["probe"])), expected["predicted"], relative)

    # Each cohort's nodes are the candidates it kept and the ends of its
    # rows: the two cohorts are fitted on different knots.
    first, second = ([node["x"] for node in cohort["curve"]["nodes"]] for cohort in published.cohorts[:2])
    assert first == [0.6, 1.0, 2.0, 3.0, 5.0, 7.0, 9.0, 11.0, 11.4]
    assert second == [1.5, 2.0, 3.0, 5.0, 7.0, 8.5]

    # At a stricter count neither cohort keeps three knots.
    sparse = fit(ModelSpec(golden["sparse_spec"]), frame(golden["data"]))
    assert_matches(json.loads(sparse.get_diagnostics().to_json()), expected["sparse_diagnostics"], relative)
    assert [cohort["outcome"] for cohort in sparse.get_diagnostics().cohorts] == [
        {"status": "unidentified", "check": "knots"},
        {"status": "unidentified", "check": "knots"},
        {"status": "unidentified", "check": "distinct_x"},
        {"status": "no_data"},
    ]


def test_the_constrained_fit_matches_the_shared_golden(golden: dict[str, Any]) -> None:
    relative = golden["tolerance"]["relative"]
    expected = golden["expected"]["constrained"]
    held = fit(ModelSpec(golden["constrained_spec"]), frame(golden["data"]))
    diagnostics = held.get_diagnostics()
    assert_matches(json.loads(diagnostics.to_json()), expected["diagnostics"], relative)
    assert_matches(diagnostics.constraints, expected["diagnostics"]["constraints"], relative)
    published = json.loads(held.publish(golden["as_of"]).to_json())
    assert_matches(published, expected["published"], relative)
    predictions = held.predict(frame(golden["probe"]))
    assert_matches(predictions, expected["predicted"], relative)

    # What the golden's constrained fit holds: the ladder's two steps, the
    # second skipped; a curve that may not fall, read at neighbouring points;
    # and a gap inside the shared term.
    control = CONTROLS["constrained"]
    order, skipped, rises, premium = diagnostics.constraints
    assert [len(c["rows"]) for c in diagnostics.constraints] == [30, 0, 27, 1]
    assert [row["high_x"] for row in order["rows"] if row["binding"]] == pytest.approx(
        control["active"], rel=0, abs=1e-12
    )
    assert premium["rows"][0]["multiplier"] == pytest.approx(control["premium_mu"], rel=0, abs=1e-5)
    assert [summary["comparison"]["name"] for summary in (order, skipped, rises, premium)] == [
        "rating_order",
        "rating_order",
        "a_rises",
        "utility_premium",
    ]
    assert (order["comparison"]["high"]["cohort"], order["comparison"]["low"]["cohort"]) == ("BBB", "A")
    assert skipped["outcome"] == {"status": "skipped", "reason": "cohort_not_fitted"}
    assert skipped["rows"] == []
    assert skipped["max_violation"] is None
    for summary in (order, rises, premium):
        assert summary["outcome"] == {"status": "enforced"}
        assert all(row["slack"] >= -1e-9 for row in summary["rows"])
    assert any(row["binding"] for row in order["rows"])
    assert all(row["low_x"] < row["high_x"] for row in rises["rows"])
    assert [row["binding"] for row in premium["rows"]] == [True]
    cohorts = diagnostics.cohorts
    assert [cohort["binding_rows"] for cohort in cohorts] == [6, 6, None, None]
    assert predictions != pytest.approx(CONTROLS["joint"]["predictions"], abs=1e-5, rel=0)
    assert published["spec"]["constraints"] == golden["constrained_spec"]["constraints"]


def test_infeasible_constraints_match_the_shared_golden(golden: dict[str, Any]) -> None:
    case = golden["expected"]["constrained"]["infeasible"]
    assert case["exception"] == "ValueError"
    with pytest.raises(ValueError, match="cannot all hold") as raised:
        fit(ModelSpec(golden["infeasible_spec"]), frame(golden["data"]))
    assert type(raised.value) is ValueError
    assert raised.value.args[0] == case["message"]
    assert "'capped'" in case["message"] or "'floored'" in case["message"]
    assert "duration 4" in case["message"]
