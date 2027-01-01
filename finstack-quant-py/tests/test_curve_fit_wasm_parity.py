"""Check the curve-fit binding against a transport snapshot.

curve_fit_wasm_parity.json records the full Python wire contract for comparison
with the WASM facade, including errors and unavailable results. Both hosts
consume the same fixed training and query data.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import CurveQuery, Diagnostics, FittedModel, ModelSpec, PublishedCurve, fit

PARITY_PATH = Path(__file__).parent / "data" / "curve_fit_wasm_parity.json"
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
def parity() -> dict[str, Any]:
    return json.loads(PARITY_PATH.read_text())


@pytest.fixture(scope="module")
def model(parity: dict[str, Any]) -> FittedModel:
    return fit(ModelSpec(parity["spec"]), frame(parity["data"]))


@pytest.fixture(scope="module")
def published(parity: dict[str, Any], model: FittedModel) -> PublishedCurve:
    return model.publish(parity["as_of"])


@pytest.mark.parametrize("spec", ["spec", "support_spec", "joint_spec", "constrained_spec"])
def test_cohort_weights(parity: dict[str, Any], spec: str) -> None:
    cohorts = fit(ModelSpec(parity[spec]), frame(parity["data"])).get_diagnostics().cohorts
    assert [c["weight_sum"] for c in cohorts] == [78.0, 54.0, 3.0, 0.0]
    assert [c["effective_sample_size"] for c in cohorts] == pytest.approx(
        [37.90654205607476, 33.51724137931034, 3.0, 0.0], abs=1e-12, rel=0
    )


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


def test_diagnostics_match_the_shared_fixture(parity: dict[str, Any], model: FittedModel) -> None:
    relative = parity["tolerance"]["relative"]
    diagnostics = model.get_diagnostics()
    assert isinstance(diagnostics, Diagnostics)
    assert_matches(json.loads(diagnostics.to_json()), parity["expected"]["diagnostics"], relative)
    assert_matches(diagnostics.cohorts, parity["expected"]["diagnostics"]["cohorts"], relative)


def test_the_published_curve_matches_the_shared_fixture(parity: dict[str, Any], published: PublishedCurve) -> None:
    relative = parity["tolerance"]["relative"]
    assert_matches(json.loads(published.to_json()), parity["expected"]["published"], relative)
    assert_matches(published.cohorts, parity["expected"]["published"]["cohorts"], relative)
    assert published.as_of.isoformat() == parity["as_of"]
    assert published.spec == ModelSpec(parity["spec"])


def test_predictions_match_the_shared_fixture(parity: dict[str, Any], model: FittedModel) -> None:
    predicted = model.predict(frame(parity["probe"]))
    assert_matches(predicted, parity["expected"]["predicted"], parity["tolerance"]["relative"])


def test_queries_match_the_shared_fixture(parity: dict[str, Any], published: PublishedCurve) -> None:
    cases = parity["expected"]["queries"]
    assert len(cases) == 110
    for case in cases:
        query = case["query"]
        assert_matches(published.value(query), case["value"], parity["tolerance"]["relative"], str(query))
        typed = CurveQuery(query["cohort"], query["x"], query["levels"])
        assert published.value(typed) == published.value(query)


def test_the_stored_curve_loads_and_serves_its_queries(parity: dict[str, Any]) -> None:
    stored = PublishedCurve.from_json(json.dumps(parity["expected"]["published"]))
    for case in parity["expected"]["queries"]:
        assert_matches(stored.value(case["query"]), case["value"], parity["tolerance"]["relative"], str(case["query"]))


@pytest.mark.parametrize(("which", "spec_key"), [("published", "spec"), ("strict", "strict_spec")])
def test_errors_match_the_shared_fixture(parity: dict[str, Any], which: str, spec_key: str) -> None:
    curve = fit(ModelSpec(parity[spec_key]), frame(parity["data"])).publish(parity["as_of"])
    cases = parity["expected"]["errors"][which]
    assert cases
    for case in cases:
        with pytest.raises(EXCEPTIONS[case["exception"]]) as raised:
            curve.value(case["query"])
        assert type(raised.value) is EXCEPTIONS[case["exception"]]
        assert raised.value.args[0] == case["message"]


def test_the_joint_fit_matches_the_shared_fixture(parity: dict[str, Any], model: FittedModel) -> None:
    relative = parity["tolerance"]["relative"]
    expected = parity["expected"]["joint"]
    joint = fit(ModelSpec(parity["joint_spec"]), frame(parity["data"]))
    diagnostics = joint.get_diagnostics()
    assert_matches(json.loads(diagnostics.to_json()), expected["diagnostics"], relative)
    assert_matches(
        diagnostics.shared_degrees_of_freedom, expected["diagnostics"]["shared_degrees_of_freedom"], relative
    )
    published = joint.publish(parity["as_of"])
    assert_matches(json.loads(published.to_json()), expected["published"], relative)
    assert_matches(joint.predict(frame(parity["probe"])), expected["predicted"], relative)

    # The fixture's joint fit shares its sector effect: both fitted cohorts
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


def test_the_support_knot_fit_matches_the_shared_fixture(parity: dict[str, Any]) -> None:
    relative = parity["tolerance"]["relative"]
    expected = parity["expected"]["support"]
    support = fit(ModelSpec(parity["support_spec"]), frame(parity["data"]))
    assert_matches(json.loads(support.get_diagnostics().to_json()), expected["diagnostics"], relative)
    published = support.publish(parity["as_of"])
    assert_matches(json.loads(published.to_json()), expected["published"], relative)
    assert_matches(support.predict(frame(parity["probe"])), expected["predicted"], relative)

    # Each cohort's nodes are the candidates it kept and the ends of its
    # rows: the two cohorts are fitted on different knots.
    first, second = ([node["x"] for node in cohort["curve"]["nodes"]] for cohort in published.cohorts[:2])
    assert first == [0.6, 1.0, 2.0, 3.0, 5.0, 7.0, 9.0, 11.0, 11.4]
    assert second == [1.5, 2.0, 3.0, 5.0, 7.0, 8.5]

    # At a stricter count neither cohort keeps three knots.
    sparse = fit(ModelSpec(parity["sparse_spec"]), frame(parity["data"]))
    assert_matches(json.loads(sparse.get_diagnostics().to_json()), expected["sparse_diagnostics"], relative)
    assert [cohort["outcome"] for cohort in sparse.get_diagnostics().cohorts] == [
        {"status": "unidentified", "check": "knots"},
        {"status": "unidentified", "check": "knots"},
        {"status": "unidentified", "check": "distinct_x"},
        {"status": "no_data"},
    ]


def test_the_constrained_fit_matches_the_shared_fixture(parity: dict[str, Any]) -> None:
    relative = parity["tolerance"]["relative"]
    expected = parity["expected"]["constrained"]
    held = fit(ModelSpec(parity["constrained_spec"]), frame(parity["data"]))
    diagnostics = held.get_diagnostics()
    assert_matches(json.loads(diagnostics.to_json()), expected["diagnostics"], relative)
    assert_matches(diagnostics.constraints, expected["diagnostics"]["constraints"], relative)
    published = json.loads(held.publish(parity["as_of"]).to_json())
    assert_matches(published, expected["published"], relative)
    predictions = held.predict(frame(parity["probe"]))
    assert_matches(predictions, expected["predicted"], relative)

    # What the fixture's constrained fit holds: the ladder's two steps, the
    # second skipped; a curve that may not fall, read at neighbouring points;
    # and a gap inside the shared term.
    order, skipped, rises, premium = diagnostics.constraints
    assert [len(c["rows"]) for c in diagnostics.constraints] == [30, 0, 27, 1]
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
    assert predictions != pytest.approx(parity["expected"]["joint"]["predicted"], abs=1e-5, rel=0)
    assert published["spec"]["constraints"] == parity["constrained_spec"]["constraints"]


def test_infeasible_constraints_match_the_shared_fixture(parity: dict[str, Any]) -> None:
    case = parity["expected"]["constrained"]["infeasible"]
    assert case["exception"] == "ValueError"
    with pytest.raises(ValueError, match="cannot all hold") as raised:
        fit(ModelSpec(parity["infeasible_spec"]), frame(parity["data"]))
    assert type(raised.value) is ValueError
    assert raised.value.args[0] == case["message"]
    assert "'capped'" in case["message"] or "'floored'" in case["message"]
    assert "duration 4" in case["message"]


@pytest.mark.parametrize("unseen", ["zero", "error"])
def test_shared_effect_is_served_but_constraints_require_local_support(unseen: str) -> None:
    path = Path(__file__).resolve().parents[2] / "finstack-quant/curve_fit/tests/data/shared_support.json"
    case = json.loads(path.read_text())
    case["spec"]["terms"][1]["unseen"] = unseen
    fitted = fit(ModelSpec(case["spec"]), frame(case["data"]))
    held = fitted.get_diagnostics().constraints
    # A has no EUR rows. Even a zero EUR share names the level.
    expected = [
        {"status": "skipped", "reason": "unseen_level"},
        {"status": "skipped", "reason": "unseen_level"},
        {"status": "enforced"},
    ]
    assert [summary["outcome"] for summary in held] == expected
    assert [len(summary["rows"]) for summary in held] == [0, 0, 1]
    curve = fitted.publish("2026-06-30")
    assert [summary["outcome"] for summary in curve.constraints] == expected

    # Constant splines and BBB's shared 20 bp EUR premium achieve zero
    # loss and penalty. Allow 1e-10 bp for the solve and interpolation.
    assert fitted.predict(frame(case["probe"])) == pytest.approx([100.0], abs=1e-10, rel=0)
    assert curve.value(CurveQuery("A", 4.0, {"ccy": "EUR"})) == pytest.approx(100.0, abs=1e-10, rel=0)
