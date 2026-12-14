"""``finstack_quant.curve_fit``: fitting, predicting and diagnostics through the Python binding."""

from __future__ import annotations

import copy
import datetime as dt
import decimal
import json
import math
from pathlib import Path
import pickle
from typing import Any

import pandas as pd
import polars as pl
import pyarrow as pa
import pytest

from finstack_quant.core.table import ArrowTable
from finstack_quant.curve_fit import Diagnostics, FittedModel, ModelSpec, PublishedCurve, fit

REFERENCE_PATH = (
    Path(__file__).resolve().parents[2] / "finstack-quant/curve_fit/tests/data/reference/categorical_fit.json"
)
REFERENCE: dict[str, Any] = json.loads(REFERENCE_PATH.read_text())
INPUTS: dict[str, Any] = REFERENCE["inputs"]
EXPECTED: dict[str, Any] = REFERENCE["expected"]
SUMMARY_KEYS = {
    "cohort",
    "outcome",
    "observations",
    "weight_sum",
    "effective_sample_size",
    "knots",
    "iterations",
    "degrees_of_freedom",
    "binding_rows",
    "scale",
    "threshold",
    "min_pivot",
    "min_curve_value",
    "tabulation_error",
}


def spec_dict() -> dict[str, Any]:
    """Return the pooled spec the reference fixture was fitted with."""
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
                "unseen": "zero",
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


def columns() -> dict[str, list[Any]]:
    """Return the fixture's training rows as plain columns."""
    return {
        "x": list(INPUTS["x"]),
        "y": list(INPUTS["y"]),
        "w": list(INPUTS["weight"]),
        "level": list(INPUTS["level"]),
    }


def by_rating() -> tuple[ModelSpec, pd.DataFrame]:
    """Return a two-cohort spec and rows for the first cohort only."""
    spec = spec_dict()
    spec["cohort"] = {"mode": "independent", "column": "rating", "levels": ["A", "BBB"]}
    frame = pd.DataFrame({**columns(), "rating": ["A"] * len(INPUTS["x"])})
    return ModelSpec(spec), frame


def assert_matches_reference(predicted: list[float]) -> None:
    scale = max(abs(value) for value in EXPECTED["fitted"])
    tolerance = REFERENCE["tolerance"]["relative"] * scale
    assert len(predicted) == len(EXPECTED["fitted"])
    for ours, reference in zip(predicted, EXPECTED["fitted"], strict=True):
        assert abs(ours - reference) <= tolerance


def arrow_table(data: dict[str, list[Any]]) -> ArrowTable:
    """Return the columns as this package's own Arrow table."""
    table = pa.table(data)
    sink = pa.BufferOutputStream()
    with pa.ipc.new_stream(sink, table.schema) as writer:
        writer.write_table(table)
    return ArrowTable.from_ipc(sink.getvalue().to_pybytes())


@pytest.mark.parametrize(
    "build",
    [pd.DataFrame, pl.DataFrame, pa.table, arrow_table],
    ids=["pandas", "polars", "pyarrow", "arrow_table"],
)
def test_a_fit_from_each_table_type_equals_the_reference(build: Any) -> None:
    table = build(columns())
    model = fit(ModelSpec(spec_dict()), table)
    predicted = model.predict(table)
    assert_matches_reference(predicted)
    # The table type does not reach the numbers.
    assert predicted == fit(ModelSpec(spec_dict()), pd.DataFrame(columns())).predict(pd.DataFrame(columns()))


def test_only_the_columns_the_spec_names_are_converted() -> None:
    frame = pd.DataFrame(columns())
    wide = frame.assign(
        as_of=dt.date(2026, 1, 2),
        payload=[{"nested": index} for index in range(len(frame))],
        flag=True,
    )
    spec = ModelSpec(spec_dict())
    assert fit(spec, wide).predict(wide) == fit(spec, frame).predict(frame)
    # predict needs neither the response nor the weights.
    assert fit(spec, frame).predict(frame[["x", "level"]]) == fit(spec, frame).predict(frame)
    # It does not convert them when they are there, whatever they hold.
    unreadable = frame.assign(y=dt.date(2026, 1, 2), w=[{"nested": index} for index in range(len(frame))])
    for build in (pd.DataFrame, pl.from_pandas, pa.Table.from_pandas):
        assert fit(spec, frame).predict(build(unreadable)) == fit(spec, frame).predict(frame)
    with pytest.raises(TypeError, match="y must contain numeric values"):
        fit(spec, unreadable)


@pytest.mark.parametrize(
    "encode",
    [
        lambda levels: levels.cast(pa.string()),
        lambda levels: levels.cast(pa.large_string()),
        lambda levels: levels.cast(pa.string_view()),
        lambda levels: levels.dictionary_encode(),
    ],
    ids=["string", "large_string", "string_view", "dictionary"],
)
def test_every_arrow_text_type_is_read_as_text(encode: Any) -> None:
    spec = ModelSpec(spec_dict())
    data = columns()
    frame = pd.DataFrame(data)
    expected = fit(spec, frame).predict(frame)
    levels = encode(pa.array(data["level"]))
    numbers = {name: data[name] for name in ("x", "y", "w")}
    table = pa.table({**numbers, "level": levels})
    assert fit(spec, table).predict(table) == expected
    # In several chunks, one of them empty.
    middle = len(frame) // 2
    chunked = pa.concat_tables([table.slice(0, middle), table.slice(middle, 0), table.slice(middle)])
    assert chunked.column("level").num_chunks == 3
    assert fit(spec, chunked).predict(chunked) == expected
    # A null level is a missing cell, named with its row.
    holed = list(data["level"])
    holed[5] = None
    with pytest.raises(ValueError, match=r"'level'.*row 5"):
        fit(spec, pa.table({**numbers, "level": encode(pa.array(holed, type=pa.string()))}))


def numeric_array(values: list[int], kind: pa.DataType) -> pa.Array:
    """Return whole numbers as an Arrow array of the numeric type ``kind``."""
    if pa.types.is_decimal(kind):
        return pa.array([decimal.Decimal(value) for value in values], type=kind)
    return pa.array(values, type=kind)


def test_integer_and_nullable_numeric_columns_are_read_as_floats() -> None:
    spec = spec_dict()
    spec["terms"] = spec["terms"][:1]
    del spec["search"]["values"]["ridge"]
    model_spec = ModelSpec(spec)
    whole = [1, 2, 3, 5, 8, 10]
    floats = pd.DataFrame({"x": [float(x) for x in whole], "y": [50.0 + 2.0 * x for x in whole], "w": [1.0] * 6})
    expected = fit(model_spec, floats).predict(floats)
    integers = floats.assign(x=whole, w=[1] * 6)
    assert fit(model_spec, integers).predict(integers) == expected
    nullable = floats.assign(x=pd.array(whole, dtype="Int64"), y=pd.array(floats["y"], dtype="Float64"))
    assert fit(model_spec, nullable).predict(nullable) == expected
    polars = pl.DataFrame({"x": whole, "y": list(floats["y"]), "w": [1] * 6})
    assert fit(model_spec, polars).predict(polars) == expected
    # Arrow: each numeric type is cast to a float, and a column in several
    # chunks is read as one.
    for x_type, w_type in [
        (pa.int32(), pa.int8()),
        (pa.uint16(), pa.float32()),
        (pa.decimal128(6, 2), pa.int64()),
        (pa.float64(), pa.decimal128(4, 1)),
    ]:
        arrow = pa.table({
            "x": numeric_array(whole, x_type),
            "y": pa.array(list(floats["y"]), type=pa.float64()),
            "w": numeric_array([1] * 6, w_type),
        })
        assert fit(model_spec, arrow).predict(arrow) == expected
        chunked = pa.concat_tables([arrow.slice(0, 2), arrow.slice(2, 1), arrow.slice(3)])
        assert chunked.column("x").num_chunks == 3
        assert fit(model_spec, chunked).predict(chunked) == expected
    # A null is a missing number, whatever the column's type and chunk.
    holed = pa.concat_tables([arrow.slice(0, 4), arrow.slice(4)]).set_column(
        2, "w", pa.chunked_array([pa.array([1, 1, 1, 1]), pa.array([None, 1])], type=pa.int64())
    )
    with pytest.raises(ValueError, match=r"'w'.*row 4"):
        fit(model_spec, holed)


def test_diagnostics_report_every_declared_cohort() -> None:
    spec, frame = by_rating()
    model = fit(spec, frame)
    assert isinstance(model, FittedModel)
    assert repr(model) == "FittedModel(cohorts=2, converged=1)"
    diagnostics = model.get_diagnostics()
    assert isinstance(diagnostics, Diagnostics)
    fitted, empty = diagnostics.cohorts
    assert set(fitted) == SUMMARY_KEYS
    assert fitted["cohort"] == "A"
    assert fitted["outcome"] == {"status": "converged"}
    assert fitted["observations"] == len(frame)
    assert fitted["weight_sum"] == pytest.approx(sum(INPUTS["weight"]))
    assert fitted["iterations"] == 0
    # Fixed knots are every cohort's knots; a cohort with no rows has none.
    assert fitted["knots"] == INPUTS["knots"]
    assert 2.0 < fitted["degrees_of_freedom"] < 6.0
    assert fitted["scale"] is None
    assert fitted["threshold"] is None
    assert 0.0 < fitted["min_pivot"] <= 1.0
    # A spec with no constraint has no row to bind and no summary of one.
    assert fitted["binding_rows"] == 0
    assert diagnostics.constraints == []
    assert empty == {
        "cohort": "BBB",
        "outcome": {"status": "no_data"},
        "observations": 0,
        "weight_sum": 0.0,
        "effective_sample_size": 0.0,
        "knots": [],
        "iterations": 0,
        "degrees_of_freedom": None,
        "binding_rows": None,
        "scale": None,
        "threshold": None,
        "min_pivot": None,
        "min_curve_value": None,
        "tabulation_error": None,
    }
    assert fitted["min_curve_value"] > 0.0
    assert 0.0 <= fitted["tabulation_error"] < 1e-11 * max(EXPECTED["fitted"])
    # No term is shared by cohorts that are fitted one at a time.
    assert diagnostics.shared_degrees_of_freedom is None


def test_diagnostics_are_a_value_with_a_wire_form() -> None:
    spec, frame = by_rating()
    diagnostics = fit(spec, frame).get_diagnostics()
    text = diagnostics.to_json()
    assert json.loads(text)["cohorts"] == diagnostics.cohorts
    again = Diagnostics.from_json(text)
    assert again == diagnostics
    assert again.to_json() == text
    assert pickle.loads(pickle.dumps(diagnostics)) == diagnostics  # noqa: S301 - trusted in-process round trip
    assert repr(diagnostics).startswith("Diagnostics(")
    assert diagnostics != Diagnostics.from_json('{"cohorts": [], "constraints": []}')
    assert diagnostics != "not diagnostics"
    with pytest.raises(ValueError, match="extra"):
        Diagnostics.from_json('{"cohorts": [], "constraints": [], "extra": 1}')
    with pytest.raises(ValueError, match="constraints"):
        Diagnostics.from_json('{"cohorts": []}')
    with pytest.raises(TypeError):
        Diagnostics()  # type: ignore[call-arg]


def test_a_joint_fit_equals_the_reference_and_counts_its_shared_term_once() -> None:
    reference = json.loads((REFERENCE_PATH.parent / "joint_fit.json").read_text())
    inputs, expected = reference["inputs"], reference["expected"]
    spec = spec_dict()
    spec["cohort"] = {"mode": "joint", "column": "rating", "levels": inputs["cohorts"]}
    spec["terms"][0]["knots"]["values"] = inputs["knots"]
    spec["terms"][1].update(scope="shared", unseen="error")
    spec["search"]["values"] = {
        "lambda": {"per_cohort": inputs["lambda_spline"]},
        "ridge": {"scalar": inputs["lambda_ridge"]},
    }
    spec["control"].update(tolerance=inputs["tolerance"], max_iterations=inputs["max_iterations"])
    frame = pd.DataFrame({
        "rating": inputs["cohort"],
        "x": inputs["x"],
        "y": inputs["y"],
        "w": inputs["weight"],
        "level": inputs["level"],
    })
    model = fit(ModelSpec(spec), frame)
    relative = reference["tolerance"]["relative"]
    size = max(abs(value) for value in expected["fitted"])
    assert model.predict(frame) == pytest.approx(expected["fitted"], rel=0, abs=relative * size)

    # The degrees of freedom are split: each cohort's own, and the shared
    # term's once, beside them.
    diagnostics = model.get_diagnostics()
    edf = expected["degrees_of_freedom"]
    assert [cohort["cohort"] for cohort in diagnostics.cohorts] == inputs["cohorts"]
    for cohort in diagnostics.cohorts:
        assert cohort["outcome"] == {"status": "converged"}
        assert cohort["degrees_of_freedom"] == pytest.approx(edf[cohort["cohort"]], rel=relative)
    assert diagnostics.shared_degrees_of_freedom == pytest.approx(edf["shared"], rel=relative)
    again = Diagnostics.from_json(diagnostics.to_json())
    assert again == diagnostics
    assert again.shared_degrees_of_freedom == diagnostics.shared_degrees_of_freedom

    # Every cohort publishes the one set of effects, and the curve carries
    # the shared number through its stored form.
    published = model.publish(dt.date(2026, 6, 30))
    first, second = (cohort["curve"]["effects"] for cohort in published.cohorts)
    assert first == second
    assert [effect["level"] for effect in first] == expected["levels"]
    assert [effect["value"] for effect in first] == pytest.approx(expected["effects"], rel=0, abs=relative * size)
    assert published.shared_degrees_of_freedom == diagnostics.shared_degrees_of_freedom
    stored = PublishedCurve.from_json(published.to_json())
    assert stored.shared_degrees_of_freedom == published.shared_degrees_of_freedom

    # A joint fit that did not converge has no shared number, and a curve
    # that claims one for it does not load.
    spec["loss"] = {"kind": "huber", "multiple": 1.345, "floor": 0.01, "burn_in": 1}
    spec["control"]["max_iterations"] = 2
    stalled = fit(ModelSpec(spec), frame.assign(y=inputs["y_huber"]))
    assert [cohort["outcome"] for cohort in stalled.get_diagnostics().cohorts] == [{"status": "not_converged"}] * 2
    assert stalled.get_diagnostics().shared_degrees_of_freedom is None
    unpublished = stalled.publish(dt.date(2026, 6, 30))
    assert unpublished.shared_degrees_of_freedom is None
    claimed = json.loads(unpublished.to_json())
    claimed["shared_degrees_of_freedom"] = 1.0
    with pytest.raises(ValueError, match="shared_degrees_of_freedom"):
        PublishedCurve.from_json(json.dumps(claimed))


def floor_at(name: str, value: float, cohort: str = "ALL") -> dict[str, Any]:
    """Return a constraint that keeps a cohort's base curve at or above ``value``."""
    return {
        "kind": "compare",
        "name": name,
        "high": {"kind": "row", "cohort": cohort, "effects": [{"kind": "average", "term": "ccy"}]},
        "low": {"kind": "constant", "value": value},
        "grid": {
            "column": "x",
            "points": {"kind": "stepped", "over": "union", "step": 0.25},
            "pairing": "same",
        },
        "relation": "ge",
        "gap": 0.0,
    }


def test_a_constraint_that_binds_moves_the_fit_and_reports_every_row() -> None:
    frame = pd.DataFrame(columns())
    free = fit(ModelSpec(spec_dict()), frame)
    lowest = free.get_diagnostics().cohorts[0]["min_curve_value"]

    # A floor the free curve clears changes nothing, to the bit.
    loose = spec_dict()
    loose["constraints"] = [floor_at("loose", lowest - 1.0)]
    unmoved = fit(ModelSpec(loose), frame)
    assert unmoved.predict(frame) == free.predict(frame)
    assert unmoved.get_diagnostics().cohorts[0]["binding_rows"] == 0

    # A floor half a unit above its lowest point is met at every grid row.
    spec = spec_dict()
    spec["constraints"] = [floor_at("loose", lowest - 1.0), floor_at("tight", lowest + 0.5)]
    held = fit(ModelSpec(spec), frame)
    diagnostics = held.get_diagnostics()
    assert held.predict(frame) != free.predict(frame)
    assert [summary["comparison"]["name"] for summary in diagnostics.constraints] == ["loose", "tight"]
    for summary, declared in zip(diagnostics.constraints, spec["constraints"], strict=True):
        assert set(summary) == {"comparison", "outcome", "rows", "max_violation"}
        assert {"kind": "compare", **summary["comparison"]} == declared
        assert summary["outcome"] == {"status": "enforced"}
        assert summary["rows"]
        for row in summary["rows"]:
            assert set(row) == {"high_x", "low_x", "slack", "binding", "multiplier"}
            assert row["high_x"] == row["low_x"]
            assert row["slack"] >= -1e-9
            assert row["binding"] == (abs(row["slack"]) <= 1e-9)
            assert row["binding"] or row["multiplier"] == 0.0
    loose_rows, tight_rows = (summary["rows"] for summary in diagnostics.constraints)
    assert not any(row["binding"] for row in loose_rows)
    binding = sum(row["binding"] for row in tight_rows)
    assert binding > 0
    assert diagnostics.cohorts[0]["binding_rows"] == binding
    # Between its grid points the curve may dip under the floor, by far
    # less than the half unit it was raised.
    assert 0.0 <= diagnostics.constraints[1]["max_violation"] < 0.05
    assert diagnostics.constraints[0]["max_violation"] == 0.0
    assert diagnostics.cohorts[0]["min_curve_value"] > lowest + 0.45

    again = Diagnostics.from_json(diagnostics.to_json())
    assert again == diagnostics
    assert again.constraints == diagnostics.constraints
    assert pickle.loads(pickle.dumps(diagnostics)) == diagnostics  # noqa: S301 - trusted in-process round trip


def test_a_comparison_that_cannot_be_made_is_skipped_with_its_reason() -> None:
    spec, frame = by_rating()
    declared = json.loads(spec.to_json())
    declared["constraints"] = [floor_at("a_floor", 0.0, "A"), floor_at("bbb_floor", 0.0, "BBB")]
    diagnostics = fit(ModelSpec(declared), frame).get_diagnostics()
    made, skipped = diagnostics.constraints
    assert made["outcome"] == {"status": "enforced"}
    assert skipped == {
        "comparison": {key: value for key, value in declared["constraints"][1].items() if key != "kind"},
        "outcome": {"status": "skipped", "reason": "cohort_not_fitted"},
        "rows": [],
        "max_violation": None,
    }


def test_constraints_no_fit_satisfies_are_an_error_naming_the_constraint_and_the_point() -> None:
    frame = pd.DataFrame(columns())
    spec = spec_dict()
    cap = floor_at("cap", 0.0)
    cap["high"], cap["low"] = {"kind": "constant", "value": 0.0}, cap["high"]
    spec["constraints"] = [floor_at("floor", 1.0), cap]
    with pytest.raises(ValueError, match=r"constraint '(floor|cap)' \(.*\) at x .* cannot all hold"):
        fit(ModelSpec(spec), frame)

    # Two pins of one point to two values contradict one another.
    pin = floor_at("pin", 10.0)
    pin.update(relation="eq", grid={"column": "x", "points": {"kind": "fixed", "values": [5.0]}, "pairing": "same"})
    other = {**copy.deepcopy(pin), "name": "other_pin"}
    other["low"]["value"] = 11.0
    spec["constraints"] = [pin, other]
    with pytest.raises(ValueError, match=r"constraint 'other_pin' .* at x 5 is an equality that contradicts the other"):
        fit(ModelSpec(spec), frame)


def pin_at(name: str, at: float, value: float, cohort: str = "ALL") -> dict[str, Any]:
    """Return ``cohort``'s curve held equal to ``value`` at the point ``at``."""
    pin = floor_at(name, value, cohort)
    pin.update(relation="eq", grid={"column": "x", "points": {"kind": "fixed", "values": [at]}, "pairing": "same"})
    return pin


def test_pins_too_close_to_hold_together_are_an_error_naming_the_second() -> None:
    frame = pd.DataFrame(columns())
    spec = spec_dict()
    # One apart in value, at a point a ten-millionth away: the second repeats
    # the first to within one part in 100,000 and asks for another value.
    spec["constraints"] = [pin_at("pin", 5.0, 10.0), pin_at("other_pin", 5.0 + 1e-7, 11.0)]
    with pytest.raises(
        ValueError, match=r"constraint 'other_pin' .* at x 5\.0000001 is an equality that contradicts the other"
    ):
        fit(ModelSpec(spec), frame)
    # A thousandth apart the curve passes through both.
    spec["constraints"] = [pin_at("pin", 5.0, 10.0), pin_at("other_pin", 5.001, 11.0)]
    model = fit(ModelSpec(spec), frame)
    assert [summary["outcome"] for summary in model.get_diagnostics().constraints] == [{"status": "enforced"}] * 2


def test_an_equality_on_a_grid_denser_than_the_spline_is_held_and_measured_at_its_points() -> None:
    frame = pd.DataFrame(columns())
    spec = spec_dict()
    held = floor_at("held", 10.0)
    held["relation"] = "eq"
    held["grid"]["points"]["step"] = 0.05
    spec["constraints"] = [held]
    model = fit(ModelSpec(spec), frame)
    summary = model.get_diagnostics().constraints[0]
    assert summary["outcome"] == {"status": "enforced"}
    assert len(summary["rows"]) > 100
    worst = max(abs(row["slack"]) for row in summary["rows"])
    assert worst <= 1e-9
    assert summary["max_violation"] == pytest.approx(worst, abs=1e-12)

    # One pin is met at its point, and the rest of the curve is not measured
    # against it.
    spec["constraints"] = [pin_at("pin", 5.0, 10.0)]
    pinned = fit(ModelSpec(spec), frame)
    assert pinned.get_diagnostics().constraints[0]["max_violation"] <= 1e-9
    assert max(abs(value - 10.0) for value in pinned.predict(frame)) > 1.0


def test_a_solve_the_constraints_defeat_is_that_cohorts_outcome_and_the_others_are_fitted() -> None:
    # Two cohorts with the same rows. `A` is pinned to zero at one point and
    # to a billion a thousandth away, which puts coefficients near a trillion,
    # where no slack can be shown to be within a billionth.
    spec = spec_dict()
    spec["cohort"] = {"mode": "independent", "column": "rating", "levels": ["A", "BBB"]}
    spec["constraints"] = [pin_at("low_pin", 5.0, 0.0, "A"), pin_at("high_pin", 5.001, 1e9, "A")]
    rows = len(INPUTS["x"])
    doubled = {name: values * 2 for name, values in columns().items()}
    frame = pd.DataFrame({**doubled, "rating": ["A"] * rows + ["BBB"] * rows})
    model = fit(ModelSpec(spec), frame)

    diagnostics = model.get_diagnostics()
    failed, fitted = diagnostics.cohorts
    assert failed["outcome"] == {"status": "solve_failed", "failure": "row_outside_tolerance"}
    assert failed["degrees_of_freedom"] is None
    assert failed["binding_rows"] is None
    assert fitted["outcome"] == {"status": "converged"}
    assert [summary["outcome"] for summary in diagnostics.constraints] == [
        {"status": "skipped", "reason": "cohort_not_fitted"}
    ] * 2
    assert repr(model) == "FittedModel(cohorts=2, converged=1)"

    # The other cohort is the fit it would have been, and is served.
    assert_matches_reference(model.predict(frame[frame["rating"] == "BBB"]))
    with pytest.raises(ValueError, match=r"cohort 'A', which has no converged fit \(outcome: solve_failed\)"):
        model.predict(frame)
    curve = model.publish(dt.date(2026, 6, 30))
    assert [cohort["curve"] is None for cohort in curve.cohorts] == [True, False]
    assert PublishedCurve.from_json(curve.to_json()) == curve


def test_a_fitted_model_has_no_wire_form() -> None:
    model = fit(ModelSpec(spec_dict()), pd.DataFrame(columns()))
    with pytest.raises(TypeError):
        pickle.dumps(model)
    with pytest.raises(TypeError):
        FittedModel()  # type: ignore[call-arg]
    assert not hasattr(model, "to_json")


def test_a_huber_fit_reports_its_scale_and_threshold() -> None:
    spec = spec_dict()
    spec["loss"] = {"kind": "huber", "multiple": 1.345, "floor": 0.01, "burn_in": 3}
    summary = fit(ModelSpec(spec), pd.DataFrame(columns())).get_diagnostics().cohorts[0]
    assert summary["outcome"] == {"status": "converged"}
    assert summary["iterations"] > 3
    assert summary["threshold"] == pytest.approx(1.345 * summary["scale"])


@pytest.mark.parametrize(
    ("change", "fragment"),
    [
        (lambda frame: frame.drop(columns="w"), "'w' is not in the table"),
        (lambda frame: frame.assign(x=frame["level"]), "'x'"),
        (lambda frame: frame.assign(level=frame["x"]), "'level'"),
        (lambda frame: frame.assign(y=frame["y"].where(frame.index != 4)), "'y'.*row 4"),
        (lambda frame: frame.assign(x=frame["x"].where(frame.index != 2, float("inf"))), "'x'.*row 2"),
        (lambda frame: frame.assign(w=frame["w"].where(frame.index != 7, 0.0)), "'w'.*row 7"),
        (lambda frame: frame.assign(level=frame["level"].where(frame.index != 5, None)), "'level'.*row 5"),
        (lambda frame: frame.assign(level=frame["level"].where(frame.index != 3, "")), "'level'.*row 3"),
    ],
    ids=[
        "absent_column",
        "text_where_numbers_are_read",
        "numbers_where_text_is_read",
        "missing_number",
        "infinite_number",
        "zero_weight",
        "missing_level",
        "empty_level",
    ],
)
def test_fit_names_the_column_and_row_it_rejects(change: Any, fragment: str) -> None:
    with pytest.raises(ValueError, match=fragment):
        fit(ModelSpec(spec_dict()), change(pd.DataFrame(columns())))


def test_a_missing_cell_is_reported_the_same_from_polars_and_arrow() -> None:
    data = columns()
    data["y"][4] = None
    data["level"][5] = None
    spec = ModelSpec(spec_dict())
    for build in (pl.DataFrame, pa.table):
        with pytest.raises(ValueError, match=r"'y'.*row 4"):
            fit(spec, build(data))
    data["y"][4] = 1.0
    for build in (pl.DataFrame, pa.table):
        with pytest.raises(ValueError, match=r"'level'.*row 5"):
            fit(spec, build(data))


def test_fit_rejects_what_is_not_a_table_or_a_spec() -> None:
    spec = ModelSpec(spec_dict())
    frame = pd.DataFrame(columns())
    for not_a_table in (columns(), [[1.0, 2.0]], "x,y,w", None):
        with pytest.raises(TypeError, match="DataFrame"):
            fit(spec, not_a_table)
    with pytest.raises(TypeError):
        fit(spec_dict(), frame)  # type: ignore[arg-type]
    # A column that holds neither numbers nor text is named.
    with pytest.raises(TypeError, match="x must contain numeric values"):
        fit(spec, frame.assign(x=[dt.date(2026, 1, 2)] * len(frame)))
    for build in (pd.DataFrame, pl.DataFrame, pa.table):
        with pytest.raises(TypeError, match='Column "w" has non-numeric'):
            fit(spec, build({**columns(), "w": [True] * len(frame)}))


def test_an_undeclared_cohort_is_an_error_and_a_thin_one_is_an_outcome() -> None:
    spec, frame = by_rating()
    stray = frame.assign(rating=["A"] * (len(frame) - 1) + ["CCC"])
    with pytest.raises(ValueError, match=r"'rating'.*CCC"):
        fit(spec, stray)
    thin = pd.concat([frame, frame.head(3).assign(rating="BBB", x=4.0)], ignore_index=True)
    outcomes = [summary["outcome"] for summary in fit(spec, thin).get_diagnostics().cohorts]
    assert outcomes == [{"status": "converged"}, {"status": "unidentified", "check": "distinct_x"}]


def test_support_knots_are_chosen_for_each_cohort_from_its_own_rows() -> None:
    # `A` holds eight rows around each of 1, 2, 3 and 5; `BBB` around each of
    # 3, 5, 7 and 10; `BB` holds two rows around each of 3, 5 and 7.
    centers = {"A": [1.0, 2.0, 3.0, 5.0], "BBB": [3.0, 5.0, 7.0, 10.0], "BB": [3.0, 5.0, 7.0]}
    rows = [
        (rating, center + 0.05 * (index - (count - 1) / 2))
        for rating, count in [("A", 8), ("BBB", 8), ("BB", 2)]
        for center in centers[rating]
        for index in range(count)
    ]
    frame = pd.DataFrame({
        "rating": [rating for rating, _ in rows],
        "x": [x for _, x in rows],
        "y": [100.0 + 20.0 * math.log1p(x) + math.sin(7.0 * x) for _, x in rows],
        "w": [1.0] * len(rows),
        "level": ["USD", "EUR"] * (len(rows) // 2),
    })
    spec = spec_dict()
    spec["cohort"] = {"mode": "independent", "column": "rating", "levels": ["A", "BBB", "BB"]}
    spec["terms"][0]["knots"] = {
        "kind": "support",
        "candidates": [1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0],
        "min_count": 5,
    }
    model = fit(ModelSpec(spec), frame)
    outcomes = [summary["outcome"] for summary in model.get_diagnostics().cohorts]
    assert outcomes == [
        {"status": "converged"},
        {"status": "converged"},
        {"status": "unidentified", "check": "knots"},
    ]

    # The nodes are the knots a cohort kept and the two ends of its rows. A
    # candidate with too few rows around it, or outside the rows, is not one.
    curves = {cohort["summary"]["cohort"]: cohort["curve"] for cohort in model.publish("2026-06-30").cohorts}
    assert [node["x"] for node in curves["A"]["nodes"]] == pytest.approx([0.825, 1.0, 2.0, 3.0, 5.0, 5.175])
    assert [node["x"] for node in curves["BBB"]["nodes"]] == pytest.approx([2.825, 3.0, 5.0, 7.0, 10.0, 10.175])
    assert curves["BB"] is None

    # A lower count keeps the thin cohort's three candidates.
    spec["terms"][0]["knots"]["min_count"] = 2
    lenient = fit(ModelSpec(spec), frame)
    assert lenient.get_diagnostics().cohorts[2]["outcome"] == {"status": "converged"}


def test_predict_names_what_it_cannot_serve() -> None:
    spec, frame = by_rating()
    model = fit(spec, frame)
    with pytest.raises(ValueError, match="BBB"):
        model.predict(frame.head(2).assign(rating="BBB"))
    with pytest.raises(ValueError, match="'x' is not in the table"):
        model.predict(frame[["rating", "level"]])
    with pytest.raises(TypeError, match="DataFrame"):
        model.predict({"x": [1.0]})

    strict = copy.deepcopy(spec_dict())
    strict["terms"][1]["unseen"] = "error"
    data = pd.DataFrame(columns())
    strict_model = fit(ModelSpec(strict), data)
    with pytest.raises(ValueError, match=r"'level'.*JPY"):
        strict_model.predict(data.head(2).assign(level="JPY"))
    # Under `zero` an unseen level predicts the base curve.
    lenient = fit(ModelSpec(spec_dict()), data)
    base = lenient.predict(pd.DataFrame({"x": [5.0], "level": ["JPY"]}))[0]
    effects = [lenient.predict(pd.DataFrame({"x": [5.0], "level": [level]}))[0] - base for level in EXPECTED["levels"]]
    assert effects == pytest.approx(EXPECTED["effects"], abs=REFERENCE["tolerance"]["relative"] * abs(base))


def test_predict_clamps_to_the_range_the_cohort_was_fitted_on() -> None:
    data = pd.DataFrame(columns())
    model = fit(ModelSpec(spec_dict()), data)
    low, high = min(INPUTS["x"]), max(INPUTS["x"])
    probe = pd.DataFrame({"x": [low - 5.0, low, high, high + 5.0], "level": ["USD"] * 4})
    below, at_low, at_high, above = model.predict(probe)
    assert below == at_low
    assert above == at_high
