"""``finstack_quant.curve_fit``: fitting, predicting and diagnostics through the Python binding."""

from __future__ import annotations

import copy
import datetime as dt
import decimal
import json
from pathlib import Path
import pickle
from typing import Any

import pandas as pd
import polars as pl
import pyarrow as pa
import pytest

from finstack_quant.core.table import ArrowTable
from finstack_quant.curve_fit import Diagnostics, FittedModel, ModelSpec, PublishedCurve, fit

ROWS_PATH = Path(__file__).resolve().parents[2] / "finstack-quant/curve_fit/tests/data/pooled_rows.json"
INPUTS: dict[str, Any] = json.loads(ROWS_PATH.read_text())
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
    """Return a pooled spec for the fixture's rows."""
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


def pandas_fit() -> list[float]:
    """Return the fitted values from a plain pandas frame, which the goldens check."""
    frame = pd.DataFrame(columns())
    return fit(ModelSpec(spec_dict()), frame).predict(frame)


def arrow_table(data: dict[str, list[Any]]) -> ArrowTable:
    """Return the columns as this package's own Arrow table."""
    table = pa.table(data)
    sink = pa.BufferOutputStream()
    with pa.ipc.new_stream(sink, table.schema) as writer:
        writer.write_table(table)
    return ArrowTable.from_ipc(sink.getvalue().to_pybytes())


@pytest.mark.parametrize(
    "build",
    [pl.DataFrame, pa.table, arrow_table],
    ids=["polars", "pyarrow", "arrow_table"],
)
def test_the_table_type_does_not_reach_the_numbers(build: Any) -> None:
    table = build(columns())
    model = fit(ModelSpec(spec_dict()), table)
    assert model.predict(table) == pandas_fit()


def test_only_the_columns_the_spec_names_are_converted() -> None:
    frame = pd.DataFrame(columns())
    wide = frame.assign(
        as_of=dt.date(2026, 1, 2),
        payload=[{"nested": index} for index in range(len(frame))],
        flag=True,
    )
    spec = ModelSpec(spec_dict())
    expected = pandas_fit()
    assert fit(spec, wide).predict(wide) == expected
    # predict needs neither the response nor the weights.
    assert fit(spec, frame).predict(frame[["x", "level"]]) == expected
    # It does not convert them when they are there, whatever they hold.
    unreadable = frame.assign(y=dt.date(2026, 1, 2), w=[{"nested": index} for index in range(len(frame))])
    for build in (pd.DataFrame, pl.from_pandas, pa.Table.from_pandas):
        assert fit(spec, frame).predict(build(unreadable)) == expected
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
    expected = pandas_fit()
    levels = encode(pa.array(data["level"]))
    numbers = {name: data[name] for name in ("x", "y", "w")}
    table = pa.table({**numbers, "level": levels})
    assert fit(spec, table).predict(table) == expected
    # In several chunks, one of them empty.
    middle = table.num_rows // 2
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
    floats = pd.DataFrame({"x": [float(x) for x in whole], "y": [52.0, 54.0, 56.0, 60.0, 66.0, 70.0], "w": [1.0] * 6})
    # The affine response has zero curvature penalty, so the fit
    # interpolates it to solver roundoff on each input representation.
    expected = pytest.approx([52.0, 54.0, 56.0, 60.0, 66.0, 70.0], abs=1e-10, rel=0)
    assert fit(model_spec, floats).predict(floats) == expected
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
    assert fitted["weight_sum"] == pytest.approx(105.0)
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
    assert 0.0 <= fitted["tabulation_error"] < 1e-11 * max(model.predict(frame))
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


def test_the_shared_degrees_of_freedom_belong_to_a_joint_fit_that_converged() -> None:
    spec = spec_dict()
    spec["cohort"] = {"mode": "joint", "column": "rating", "levels": ["A", "BBB"]}
    spec["terms"][1].update(scope="shared", unseen="error")
    data = columns()
    half = len(data["x"])
    frame = pd.DataFrame({name: values * 2 for name, values in data.items()})
    frame["rating"] = ["A"] * half + ["BBB"] * half
    model = fit(ModelSpec(spec), frame)
    diagnostics = model.get_diagnostics()
    assert diagnostics.shared_degrees_of_freedom is not None
    again = Diagnostics.from_json(diagnostics.to_json())
    assert again == diagnostics
    assert again.shared_degrees_of_freedom == diagnostics.shared_degrees_of_freedom

    # Every cohort publishes the one set of effects, and the curve carries
    # the shared number through its stored form.
    published = model.publish(dt.date(2026, 6, 30))
    first, second = (cohort["curve"]["effects"] for cohort in published.cohorts)
    assert first == second
    assert published.shared_degrees_of_freedom == diagnostics.shared_degrees_of_freedom
    stored = PublishedCurve.from_json(published.to_json())
    assert stored.shared_degrees_of_freedom == published.shared_degrees_of_freedom

    # A joint fit that did not converge has no shared number, and a curve
    # that claims one for it does not load.
    spec["loss"] = {"kind": "huber", "multiple": 1.0, "floor": 0.01, "burn_in": 1}
    spec["control"]["max_iterations"] = 2
    stalled = fit(ModelSpec(spec), frame)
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
    # SciPy natural cubic cardinal splines with linear tails, integrated
    # curvature by two-point Gauss quadrature and KKT solves in the
    # weighted zero-sum level subspace. The minimum is the left endpoint.
    assert free.get_diagnostics().cohorts[0]["min_curve_value"] == pytest.approx(68.85356373526952, abs=1e-9)

    # A floor the free curve clears changes nothing, to the bit.
    loose = spec_dict()
    loose["constraints"] = [floor_at("loose", 67.85356373526952)]
    unmoved = fit(ModelSpec(loose), frame)
    assert unmoved.predict(frame) == free.predict(frame)
    assert unmoved.get_diagnostics().cohorts[0]["binding_rows"] == 0

    # A floor half a unit above its lowest point is met at every grid row.
    spec = spec_dict()
    spec["constraints"] = [floor_at("loose", 67.85356373526952), floor_at("tight", 69.35356373526952)]
    held = fit(ModelSpec(spec), frame)
    diagnostics = held.get_diagnostics()
    assert held.predict(frame) == pytest.approx(
        [
            78.70046730799558,
            65.39283355940914,
            81.9015859773545,
            84.31675893892107,
            85.03524010382813,
            75.07257400799051,
            72.90725693924816,
            78.24142575947371,
            77.90631483086898,
            94.13993906055836,
            81.15401925930966,
            70.37425069315726,
            84.29870176696508,
            74.31186642730026,
            71.28835395049506,
            90.27596195842979,
            77.02209472727444,
            80.62789595573652,
            80.40200349860234,
            68.98815775719846,
            83.56070062291434,
            86.31793132919962,
            69.61213243200989,
            76.75439509019049,
            75.98341861971652,
            79.89190920614992,
            79.64483374066364,
            80.21413591794357,
            82.82053171710709,
            72.72057876458308,
            85.94468040007867,
            76.00521219766577,
            74.73054367809739,
            91.93129266775279,
            78.88180256435186,
            65.78914394183127,
            82.07749009497445,
            71.78496173427091,
            85.20897645969099,
            88.02770832628673,
            73.27387566679221,
            78.41614938849733,
            78.09951803197377,
            81.53720149043005,
            81.3308708019476,
            83.44669186076781,
            84.47268059327672,
            74.49198652400572,
            71.67814876313071,
            77.67496641129357,
            77.2423659071818,
            93.57796299771323,
            80.57996888345748,
            69.33264483790225,
            83.73508833687418,
            73.7256082839314,
            70.00951373103004,
            89.70703878157255,
            76.2459578124807,
            80.06571853459705,
        ],
        abs=1e-8,
    )
    assert [summary["comparison"]["name"] for summary in diagnostics.constraints] == ["loose", "tight"]
    for summary, declared in zip(diagnostics.constraints, spec["constraints"], strict=True):
        assert set(summary) == {"comparison", "outcome", "rows", "max_violation"}
        assert {"kind": "compare", **summary["comparison"]} == declared
        assert summary["outcome"] == {"status": "enforced"}
        assert len(summary["rows"]) == 43
        for row in summary["rows"]:
            assert set(row) == {"high_x", "low_x", "slack", "binding", "multiplier"}
            assert row["high_x"] == row["low_x"]
            assert row["slack"] >= -1e-9
            assert row["binding"] or row["multiplier"] == 0.0
    loose_rows, tight_rows = (summary["rows"] for summary in diagnostics.constraints)
    assert [row["binding"] for row in loose_rows] == [False] * 43
    assert [row["binding"] for row in tight_rows] == [True] + [False] * 42
    assert tight_rows[0]["slack"] == pytest.approx(0.0, abs=1e-9)
    assert tight_rows[0]["high_x"] == pytest.approx(0.927609489750007, abs=1e-12)
    assert diagnostics.cohorts[0]["binding_rows"] == 1
    assert diagnostics.constraints[1]["max_violation"] == pytest.approx(0, abs=1e-9)
    assert diagnostics.constraints[0]["max_violation"] == 0.0
    assert diagnostics.cohorts[0]["min_curve_value"] == pytest.approx(69.35356373526952, abs=1e-9)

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


def test_diagnostic_table_views_read_the_cohorts_and_comparisons_as_rows() -> None:
    spec, frame = by_rating()
    declared = json.loads(spec.to_json())
    declared["constraints"] = [floor_at("a_floor", 0.0, "A"), floor_at("bbb_floor", 0.0, "BBB")]
    diagnostics = fit(ModelSpec(declared), frame).get_diagnostics()

    cohorts = diagnostics.get_cohort_rows().to_pandas()
    assert cohorts["cohort"].tolist() == ["A", "BBB"]
    assert cohorts["status"].tolist() == ["converged", "no_data"]
    assert cohorts["observations"].tolist() == [len(frame), 0]
    assert cohorts["knots"].tolist()[1] == ""
    assert cohorts["weight_sum"].tolist() == [diagnostics.cohorts[0]["weight_sum"], 0.0]

    comparisons = diagnostics.get_constraint_rows().to_pandas()
    assert comparisons["name"].tolist() == ["a_floor", "bbb_floor"]
    assert comparisons["status"].tolist() == ["enforced", "skipped"]
    assert comparisons["reason"].tolist()[1] == "cohort_not_fitted"
    made = diagnostics.constraints[0]
    assert comparisons["grid_points"].tolist() == [len(made["rows"]), 0]

    grid = diagnostics.get_constraint_grid_rows().to_pandas()
    assert grid["slack"].tolist() == [row["slack"] for row in made["rows"]]
    assert set(grid["name"]) == {"a_floor"}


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


def test_unresolved_distinct_pins_fail_the_solve_without_rejecting_the_constraints() -> None:
    frame = pd.DataFrame(columns())
    spec = spec_dict()
    # A line satisfies both pins, but the solver cannot resolve their separation.
    spec["constraints"] = [pin_at("pin", 5.0, 10.0), pin_at("other_pin", 5.0 + 1e-7, 11.0)]
    diagnostics = fit(ModelSpec(spec), frame).get_diagnostics()
    assert diagnostics.cohorts[0]["outcome"] == {"status": "solve_failed", "failure": "stopped"}
    assert [summary["outcome"] for summary in diagnostics.constraints] == [
        {"status": "skipped", "reason": "cohort_not_fitted"}
    ] * 2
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
    # 191 stepped points including both ends, plus four interior knots.
    assert len(summary["rows"]) == 195
    for row in summary["rows"]:
        assert row["slack"] == pytest.approx(0.0, abs=1e-9)
        assert row["binding"]
    assert summary["max_violation"] == pytest.approx(0.0, abs=1e-12)

    # One pin is met at its point, and the rest of the curve is not measured
    # against it.
    spec["constraints"] = [pin_at("pin", 5.0, 10.0)]
    pinned = fit(ModelSpec(spec), frame)
    assert pinned.get_diagnostics().constraints[0]["max_violation"] <= 1e-9
    # Same KKT reference with only the five-year base value fixed at 10.
    assert pinned.predict(frame) == pytest.approx(
        [
            13.117341986478241,
            75.32417483448748,
            30.528760293585677,
            40.87514330117734,
            102.30787148708066,
            3.721583643506438,
            67.19782529403876,
            47.012505802749814,
            20.813597787771705,
            137.1068860312831,
            19.906327558890098,
            43.591366379360544,
            82.75930786249822,
            3.7350781628571728,
            76.576995619021,
            40.748633582807685,
            31.476124119467894,
            107.85936414808617,
            12.884852796688206,
            54.21946026360768,
            64.39470843069995,
            17.69686347585819,
            85.64867723676834,
            19.20943782899584,
            43.323614138751026,
            87.86435782747972,
            10.034910840176124,
            72.9425521688657,
            47.78464802488183,
            17.759852535123002,
            127.25725760841193,
            9.895101424171013,
            54.650781953679214,
            77.67721707615091,
            11.92698542997096,
            73.18590380530188,
            33.49970147823956,
            29.085249471840555,
            107.03335169824724,
            13.376199201528784,
            64.90027159279678,
            50.93890867763539,
            18.663110580271834,
            132.91782333069293,
            22.110443623972067,
            49.89174744319434,
            87.28853778746179,
            3.2936979446071044,
            74.40377142303284,
            35.14961551479144,
            28.78601576478743,
            121.61532249952042,
            14.187449295272994,
            51.803180009055225,
            68.59299362253515,
            7.113599213751808,
            83.5161512042151,
            30.879912420811603,
            40.514394140700304,
            92.53077562245674,
        ],
        abs=1e-8,
    )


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
    assert model.predict(frame[frame["rating"] == "BBB"]) == pytest.approx(pandas_fit(), rel=1e-12)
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
    # Independent NumPy IRLS with weighted MAD after three burn-in solves.
    assert summary["scale"] == pytest.approx(3.01907380812964, abs=1e-9)
    assert summary["threshold"] == pytest.approx(4.060654271934365, abs=1e-9)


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
    frame = pd.DataFrame({
        "rating": ["A"] * 32 + ["BBB"] * 32 + ["BB"] * 6,
        "x": [
            0.825,
            0.875,
            0.925,
            0.975,
            1.025,
            1.075,
            1.125,
            1.175,
            1.825,
            1.875,
            1.925,
            1.975,
            2.025,
            2.075,
            2.125,
            2.175,
            2.825,
            2.875,
            2.925,
            2.975,
            3.025,
            3.075,
            3.125,
            3.175,
            4.825,
            4.875,
            4.925,
            4.975,
            5.025,
            5.075,
            5.125,
            5.175,
            2.825,
            2.875,
            2.925,
            2.975,
            3.025,
            3.075,
            3.125,
            3.175,
            4.825,
            4.875,
            4.925,
            4.975,
            5.025,
            5.075,
            5.125,
            5.175,
            6.825,
            6.875,
            6.925,
            6.975,
            7.025,
            7.075,
            7.125,
            7.175,
            9.825,
            9.875,
            9.925,
            9.975,
            10.025,
            10.075,
            10.125,
            10.175,
            2.975,
            3.025,
            4.975,
            5.025,
            6.975,
            7.025,
        ],
        "y": [
            111.5450070599395,
            112.41464675743934,
            113.28915997386198,
            114.12705958909366,
            114.88960666806466,
            115.54559492097978,
            116.07521516980405,
            116.47253189616839,
            120.9772864932138,
            121.65107792431091,
            122.25455140331827,
            122.75655107033714,
            123.13750624484516,
            123.39182875878888,
            123.52861362979044,
            123.57055819478346,
            127.63005729179345,
            128.04761292644213,
            128.34583420787126,
            128.51973609471997,
            128.57901110719828,
            128.54686406051084,
            128.45720799672944,
            128.3505613396691,
            135.94824810063764,
            135.83328053477678,
            135.66603931053507,
            135.48737928498582,
            135.33936658259603,
            135.260180783815,
            135.27948830270947,
            135.41484795515115,
            127.63005729179345,
            128.04761292644213,
            128.34583420787126,
            128.51973609471997,
            128.57901110719828,
            128.54686406051084,
            128.45720799672944,
            128.3505613396691,
            135.94824810063764,
            135.83328053477678,
            135.66603931053507,
            135.48737928498582,
            135.33936658259603,
            135.260180783815,
            135.27948830270947,
            135.41484795515115,
            140.540404886756,
            140.43179338657916,
            140.42448049841545,
            140.5347118167292,
            140.76438343956409,
            141.10081326938754,
            141.5182799642033,
            141.9811429346303,
            147.3036422039177,
            147.73929299576525,
            148.17331313388752,
            148.56420384461435,
            148.87564514595107,
            149.08090027427141,
            149.16605809565675,
            149.13172034478836,
            128.51973609471997,
            128.57901110719828,
            135.48737928498582,
            135.33936658259603,
            140.5347118167292,
            140.76438343956409,
        ],
        "w": [1.0] * 70,
        "level": ["USD", "EUR"] * 35,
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
    # mgcv/R reference at knot 5, followed by each fitted level.
    probe = pd.DataFrame({"x": [5.0] * 4, "level": ["JPY", "EUR", "GBP", "USD"]})
    assert lenient.predict(probe) == pytest.approx(
        [78.692662630249686, 74.08621456263722, 86.82624366795486, 78.96249140462962], abs=1e-8
    )


def test_predict_clamps_to_the_range_the_cohort_was_fitted_on() -> None:
    data = pd.DataFrame(columns())
    model = fit(ModelSpec(spec_dict()), data)
    # SciPy natural cubic spline at the two data limits plus the USD effect.
    probe = pd.DataFrame({
        "x": [-4.072390510249993, 0.927609489750007, 10.421132998125051, 15.421132998125051],
        "level": ["USD"] * 4,
    })
    predicted = model.predict(probe)
    assert predicted == pytest.approx(
        [69.12339250964946, 69.12339250964946, 86.45115354039287, 86.45115354039287], abs=1e-9, rel=0
    )
    below, at_low, at_high, above = predicted
    assert below == at_low
    assert above == at_high


def test_kish_weights_at_float_limits() -> None:
    spec = spec_dict()
    spec["weights"]["kind"] = "effective_sample_size"
    spec["terms"] = spec["terms"][:1]
    spec["terms"][0]["knots"]["values"] = [0.0, 1.0, 2.0]
    spec["search"]["values"] = {"lambda": {"scalar": 0.0}}
    model = ModelSpec(spec)
    frame = pd.DataFrame({"x": [0.0, 1.0, 2.0], "y": [1.0, 4.0, 3.0], "w": [1e-310, 1e-310, 1e-310]})

    # Equal weights have Kish count three. With one observation per knot
    # and no curvature penalty the design is the identity. Allow 1e-13 bp
    # for floating-point operations in the basis and the linear solve.
    fitted = fit(model, frame)
    assert fitted.get_diagnostics().cohorts[0]["effective_sample_size"] == 3.0
    assert fitted.predict(frame) == pytest.approx([1.0, 4.0, 3.0], abs=1e-13, rel=0)

    # CURVE-FIT-001 and 003 give W = diag(2/3, 4/3, 2/3) and
    # K = (3/2) d d' for d = (1, -2, 1). The exact solution of
    # (W + K) theta = W y is (1.9, 3.1, 3.9). Same rounding budget.
    spec["search"]["values"]["lambda"]["scalar"] = 1.0
    unequal = frame.assign(w=[1e-310, 2e-310, 1e-310])
    smoothed = fit(ModelSpec(spec), unequal)
    assert smoothed.get_diagnostics().cohorts[0]["effective_sample_size"] == pytest.approx(
        2.6666666666666665, abs=1e-13, rel=0
    )
    assert smoothed.predict(unequal) == pytest.approx([1.9, 3.1, 3.9], abs=1e-13, rel=0)

    with pytest.raises(RuntimeError, match="weight sum"):
        fit(model, frame.assign(w=[1e308, 1e308, 1e308]))
    with pytest.raises(RuntimeError, match="fitting weight"):
        fit(model, frame.assign(w=[1e-310, 1e308, 1.0]))


def test_stepped_grid_limit_counts_points_after_merging() -> None:
    """CURVE-FIT-009 §4 counts the endpoints and off-step knots."""
    spec = spec_dict()
    floor = floor_at("floor", 0.0)
    floor["grid"]["points"]["step"] = 1.0
    spec["constraints"] = [floor]
    frame = pd.DataFrame({
        "x": [0.0, 5000.0, 9999.0],
        "y": [5.0, 5.0, 5.0],
        "w": [1.0, 1.0, 1.0],
        "level": ["USD", "USD", "USD"],
    })

    spec["terms"][0]["knots"]["values"] = [0.0, 5000.001, 9999.0]
    rows = fit(ModelSpec(spec), frame).get_diagnostics().constraints[0]["rows"]
    assert len(rows) == 10_000
    assert rows[5000]["high_x"] == 5000.001

    spec["terms"][0]["knots"]["values"] = [0.0, 5000.5, 9999.0]
    with pytest.raises(ValueError, match=r"constraint 'floor'.*more than 10000 points"):
        fit(ModelSpec(spec), frame)
