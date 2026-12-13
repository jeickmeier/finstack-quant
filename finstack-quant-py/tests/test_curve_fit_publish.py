"""``finstack_quant.curve_fit``: publishing a fit and serving the published curve."""

from __future__ import annotations

import copy
import datetime as dt
import json
import math
from pathlib import Path
import pickle
from typing import Any

import pandas as pd
import pytest

from finstack_quant.core.table import ArrowTable
from finstack_quant.curve_fit import CurveQuery, FittedModel, ModelSpec, PublishedCurve, fit
from finstack_quant.portfolio import ContractLimitExceededError, ContractValidationError

REFERENCE_PATH = (
    Path(__file__).resolve().parents[2] / "finstack-quant/curve_fit/tests/data/reference/serving_curve.json"
)
REFERENCE: dict[str, Any] = json.loads(REFERENCE_PATH.read_text())
INPUTS: dict[str, Any] = REFERENCE["inputs"]
EXPECTED: dict[str, Any] = REFERENCE["expected"]
AS_OF = dt.date(2026, 12, 12)
MARKER = "finstack_quant.curve_fit_published_curve/1"


def spec_dict(unseen: str = "zero") -> dict[str, Any]:
    """Return the pooled spec the serving fixture was fitted with."""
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
                "knots": {"kind": "fixed", "values": INPUTS["knots"]},
                "scope": "per_cohort",
                "penalties": [{"kind": "curvature", "weight": "lambda"}],
            },
            {
                "kind": "categorical",
                "name": "ccy",
                "column": "level",
                "unseen": unseen,
                "scope": "per_cohort",
                "penalties": [{"kind": "ridge", "weight": "ridge"}],
            },
        ],
        "loss": {"kind": "squared"},
        "search": {
            "kind": "fixed",
            "values": {
                "lambda": {"scalar": INPUTS["lambda_spline"]},
                "ridge": {"scalar": INPUTS["lambda_ridge"]},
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


def frame() -> pd.DataFrame:
    """Return the fixture's training rows."""
    return pd.DataFrame({
        "x": INPUTS["x"],
        "y": INPUTS["y"],
        "w": INPUTS["weight"],
        "level": INPUTS["level"],
    })


def fitted(unseen: str = "zero") -> FittedModel:
    return fit(ModelSpec(spec_dict(unseen)), frame())


def published(unseen: str = "zero") -> PublishedCurve:
    return fitted(unseen).publish(AS_OF)


def by_rating() -> PublishedCurve:
    """Return a curve of two declared cohorts, of which only ``A`` has rows."""
    spec = spec_dict()
    spec["cohort"] = {"mode": "independent", "column": "rating", "levels": ["A", "BBB"]}
    return fit(ModelSpec(spec), frame().assign(rating="A")).publish(AS_OF)


def assert_close(ours: list[float], reference: list[float], relative: float) -> None:
    size = max(abs(value) for value in reference)
    assert len(ours) == len(reference)
    for left, right in zip(ours, reference, strict=True):
        assert abs(left - right) <= relative * size


def test_value_equals_predict_past_the_range_on_both_sides() -> None:
    model = fitted()
    curve = model.publish(AS_OF)
    low, high = min(INPUTS["x"]), max(INPUTS["x"])
    grid = [low - 2.0 + (high - low + 4.0) * step / 80 for step in range(81)] + [low, high]
    for level in [*EXPECTED["levels"], "JPY"]:
        predicted = model.predict(pd.DataFrame({"x": grid, "level": [level] * len(grid)}))
        from_class = [curve.value(CurveQuery("ALL", x, {"ccy": level})) for x in grid]
        from_dict = [curve.value({"cohort": "ALL", "x": x, "levels": {"ccy": level}}) for x in grid]
        assert from_class == from_dict
        assert_close(from_class, predicted, 1e-13)
    # Flat outside the range.
    assert curve.value(CurveQuery("ALL", low - 50.0)) == curve.value(CurveQuery("ALL", low))
    assert curve.value(CurveQuery("ALL", high + 50.0)) == curve.value(CurveQuery("ALL", high))


def test_value_equals_an_independent_interpolation_of_the_reference_fit() -> None:
    curve = published()
    relative = REFERENCE["tolerance"]["fit_relative"]
    base = [curve.value(CurveQuery("ALL", x)) for x in INPUTS["query_x"]]
    assert_close(base, EXPECTED["base_values"], relative)
    for level in EXPECTED["levels"]:
        served = [curve.value(CurveQuery("ALL", x, {"ccy": level})) for x in INPUTS["query_x"]]
        assert_close(served, EXPECTED["level_values"][level], relative)
    stored = curve.cohorts[0]["curve"]
    assert [node["x"] for node in stored["nodes"]] == EXPECTED["node_x"]
    assert (stored["x_min"], stored["x_max"]) == (EXPECTED["x_min"], EXPECTED["x_max"])
    assert_close([node["value"] for node in stored["nodes"]], EXPECTED["node_values"], relative)


@pytest.mark.parametrize(
    "as_of",
    [
        AS_OF,
        dt.datetime(2026, 12, 12, 17, 30),
        pd.Timestamp("2026-12-12 09:00", tz="America/Toronto"),
        "2026-12-12",
    ],
    ids=["date", "datetime", "timestamp", "iso"],
)
def test_publish_takes_a_date_like_value(as_of: Any) -> None:
    curve = fitted().publish(as_of)
    assert curve.as_of == AS_OF
    assert curve == published()


def test_publish_rejects_what_is_not_a_date() -> None:
    model = fitted()
    with pytest.raises(ValueError, match="12 December"):
        model.publish("12 December 2026")
    with pytest.raises(ValueError, match="NaT"):
        model.publish(pd.NaT)
    with pytest.raises(TypeError, match="date-like"):
        model.publish(20261212)


def test_every_declared_cohort_is_listed_with_a_curve_only_when_it_converged() -> None:
    curve = by_rating()
    assert repr(curve) == "PublishedCurve(as_of=2026-12-12, cohorts=2, published=1)"
    listed = [(cohort["summary"]["cohort"], cohort["summary"]["outcome"]["status"]) for cohort in curve.cohorts]
    assert listed == [("A", "converged"), ("BBB", "no_data")]
    assert curve.cohorts[1]["curve"] is None
    stored = curve.cohorts[0]["curve"]
    assert set(stored) == {"x_min", "x_max", "nodes", "effects"}
    assert [effect["level"] for effect in stored["effects"]] == EXPECTED["levels"]
    assert {effect["term"] for effect in stored["effects"]} == {"ccy"}
    assert curve.spec == ModelSpec({
        **spec_dict(),
        "cohort": {"mode": "independent", "column": "rating", "levels": ["A", "BBB"]},
    })
    summary = curve.cohorts[0]["summary"]
    assert summary["min_curve_value"] == pytest.approx(min(EXPECTED["node_values"]), rel=1e-6)
    assert 0.0 <= summary["tabulation_error"] < 1e-11 * max(EXPECTED["node_values"])
    assert curve.cohorts[1]["summary"]["min_curve_value"] is None
    assert curve.cohorts[1]["summary"]["tabulation_error"] is None


def test_value_names_what_the_curve_does_not_hold() -> None:
    curve = by_rating()
    with pytest.raises(KeyError, match="cohort 'CCC'"):
        curve.value(CurveQuery("CCC", 5.0))
    with pytest.raises(KeyError, match="categorical term 'sector'"):
        curve.value(CurveQuery("A", 5.0, {"sector": "TECH"}))
    with pytest.raises(KeyError, match="categorical term 'base'"):
        curve.value(CurveQuery("A", 5.0, {"base": "x"}))
    with pytest.raises(ValueError, match=r"'BBB'.*no_data"):
        curve.value(CurveQuery("BBB", 5.0))
    for x in (math.nan, math.inf, -math.inf):
        with pytest.raises(ValueError, match="finite"):
            curve.value(CurveQuery("A", x))
        with pytest.raises(ValueError, match="curve query"):
            curve.value({"cohort": "A", "x": x, "levels": {}})

    # An unseen level reads the base curve under `zero` and is an error
    # under `error`.
    assert curve.value(CurveQuery("A", 5.0, {"ccy": "JPY"})) == curve.value(CurveQuery("A", 5.0))
    strict = published("error")
    with pytest.raises(KeyError, match="level 'JPY' of term 'ccy' in cohort 'ALL'"):
        strict.value(CurveQuery("ALL", 5.0, {"ccy": "JPY"}))
    assert strict.value(CurveQuery("ALL", 5.0, {"ccy": "EUR"})) == published().value(
        CurveQuery("ALL", 5.0, {"ccy": "EUR"})
    )


def test_value_rejects_what_is_not_a_query() -> None:
    curve = published()
    with pytest.raises(ValueError, match="curve query"):
        curve.value({"cohort": "ALL", "x": 5.0})
    with pytest.raises(ValueError, match="curve query"):
        curve.value({"cohort": "ALL", "x": 5.0, "levels": {}, "extra": 1})
    with pytest.raises(ValueError, match="curve query"):
        curve.value(5.0)
    with pytest.raises(TypeError):
        curve.value(object())


def test_a_published_curve_round_trips_through_json_and_pickle() -> None:
    curve = by_rating()
    text = curve.to_json()
    document = json.loads(text)
    assert list(document) == ["schema", "as_of", "spec", "cohorts", "shared_degrees_of_freedom", "constraints"]
    # Cohorts fitted one at a time share no term.
    assert document["shared_degrees_of_freedom"] is None
    assert curve.shared_degrees_of_freedom is None
    # A spec with no constraint has no comparison to report.
    assert document["constraints"] == []
    assert curve.constraints == []
    assert (document["schema"], document["as_of"]) == (MARKER, "2026-12-12")
    assert document["cohorts"] == curve.cohorts
    loaded = PublishedCurve.from_json(text)
    assert loaded == curve
    assert loaded.to_json() == text
    assert pickle.loads(pickle.dumps(curve)) == curve  # noqa: S301 - trusted in-process round trip
    assert curve != published()
    assert curve != "not a curve"
    # Equal inputs give equal published text.
    assert by_rating().to_json() == text
    with pytest.raises(TypeError):
        PublishedCurve()  # type: ignore[call-arg]


def test_a_published_curve_says_what_each_comparison_came_to() -> None:
    # `A` is held at or above a floor it clears; `BBB` has no rows, so the
    # same floor on it cannot be compared.
    def floor(name: str, cohort: str) -> dict[str, Any]:
        return {
            "kind": "compare",
            "name": name,
            "high": {"kind": "row", "cohort": cohort, "effects": [{"kind": "average", "term": "ccy"}]},
            "low": {"kind": "constant", "value": -1000.0},
            "grid": {
                "column": "x",
                "points": {"kind": "stepped", "over": "union", "step": 0.5},
                "pairing": "same",
            },
            "relation": "ge",
            "gap": 0.0,
        }

    spec = {
        **spec_dict(),
        "cohort": {"mode": "independent", "column": "rating", "levels": ["A", "BBB"]},
        "constraints": [floor("a_floor", "A"), floor("bbb_floor", "BBB")],
    }
    data = frame()
    data["rating"] = "A"
    model = fit(ModelSpec(spec), data)
    curve = model.publish(AS_OF)

    held, skipped = curve.constraints
    assert set(held) == {"comparison", "outcome", "max_violation"}
    assert {"kind": "compare", **held["comparison"]} == spec["constraints"][0]
    assert held["outcome"] == {"status": "enforced"}
    assert held["max_violation"] == 0.0
    assert skipped["comparison"]["name"] == "bbb_floor"
    assert skipped["outcome"] == {"status": "skipped", "reason": "cohort_not_fitted"}
    assert skipped["max_violation"] is None
    # Each entry is the diagnostics' entry without its grid rows.
    for stored, summary in zip(curve.constraints, model.get_diagnostics().constraints, strict=True):
        assert stored == {key: value for key, value in summary.items() if key != "rows"}

    loaded = PublishedCurve.from_json(curve.to_json())
    assert loaded == curve
    assert loaded.constraints == curve.constraints
    # The loader holds the list to the spec's comparisons.
    document = json.loads(curve.to_json())
    document["constraints"].pop()
    with pytest.raises(ValueError, match=r"constraints must be the 2 comparisons"):
        PublishedCurve.from_json(json.dumps(document))


def changed(pointer: list[str | int], value: Any) -> str:
    """Return the published two-cohort curve as JSON with one value replaced."""
    document = json.loads(by_rating().to_json())
    target: Any = document
    for key in pointer[:-1]:
        target = target[key]
    target[pointer[-1]] = value
    return json.dumps(document)


def test_the_strict_loader_reports_contract_findings() -> None:
    with pytest.raises(ContractValidationError):
        PublishedCurve.from_json("{ not json")

    with pytest.raises(ContractValidationError) as unsupported:
        PublishedCurve.from_json(changed(["schema"], "finstack_quant.curve_fit_published_curve/2"))
    assert [finding["code"] for finding in unsupported.value.report] == ["contract/version-unsupported"]

    with pytest.raises(ContractValidationError) as structure:
        PublishedCurve.from_json(changed(["cohorts", 0, "curve", "extra"], 1))
    assert [finding["code"] for finding in structure.value.report] == ["contract/structure-invalid"]

    document = json.loads(by_rating().to_json())
    nodes = document["cohorts"][0]["curve"]["nodes"]
    cases = {
        "strictly ascending": changed(["cohorts", 0, "curve", "nodes"], list(reversed(nodes))),
        "has no curve": changed(["cohorts", 0, "curve"], None),
        "its outcome is no_data": changed(["cohorts", 1, "curve"], document["cohorts"][0]["curve"]),
        "declared order": changed(["cohorts"], list(reversed(document["cohorts"]))),
        "x_min below x_max": changed(["cohorts", 0, "curve", "x_min"], 99.0),
        "not a categorical term": changed(["cohorts", 0, "curve", "effects", 0, "term"], "base"),
        "max_iterations": changed(["spec", "control", "max_iterations"], 0),
    }
    for fragment, text in cases.items():
        with pytest.raises(ContractValidationError, match=fragment) as semantic:
            PublishedCurve.from_json(text)
        assert [finding["code"] for finding in semantic.value.report] == ["contract/semantic-invalid"]

    with pytest.raises(ContractLimitExceededError):
        PublishedCurve.from_json(json.dumps({"schema": MARKER, "padding": "x" * (65 * 1024 * 1024)}))


def test_the_table_views_agree_with_the_cohorts() -> None:
    curve = by_rating()
    stored = curve.cohorts[0]["curve"]
    rows = curve.get_curve_rows()
    assert isinstance(rows, ArrowTable)
    assert rows.column_names() == ["cohort", "x", "value"]
    assert rows.to_records() == [{"cohort": "A", "x": node["x"], "value": node["value"]} for node in stored["nodes"]]
    effects = curve.get_effect_rows()
    assert effects.column_names() == ["cohort", "term", "level", "value", "unit"]
    assert effects.to_records() == [
        {"cohort": "A", "term": effect["term"], "level": effect["level"], "value": effect["value"], "unit": "bp"}
        for effect in stored["effects"]
    ]
    assert list(rows.to_pandas().columns) == ["cohort", "x", "value"]
    assert rows.to_polars().height == len(stored["nodes"])

    spline_only = copy.deepcopy(spec_dict())
    del spline_only["terms"][1]
    del spline_only["search"]["values"]["ridge"]
    no_effects = fit(ModelSpec(spline_only), frame()).publish(AS_OF).get_effect_rows()
    assert (no_effects.num_rows, no_effects.column_names()) == (0, ["cohort", "term", "level", "value", "unit"])


def test_a_curve_query_is_a_value_with_a_wire_form() -> None:
    query = CurveQuery("A", 4.0, {"sector": "TECH", "ccy": "EUR"})
    assert (query.cohort, query.x, query.levels) == ("A", 4.0, {"ccy": "EUR", "sector": "TECH"})
    assert repr(query) == 'CurveQuery(cohort="A", x=4.0, levels={"ccy": "EUR", "sector": "TECH"})'
    assert CurveQuery("A", 4.0).levels == {}
    assert CurveQuery("A", 4.0, None) == CurveQuery("A", 4.0, {})
    text = query.to_json()
    assert text == '{"cohort":"A","x":4.0,"levels":{"ccy":"EUR","sector":"TECH"}}'
    assert CurveQuery.from_json(text) == query
    assert pickle.loads(pickle.dumps(query)) == query  # noqa: S301 - trusted in-process round trip
    assert query != CurveQuery("A", 4.5, {"sector": "TECH", "ccy": "EUR"})
    assert query != "not a query"
    # The levels are a copy: changing them does not reach the query.
    query.levels["ccy"] = "USD"
    assert query.levels["ccy"] == "EUR"
    with pytest.raises(ValueError, match="extra"):
        CurveQuery.from_json('{"cohort": "A", "x": 4.0, "levels": {}, "extra": 1}')
    with pytest.raises(TypeError):
        CurveQuery("A", "four")  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        CurveQuery("A", 4.0, {"ccy": 1})  # type: ignore[dict-item]
    # The constructor checks nothing else: a non-finite x is reported by value.
    assert math.isnan(CurveQuery("A", math.nan).x)
