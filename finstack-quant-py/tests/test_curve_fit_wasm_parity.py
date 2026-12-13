"""Cross-host golden for the curve-fit toolkit.

``tests/data/curve_fit_wasm_parity.json`` holds the inputs of one synthetic
fit and what the Python host returns for them: the diagnostics, the published
curve, predictions, a grid of queries and the errors a reader of the curve
meets. It also holds the same rows fitted jointly, with the sector effect
shared by the cohorts, and that joint fit held to constraints: an order
across the cohorts that binds, a curve that may not fall, a gap between two
levels of the shared term, a comparison that is skipped, and a pair of
constraints no fit satisfies. Last it holds the first fit with each cohort's
knots chosen by support, at a count that leaves the two fitted cohorts on
different knots and at one that leaves neither with three. This module pins
Python to that file and
``finstack-quant-wasm/tests/facade/curve_fit_parity.test.mjs`` pins the WASM
``curve_fit`` namespace to the same file, so each case is a cross-host
golden: both hosts call the same Rust entry point.

Structure, order, strings and error types are compared exactly. Numbers are
compared at the tolerance the file states. The tests read their inputs from
the file, so they do not depend on the platform's ``log1p`` or ``sin``.

Regenerate the file after an intentional change with
``uv run --no-sync python finstack-quant-py/tests/test_curve_fit_wasm_parity.py``.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import CurveQuery, Diagnostics, FittedModel, ModelSpec, PublishedCurve, fit

GOLDEN_PATH = Path(__file__).parent / "data" / "curve_fit_wasm_parity.json"
AS_OF = "2026-06-30"
SECTORS = ["FIN", "TECH", "UTIL"]
OFFSET = {"FIN": 6.0, "TECH": -4.0, "UTIL": 1.0}
EXCEPTIONS: dict[str, type[Exception]] = {"KeyError": KeyError, "ValueError": ValueError}
QUERY_X = (-1.0, 0.6, 1.0, 2.2, 4.0, 5.0, 7.75, 8.5, 10.0, 11.4, 20.0)
QUERY_LEVELS: tuple[dict[str, str], ...] = (
    {},
    {"sector": "FIN"},
    {"sector": "TECH"},
    {"sector": "UTIL"},
    {"sector": "ENERGY"},
)


def spec(unseen: str) -> dict[str, Any]:
    """The model: four declared cohorts, a spline, a sector effect, Huber loss."""
    return {
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": {"mode": "independent", "column": "rating", "levels": ["A", "BBB", "BB", "B"]},
        "response": {"column": "spread", "transform": "identity", "unit": "bp"},
        "weights": {"kind": "effective_sample_size", "column": "weight"},
        "terms": [
            {
                "kind": "spline",
                "name": "base",
                "x": "duration",
                "basis": "natural_cubic",
                "knots": {"kind": "fixed", "values": [1.0, 3.0, 5.0, 7.0, 10.0]},
                "scope": "per_cohort",
                "penalties": [{"kind": "curvature", "weight": "lambda_s"}],
            },
            {
                "kind": "categorical",
                "name": "sector",
                "column": "sector",
                "unseen": unseen,
                "scope": "per_cohort",
                "penalties": [{"kind": "ridge", "weight": "lambda_a"}],
            },
        ],
        "loss": {"kind": "huber", "multiple": 1.345, "floor": 0.5, "burn_in": 5},
        "search": {
            "kind": "fixed",
            "values": {
                "lambda_a": {"scalar": 0.5},
                "lambda_s": {"per_cohort": {"A": 2.0, "B": 1.0, "BB": 1.0, "BBB": 1.0}},
            },
        },
        "control": {
            "tolerance": 1e-8,
            "max_iterations": 400,
            "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9,
        },
        "constraints": [],
    }


def joint_spec() -> dict[str, Any]:
    """The same model fitted jointly, with one sector effect for every cohort."""
    joint = spec("error")
    joint["cohort"]["mode"] = "joint"
    joint["terms"][1]["scope"] = "shared"
    return joint


def support_spec(min_count: int) -> dict[str, Any]:
    """The same model with each cohort's knots chosen from where its rows lie.

    At a count of four cohort ``A`` keeps all seven candidates and ``BBB``
    keeps 2, 3, 5 and 7: the candidate 1 lies below its rows and 9 above
    them. Rows of ``BBB`` sit exactly on the midpoints 1.5 and 2.5, and count
    for the candidate above. At a count of nine each keeps only 5 and 7.
    """
    chosen = spec("zero")
    chosen["terms"][0]["knots"] = {
        "kind": "support",
        "candidates": [1.0, 2.0, 3.0, 5.0, 7.0, 9.0, 11.0],
        "min_count": min_count,
    }
    return chosen


def fin_row(cohort: str, sector: str = "FIN") -> dict[str, Any]:
    """One side of a constraint: a cohort's curve at one sector."""
    return {"kind": "row", "cohort": cohort, "effects": [{"kind": "level", "term": "sector", "level": sector}]}


def constrained_spec() -> dict[str, Any]:
    """The joint model held to three constraints.

    ``rating_order`` asks each rating to sit 80 above the one before it at
    one sector, over the union of the two ranges; the data put BBB 66 to 81
    above A, so it binds, and its step from BBB to BB is skipped because BB
    is not fitted. ``a_rises`` asks A's curve not to fall from one grid point
    to the next. ``utility_premium`` asks for a gap of 8 between two levels
    of the shared sector effect, which the data put near 5.
    """
    constrained = joint_spec()
    stepped = {"column": "duration", "points": {"kind": "stepped", "over": "union", "step": 0.5}}
    constrained["constraints"] = [
        {
            "kind": "ordered_ladder",
            "name": "rating_order",
            "across": ["A", "BBB", "BB"],
            "within": None,
            "others": [{"kind": "level", "term": "sector", "level": "FIN"}],
            "grid": {**stepped, "pairing": "same"},
            "gap": 80.0,
        },
        {
            "kind": "compare",
            "name": "a_rises",
            "high": fin_row("A"),
            "low": fin_row("A"),
            "grid": {**stepped, "pairing": "consecutive"},
            "relation": "ge",
            "gap": 0.0,
        },
        {
            "kind": "compare",
            "name": "utility_premium",
            "high": fin_row("A", "UTIL"),
            "low": fin_row("A", "TECH"),
            "grid": {"column": "duration", "points": {"kind": "fixed", "values": [4.0]}, "pairing": "same"},
            "relation": "ge",
            "gap": 8.0,
        },
    ]
    return constrained


def infeasible_spec() -> dict[str, Any]:
    """The constrained model with a cap and a floor no curve meets together."""
    infeasible = constrained_spec()
    at_four = {"column": "duration", "points": {"kind": "fixed", "values": [4.0]}, "pairing": "same"}
    infeasible["constraints"] += [
        {
            "kind": "compare",
            "name": "capped",
            "high": {"kind": "constant", "value": 100.0},
            "low": fin_row("BBB"),
            "grid": at_four,
            "relation": "ge",
            "gap": 0.0,
        },
        {
            "kind": "compare",
            "name": "floored",
            "high": fin_row("BBB"),
            "low": {"kind": "constant", "value": 150.0},
            "grid": at_four,
            "relation": "ge",
            "gap": 0.0,
        },
    ]
    return infeasible


def training_columns() -> dict[str, list[Any]]:
    """Closed-form synthetic rows, rounded to four decimals. No market data."""
    rating: list[str] = []
    duration: list[float] = []
    sector: list[str] = []
    spread: list[float] = []
    weight: list[float] = []

    def add(cohort: str, x: float, level: str, y: float, w: float) -> None:
        rating.append(cohort)
        duration.append(round(x, 4))
        sector.append(level)
        spread.append(round(y, 4))
        weight.append(round(w, 4))

    # Cohort A: 48 rows over [0.6, 11.4], three sectors, two rows moved off
    # the curve.
    for index in range(48):
        x = round(0.6 + 10.8 * index / 47, 4)
        level = SECTORS[index % 3]
        y = 70.0 + 28.0 * math.log1p(x) + OFFSET[level] + 1.5 * math.sin(2.3 * index)
        add("A", x, level, y + (60.0 if index in (11, 30) else 0.0), 0.5 + (index % 4) * 0.75)

    # Cohort BBB: 36 rows over [1.5, 8.5], two of the three sectors.
    for index in range(36):
        x = round(1.5 + 7.0 * index / 35, 4)
        level = SECTORS[index % 2]
        y = 120.0 + 45.0 * math.log1p(x) + 1.4 * OFFSET[level] + 2.0 * math.cos(1.7 * index)
        add("BBB", x, level, y, 1.0 + (index % 3) * 0.5)

    # Cohort BB: three rows at one duration, which identify no curve.
    for index in range(3):
        add("BB", 4.0, SECTORS[index], 300.0 + 5.0 * index, 1.0)

    # Cohort B is declared and has no rows.
    return {"rating": rating, "duration": duration, "sector": sector, "spread": spread, "weight": weight}


def envelope(columns: dict[str, list[Any]]) -> dict[str, Any]:
    """Columns as a ``TableEnvelope`` wire dict, which the WASM host takes as is."""
    return {
        "row_count": len(next(iter(columns.values()))),
        "columns": [
            {
                "name": name,
                "data": {"type": "string" if isinstance(values[0], str) else "float64", "values": values},
            }
            for name, values in columns.items()
        ],
    }


def frame(table: dict[str, Any]) -> pd.DataFrame:
    """The columns of a ``TableEnvelope`` wire dict as a data frame."""
    return pd.DataFrame({column["name"]: column["data"]["values"] for column in table["columns"]})


def failure(curve: PublishedCurve, query: dict[str, Any]) -> dict[str, Any]:
    """The exception a query raises, as the golden stores it."""
    try:
        curve.value(query)
    except (KeyError, ValueError) as error:
        return {"query": query, "exception": type(error).__name__, "message": error.args[0]}
    raise AssertionError(query)


def fit_failure(model_spec: dict[str, Any], rows: pd.DataFrame) -> dict[str, Any]:
    """The exception a fit raises, as the golden stores it."""
    try:
        fit(ModelSpec(model_spec), rows)
    except ValueError as error:
        return {"exception": type(error).__name__, "message": error.args[0]}
    raise AssertionError("the fit was expected to fail")


def compute() -> dict[str, Any]:
    """Inputs and Python outputs of the golden."""
    data = envelope(training_columns())
    probe = envelope({
        "rating": ["A", "A", "A", "BBB", "BBB", "BBB"],
        "duration": [0.0, 4.25, 15.0, 1.0, 6.5, 9.75],
        "sector": ["FIN", "TECH", "UTIL", "FIN", "TECH", "UTIL"],
    })
    model = fit(ModelSpec(spec("zero")), frame(data))
    published = model.publish(AS_OF)
    strict = fit(ModelSpec(spec("error")), frame(data)).publish(AS_OF)
    joint = fit(ModelSpec(joint_spec()), frame(data))
    constrained = fit(ModelSpec(constrained_spec()), frame(data))
    support = fit(ModelSpec(support_spec(4)), frame(data))
    sparse = fit(ModelSpec(support_spec(9)), frame(data))
    queries = [
        {"query": query, "value": published.value(query)}
        for cohort in ("A", "BBB")
        for x in QUERY_X
        for levels in QUERY_LEVELS
        for query in [{"cohort": cohort, "x": x, "levels": levels}]
    ]
    return {
        "description": (
            "Python outputs of one synthetic curve fit, for the cross-host tests. Inputs are "
            "closed-form sequences rounded to four decimals; no market data."
        ),
        "as_of": AS_OF,
        "spec": spec("zero"),
        "strict_spec": spec("error"),
        "joint_spec": joint_spec(),
        "constrained_spec": constrained_spec(),
        "infeasible_spec": infeasible_spec(),
        "support_spec": support_spec(4),
        "sparse_spec": support_spec(9),
        "data": data,
        "probe": probe,
        "tolerance": {
            "relative": 1e-12,
            "reason": (
                "Both hosts call one Rust implementation whose arithmetic is addition, multiplication, "
                "division and square root, the constrained solve included, so equal results are "
                "expected; the tolerance allows for a target that rounds a last bit differently."
            ),
        },
        "expected": {
            "diagnostics": json.loads(model.get_diagnostics().to_json()),
            "published": json.loads(published.to_json()),
            "predicted": model.predict(frame(probe)),
            "queries": queries,
            "errors": {
                "published": [
                    failure(published, {"cohort": "CCC", "x": 4.0, "levels": {}}),
                    failure(published, {"cohort": "BB", "x": 4.0, "levels": {}}),
                    failure(published, {"cohort": "B", "x": 4.0, "levels": {}}),
                    failure(published, {"cohort": "A", "x": 4.0, "levels": {"base": "FIN"}}),
                    failure(published, {"cohort": "A", "x": 4.0, "levels": {"region": "EU"}}),
                ],
                "strict": [
                    failure(strict, {"cohort": "A", "x": 4.0, "levels": {"sector": "ENERGY"}}),
                    failure(strict, {"cohort": "BBB", "x": 4.0, "levels": {"sector": "UTIL"}}),
                ],
            },
            "joint": {
                "diagnostics": json.loads(joint.get_diagnostics().to_json()),
                "published": json.loads(joint.publish(AS_OF).to_json()),
                "predicted": joint.predict(frame(probe)),
            },
            "constrained": {
                "diagnostics": json.loads(constrained.get_diagnostics().to_json()),
                "published": json.loads(constrained.publish(AS_OF).to_json()),
                "predicted": constrained.predict(frame(probe)),
                "infeasible": fit_failure(infeasible_spec(), frame(data)),
            },
            "support": {
                "diagnostics": json.loads(support.get_diagnostics().to_json()),
                "published": json.loads(support.publish(AS_OF).to_json()),
                "predicted": support.predict(frame(probe)),
                "sparse_diagnostics": json.loads(sparse.get_diagnostics().to_json()),
            },
        },
    }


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


def test_the_golden_holds_every_kind_of_cohort(golden: dict[str, Any]) -> None:
    outcomes = [cohort["outcome"] for cohort in golden["expected"]["diagnostics"]["cohorts"]]
    assert outcomes == [
        {"status": "converged"},
        {"status": "converged"},
        {"status": "unidentified", "check": "distinct_x"},
        {"status": "no_data"},
    ]
    curves = [cohort["curve"] is not None for cohort in golden["expected"]["published"]["cohorts"]]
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
    assert len(cases) == 2 * len(QUERY_X) * len(QUERY_LEVELS)
    for case in cases:
        query = case["query"]
        assert_matches(published.value(query), case["value"], golden["tolerance"]["relative"], str(query))
        typed = CurveQuery(query["cohort"], query["x"], query["levels"])
        assert published.value(typed) == published.value(query)


def test_the_stored_curve_loads_and_serves_its_queries(golden: dict[str, Any]) -> None:
    stored = PublishedCurve.from_json(json.dumps(golden["expected"]["published"]))
    for case in golden["expected"]["queries"]:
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


def test_the_joint_fit_matches_the_shared_golden(golden: dict[str, Any]) -> None:
    relative = golden["tolerance"]["relative"]
    expected = golden["expected"]["joint"]
    joint = fit(ModelSpec(golden["joint_spec"]), frame(golden["data"]))
    diagnostics = joint.get_diagnostics()
    assert_matches(json.loads(diagnostics.to_json()), expected["diagnostics"], relative)
    assert_matches(
        diagnostics.shared_degrees_of_freedom, expected["diagnostics"]["shared_degrees_of_freedom"], relative
    )
    assert_matches(json.loads(joint.publish(golden["as_of"]).to_json()), expected["published"], relative)
    assert_matches(joint.predict(frame(golden["probe"])), expected["predicted"], relative)

    # The golden's joint fit shares its sector effect: both fitted cohorts
    # publish one set of effects, a sector only the first cohort holds among
    # them, and the shared coefficients are counted once.
    first, second = (cohort["curve"]["effects"] for cohort in expected["published"]["cohorts"][:2])
    assert first == second
    assert [effect["level"] for effect in first] == SECTORS
    assert expected["diagnostics"]["shared_degrees_of_freedom"] > 0.0
    assert golden["expected"]["diagnostics"]["shared_degrees_of_freedom"] is None
    assert [cohort["outcome"] for cohort in expected["diagnostics"]["cohorts"]] == [
        cohort["outcome"] for cohort in golden["expected"]["diagnostics"]["cohorts"]
    ]


def test_the_support_knot_fit_matches_the_shared_golden(golden: dict[str, Any]) -> None:
    relative = golden["tolerance"]["relative"]
    expected = golden["expected"]["support"]
    support = fit(ModelSpec(golden["support_spec"]), frame(golden["data"]))
    assert_matches(json.loads(support.get_diagnostics().to_json()), expected["diagnostics"], relative)
    assert_matches(json.loads(support.publish(golden["as_of"]).to_json()), expected["published"], relative)
    assert_matches(support.predict(frame(golden["probe"])), expected["predicted"], relative)

    # Each cohort's nodes are the candidates it kept and the ends of its
    # rows: the two cohorts are fitted on different knots.
    first, second = (
        [node["x"] for node in cohort["curve"]["nodes"]] for cohort in expected["published"]["cohorts"][:2]
    )
    assert first == [0.6, 1.0, 2.0, 3.0, 5.0, 7.0, 9.0, 11.0, 11.4]
    assert second == [1.5, 2.0, 3.0, 5.0, 7.0, 8.5]

    # At a stricter count neither cohort keeps three knots.
    sparse = fit(ModelSpec(golden["sparse_spec"]), frame(golden["data"]))
    assert_matches(json.loads(sparse.get_diagnostics().to_json()), expected["sparse_diagnostics"], relative)
    assert [cohort["outcome"] for cohort in expected["sparse_diagnostics"]["cohorts"]] == [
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
    assert_matches(json.loads(held.publish(golden["as_of"]).to_json()), expected["published"], relative)
    assert_matches(held.predict(frame(golden["probe"])), expected["predicted"], relative)

    # What the golden's constrained fit holds: the ladder's two steps, the
    # second skipped; a curve that may not fall, read at neighbouring points;
    # and a gap inside the shared term.
    order, skipped, rises, premium = expected["diagnostics"]["constraints"]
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
    binding = sum(row["binding"] for summary in (order, rises, premium) for row in summary["rows"])
    cohorts = expected["diagnostics"]["cohorts"]
    assert [cohort["binding_rows"] for cohort in cohorts] == [binding, binding, None, None]
    assert [cohort["binding_rows"] for cohort in golden["expected"]["joint"]["diagnostics"]["cohorts"]] == [
        0,
        0,
        None,
        None,
    ]
    # The constraints moved the fit, and the curve carries them in its spec.
    assert expected["predicted"] != golden["expected"]["joint"]["predicted"]
    assert expected["published"]["spec"]["constraints"] == golden["constrained_spec"]["constraints"]


def test_infeasible_constraints_match_the_shared_golden(golden: dict[str, Any]) -> None:
    case = golden["expected"]["constrained"]["infeasible"]
    assert case["exception"] == "ValueError"
    with pytest.raises(ValueError, match="cannot all hold") as raised:
        fit(ModelSpec(golden["infeasible_spec"]), frame(golden["data"]))
    assert type(raised.value) is ValueError
    assert raised.value.args[0] == case["message"]
    assert "'capped'" in case["message"] or "'floored'" in case["message"]
    assert "duration 4" in case["message"]


if __name__ == "__main__":
    GOLDEN_PATH.write_text(json.dumps(compute(), indent=1) + "\n")
