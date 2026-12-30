"""Goldens for ``finstack_quant.curve_fit``: fits and served curves against R and SciPy."""

from __future__ import annotations

import datetime as dt
from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import CurveQuery, FittedModel, ModelSpec, PublishedCurve, fit

from .fixtures import load

AS_OF = dt.date(2026, 12, 12)


def spec_dict(inputs: dict[str, Any]) -> dict[str, Any]:
    """Return the pooled spec that the reference fitted ``inputs`` with."""
    return {
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": {"mode": "pooled", "label": "ALL"},
        "response": {"column": "y", "transform": "identity", "unit": "bp"},
        "weights": {"kind": "raw", "column": "w"},
        "terms": [
            {
                "kind": "spline",
                "name": "base",
                "x": "x",
                "basis": "natural_cubic",
                "knots": {"kind": "fixed", "values": inputs["knots"]},
                "scope": "per_cohort",
                "penalties": [{"kind": "curvature", "weight": "lambda"}],
            },
            {
                "kind": "categorical",
                "name": "ccy",
                "column": "level",
                "unseen": "zero",
                "scope": "per_cohort",
                "penalties": [{"kind": "ridge", "weight": "ridge"}],
            },
        ],
        "loss": {"kind": "squared"},
        "search": {
            "kind": "fixed",
            "values": {
                "lambda": {"scalar": inputs["lambda_spline"]},
                "ridge": {"scalar": inputs["lambda_ridge"]},
            },
        },
        "control": {
            "tolerance": 1e-10,
            "max_iterations": 200,
            "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9,
        },
        "constraints": [],
    }


def rows(inputs: dict[str, Any]) -> pd.DataFrame:
    """Return the reference's training rows."""
    return pd.DataFrame({"x": inputs["x"], "y": inputs["y"], "w": inputs["weight"], "level": inputs["level"]})


def fitted(inputs: dict[str, Any]) -> FittedModel:
    return fit(ModelSpec(spec_dict(inputs)), rows(inputs))


def close(reference: list[float], relative: float) -> Any:
    """Match ``reference`` within ``relative`` of its largest magnitude."""
    return pytest.approx(reference, rel=0, abs=relative * max(abs(value) for value in reference))


def test_a_categorical_fit_matches_the_direct_constrained_solve() -> None:
    """The pooled fit reproduces R's solve with an explicit sum-to-zero multiplier."""
    reference = load("curve_fit/categorical_fit.json")
    inputs = reference["inputs"]
    predicted = fitted(inputs).predict(rows(inputs))
    assert predicted == close(reference["expected"]["fitted"], reference["tolerance"]["relative"])


def test_a_joint_fit_matches_the_reference_and_counts_its_shared_term_once() -> None:
    """Fitted values, degrees of freedom and shared effects of two cohorts match R."""
    reference = load("curve_fit/joint_fit.json")
    inputs, expected = reference["inputs"], reference["expected"]
    relative = reference["tolerance"]["relative"]
    spec = spec_dict(inputs)
    spec["cohort"] = {"mode": "joint", "column": "rating", "levels": inputs["cohorts"]}
    spec["terms"][1].update(scope="shared", unseen="error")
    spec["search"]["values"]["lambda"] = {"per_cohort": inputs["lambda_spline"]}
    spec["control"].update(tolerance=inputs["tolerance"], max_iterations=inputs["max_iterations"])
    frame = rows(inputs).assign(rating=inputs["cohort"])
    model = fit(ModelSpec(spec), frame)
    assert model.predict(frame) == close(expected["fitted"], relative)

    diagnostics = model.get_diagnostics()
    edf = expected["degrees_of_freedom"]
    assert [cohort["cohort"] for cohort in diagnostics.cohorts] == inputs["cohorts"]
    for cohort in diagnostics.cohorts:
        assert cohort["outcome"] == {"status": "converged"}
        assert cohort["degrees_of_freedom"] == pytest.approx(edf[cohort["cohort"]], rel=relative)
    assert diagnostics.shared_degrees_of_freedom == pytest.approx(edf["shared"], rel=relative)

    size = max(abs(value) for value in expected["fitted"])
    for cohort in model.publish(AS_OF).cohorts:
        effects = cohort["curve"]["effects"]
        assert [effect["level"] for effect in effects] == expected["levels"]
        assert [effect["value"] for effect in effects] == pytest.approx(expected["effects"], rel=0, abs=relative * size)


def test_a_published_curve_matches_an_independent_interpolation() -> None:
    """Served values, nodes and range match ``splinefun`` through R's fitted nodes."""
    reference = load("curve_fit/serving_curve.json")
    inputs, expected = reference["inputs"], reference["expected"]
    relative = reference["tolerance"]["fit_relative"]
    curve = fitted(inputs).publish(AS_OF)
    base = [curve.value(CurveQuery("ALL", x)) for x in inputs["query_x"]]
    assert base == close(expected["base_values"], relative)
    for level in expected["levels"]:
        served = [curve.value(CurveQuery("ALL", x, {"ccy": level})) for x in inputs["query_x"]]
        assert served == close(expected["level_values"][level], relative)

    [cohort] = curve.cohorts
    stored = cohort["curve"]
    assert [node["x"] for node in stored["nodes"]] == expected["node_x"]
    assert (stored["x_min"], stored["x_max"]) == (expected["x_min"], expected["x_max"])
    assert [node["value"] for node in stored["nodes"]] == close(expected["node_values"], relative)
    assert [effect["level"] for effect in stored["effects"]] == expected["levels"]
    assert cohort["summary"]["min_curve_value"] == pytest.approx(min(expected["node_values"]), rel=1e-6)


def table(wire: dict[str, Any]) -> pd.DataFrame:
    """Return the columns of a ``TableEnvelope`` wire dict."""
    return pd.DataFrame({column["name"]: column["data"]["values"] for column in wire["columns"]})


@pytest.mark.parametrize("style", ["separate", "support", "joint", "constrained"])
def test_huber_fits_match_the_direct_minimization(style: str) -> None:
    """Scales, freedom, nodes, effects and predictions match SciPy's Huber minimum."""
    reference = load("curve_fit/sector_ladder.json")
    inputs, expected = reference["inputs"], reference["expected"][style]
    model = fit(ModelSpec(inputs["specs"][style]), table(inputs["data"]))
    diagnostics = model.get_diagnostics()
    cohorts = diagnostics.cohorts
    assert [c["weight_sum"] for c in cohorts] == [78.0, 54.0, 3.0, 0.0]
    assert [c["effective_sample_size"] for c in cohorts] == pytest.approx(
        [37.90654205607476, 33.51724137931034, 3.0, 0.0], abs=1e-12, rel=0
    )
    assert [c["scale"] for c in cohorts[:2]] == pytest.approx(expected["scales"], abs=1e-10, rel=0)
    assert [c["threshold"] for c in cohorts[:2]] == pytest.approx(expected["thresholds"], abs=1e-10, rel=0)
    assert [c["degrees_of_freedom"] for c in cohorts[:2]] == pytest.approx(expected["df"], rel=0, abs=1e-7)
    if expected["shared_df"] is None:
        assert diagnostics.shared_degrees_of_freedom is None
    else:
        assert diagnostics.shared_degrees_of_freedom == pytest.approx(expected["shared_df"], rel=0, abs=1e-7)
    assert model.predict(table(inputs["probe"])) == pytest.approx(expected["predictions"], abs=1e-5, rel=0)
    published = model.publish(inputs["as_of"]).cohorts[:2]
    for cohort, nodes, effects in zip(published, expected["nodes"], expected["effects"], strict=True):
        curve = cohort["curve"]
        assert [node["value"] for node in curve["nodes"]] == pytest.approx(nodes, abs=1e-5, rel=0)
        assert [effect["value"] for effect in curve["effects"]] == pytest.approx(effects, abs=1e-5, rel=0)


def test_huber_queries_match_the_direct_minimization() -> None:
    """A published curve, and the same curve stored and loaded, serve SciPy's estimates."""
    reference = load("curve_fit/sector_ladder.json")
    inputs, expected = reference["inputs"], reference["expected"]["separate"]["queries"]
    published = fit(ModelSpec(inputs["specs"]["separate"]), table(inputs["data"])).publish(inputs["as_of"])
    stored = PublishedCurve.from_json(published.to_json())
    assert len(expected) == 110
    for query, estimate in zip(inputs["queries"], expected, strict=True):
        assert published.value(query) == pytest.approx(estimate, abs=1e-5, rel=0)
        assert stored.value(query) == pytest.approx(estimate, abs=1e-5, rel=0)


def test_binding_rows_match_the_direct_minimization() -> None:
    """The rating ladder binds at SciPy's points and the sector premium has its multiplier."""
    reference = load("curve_fit/sector_ladder.json")
    inputs, expected = reference["inputs"], reference["expected"]["constrained"]
    model = fit(ModelSpec(inputs["specs"]["constrained"]), table(inputs["data"]))
    order, _, _, premium = model.get_diagnostics().constraints
    binding = [row["high_x"] for row in order["rows"] if row["binding"]]
    assert binding == pytest.approx(expected["active"], rel=0, abs=1e-12)
    assert premium["rows"][0]["multiplier"] == pytest.approx(expected["premium_mu"], rel=0, abs=1e-5)
