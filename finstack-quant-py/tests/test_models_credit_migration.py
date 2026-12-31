"""Runtime coverage for ``finstack_quant.models.credit.migration`` bindings."""

from collections.abc import Callable
from typing import Any

import numpy as np
import pandas as pd
import polars as pl
import pyarrow as pa
import pytest

from finstack_quant.models.credit import migration


def test_project_two_state_generator() -> None:
    scale = migration.RatingScale.custom(["AAA", "D"], "D")
    gen = migration.GeneratorMatrix(scale, [-0.01, 0.01, 0.0, 0.0])

    projected = migration.project(gen, 5.0)

    assert projected.horizon == pytest.approx(5.0)
    assert projected.probability("AAA", "D") == pytest.approx(0.04877057549928599, rel=1e-4)
    assert projected.probability("D", "D") == pytest.approx(1.0)
    assert projected.default_probabilities() is not None


def test_scale_and_matrix_validation_errors() -> None:
    with pytest.raises(Exception, match=r"Insufficient|states|State"):
        migration.RatingScale.custom(["AAA"], None)

    scale = migration.RatingScale.custom(["AAA", "D"], "D")
    with pytest.raises(ValueError, match="data must contain 2 x 2 values"):
        migration.TransitionMatrix(scale, [1.0, 0.0, 0.0], 1.0)


def test_seeded_simulation_is_deterministic() -> None:
    scale = migration.RatingScale.custom(["AAA", "D"], "D")
    gen = migration.GeneratorMatrix(scale, [-0.25, 0.25, 0.0, 0.0])
    sim = migration.MigrationSimulator(gen, 3.0)

    paths_a = sim.simulate(0, 8, 42, 0, 10000)
    paths_b = sim.simulate(0, 8, 42, 0, 10000)

    assert [p.transitions() for p in paths_a] == [p.transitions() for p in paths_b]
    assert all(p.label_at(0.0) == "AAA" for p in paths_a)
    assert all(p.horizon == pytest.approx(3.0) for p in paths_a)
    assert isinstance(paths_a, migration.RatingPaths)
    assert len(paths_a) == 8
    assert paths_a[-1].scale == scale
    frame = paths_a.to_pandas()
    assert list(frame.columns) == ["path", "time", "state", "label"]
    assert frame["path"].nunique() == 8
    assert set(frame["label"]) <= {"AAA", "D"}
    assert migration.RatingPaths.from_json(paths_a.to_json()).to_pandas().equals(frame)


def test_simulated_transition_matrix_shape() -> None:
    scale = migration.RatingScale.custom(["AAA", "D"], "D")
    gen = migration.GeneratorMatrix(scale, [-0.05, 0.05, 0.0, 0.0])
    sim = migration.MigrationSimulator(gen, 1.0)

    matrix = sim.simulated_transition_matrix(20, 7, 0, 10000)

    assert matrix.n_states == 2
    assert len(matrix.to_rows()) == 2
    assert all(len(row) == 2 for row in matrix.to_rows())


def test_matrices_accept_nested_rows_and_export_labelled_frames() -> None:
    import pickle

    scale = migration.RatingScale.custom(["A", "D"], "D")
    nested = migration.TransitionMatrix(scale, [[0.9, 0.1], [0.0, 1.0]], 1.0)
    flat = migration.TransitionMatrix(scale, [0.9, 0.1, 0.0, 1.0], 1.0)
    assert nested.to_rows() == flat.to_rows()
    assert nested.probability_by_index(0, 1) == pytest.approx(0.1)
    assert nested.probability(from_="A", to="D") == pytest.approx(0.1)
    assert nested.scale == scale

    frame = nested.to_pandas()
    assert list(frame.index) == ["A", "D"] == list(frame.columns)
    assert frame.loc["A", "D"] == pytest.approx(0.1)
    rebuilt = migration.TransitionMatrix.from_dataframe(frame, 1.0, scale)
    assert rebuilt.to_rows() == nested.to_rows()

    two_year = nested.compose(nested)
    assert two_year.horizon == pytest.approx(2.0)
    assert two_year.probability("A", "A") == pytest.approx(0.81)

    assert migration.TransitionMatrix.from_json(nested.to_json()).to_rows() == nested.to_rows()
    assert pickle.loads(pickle.dumps(nested)).to_rows() == nested.to_rows()  # noqa: S301 - trusted in-process round trip

    gen = migration.GeneratorMatrix(scale, [[-0.1, 0.1], [0.0, 0.0]])
    assert gen.intensity(from_="A", to="D") == pytest.approx(0.1)
    assert gen.scale == scale
    assert list(gen.to_pandas().columns) == ["A", "D"]
    assert pickle.loads(pickle.dumps(gen)).to_rows() == gen.to_rows()  # noqa: S301 - trusted in-process round trip
    tol = migration.GeneratorMatrix.from_transition_matrix(nested, "strict_principal", 1e-6, 1e-6)
    assert tol.residual is not None
    assert tol.residual <= 1e-6
    assert tol.mode == "strict_principal"
    assert tol.max_correction == 1e-6
    assert tol.max_residual == 1e-6
    assert migration.GeneratorMatrix.from_json(tol.to_json()).mode is None

    sim = migration.MigrationSimulator(gen, 2.0)
    assert sim.generator.to_rows() == gen.to_rows()
    assert migration.MigrationSimulator.from_json(sim.to_json()).horizon == pytest.approx(2.0)


def test_rating_scale_helpers_and_round_trip() -> None:
    scale = migration.RatingScale.custom(["A", "B", "D"], "B")
    assert scale.n_states == 3 == len(scale)
    assert scale.label_of(1) == "B"
    assert scale.label_of(9) is None
    assert scale.index_of_required("B") == 1
    with pytest.raises(KeyError):
        scale.index_of_required("Z")
    assert migration.RatingScale.from_json(scale.to_json()) == scale
    assert scale.default_state() == 1
    no_default = migration.RatingScale.custom(["A", "D"], None)
    assert no_default.default_state() is None
    assert migration.RatingScale.from_json(no_default.to_json()).default_state() is None
    with pytest.raises(ValueError, match="default_label"):
        migration.RatingScale.from_json('{"labels":["A","D"]}')


def test_simulation_validation_maps_to_python_errors() -> None:
    scale = migration.RatingScale.custom(["AAA", "D"], "D")
    gen = migration.GeneratorMatrix(scale, [-0.05, 0.05, 0.0, 0.0])
    sim = migration.MigrationSimulator(gen, 1.0)

    with pytest.raises(Exception, match=r"state index|out of range"):
        sim.simulate(2, 1, 7, 0, 10000)
    with pytest.raises(Exception, match="positive"):
        sim.simulated_transition_matrix(0, 7, 0, 10000)


def test_labeled_transition_matrix_validates_label_order_in_rust() -> None:
    labels = ["A", "B", "D"]
    rows = [[0.90, 0.08, 0.02], [0.10, 0.80, 0.10], [0.0, 0.0, 1.0]]
    scale = migration.RatingScale.custom(labels, "D")
    explicit = migration.TransitionMatrix.from_labeled(labels, labels, rows, 1.0, scale)
    assert explicit.to_rows() == rows
    assert explicit.probability("A", "B") == 0.08
    assert explicit.scale.labels() == labels
    assert explicit.scale.default_state() == 2
    permuted = ["B", "A", "D"]
    with pytest.raises(ValueError, match="scale mismatch"):
        migration.TransitionMatrix.from_labeled(labels, permuted, rows, 1.0, scale)
    with pytest.raises(ValueError, match="scale mismatch"):
        migration.TransitionMatrix.from_labeled(permuted, permuted, rows, 1.0, scale)
    with pytest.raises(ValueError, match="scale mismatch"):
        migration.TransitionMatrix.from_labeled(["A", "D"], ["A", "D"], [[0.9, 0.1], [0, 1]], 1.0, scale)
    duplicate = ["A", "A", "D"]
    with pytest.raises(ValueError, match="scale mismatch"):
        migration.TransitionMatrix.from_labeled(duplicate, duplicate, rows, 1.0, scale)


LABELS = ["BBB", "B", "D"]
# Row- and column-ordered as LABELS. P(BBB defaults) = 0.0018, P(B defaults) = 0.04.
TRANSITION = [[0.9482, 0.05, 0.0018], [0.06, 0.90, 0.04], [0.0, 0.0, 1.0]]
# Exact negative compensated sum of the represented off-diagonal intensities.
GENERATOR = [[-0.060000000000000005, 0.05, 0.01], [0.04, -0.10, 0.06], [0.0, 0.0, 0.0]]
# Alphabetical order, the order ``DataFrame.pivot`` returns.
ALPHABETICAL = ["B", "BBB", "D"]


def _pandas(values: list[list[float]], order: list[str]) -> pd.DataFrame:
    return pd.DataFrame(values, index=LABELS, columns=LABELS).loc[order, order]


def _pandas_columns_only(values: list[list[float]], order: list[str]) -> pd.DataFrame:
    return _pandas(values, order).reset_index(drop=True)


def _pandas_rows_only(values: list[list[float]], order: list[str]) -> pd.DataFrame:
    return _pandas(values, order).set_axis(range(len(order)), axis=1)


def _polars(values: list[list[float]], order: list[str]) -> pl.DataFrame:
    return pl.DataFrame(_pandas_columns_only(values, order).to_dict("list"))


def _arrow(values: list[list[float]], order: list[str]) -> pa.Table:
    return pa.table(_pandas_columns_only(values, order).to_dict("list"))


@pytest.mark.parametrize("frame", [_pandas, _pandas_columns_only, _pandas_rows_only, _polars, _arrow])
def test_matrix_constructors_check_the_labels_of_a_frame(frame: Callable[..., Any]) -> None:
    scale = migration.RatingScale.custom(LABELS, "D")
    constructors = [
        (TRANSITION, lambda data: migration.TransitionMatrix(scale, data, 1.0)),
        (TRANSITION, lambda data: migration.TransitionMatrix.from_labeled(LABELS, LABELS, data, 1.0, scale)),
        (GENERATOR, lambda data: migration.GeneratorMatrix(scale, data)),
    ]
    for values, build in constructors:
        assert build(frame(values, LABELS)).to_rows() == build(values).to_rows()
        with pytest.raises(ValueError, match=r"data (rows|columns) are labelled .*B.*BBB.*D.* but"):
            build(frame(values, ALPHABETICAL))


@pytest.mark.parametrize(
    "frame",
    [
        pd.DataFrame(TRANSITION),
        pl.DataFrame(np.array(TRANSITION)),
        pa.table(np.array(TRANSITION).T.tolist(), names=["0", "1", "2"]),
    ],
)
def test_a_frame_without_labels_is_read_by_position(frame: object) -> None:
    scale = migration.RatingScale.custom(LABELS, "D")
    assert migration.TransitionMatrix(scale, frame, 1.0).to_rows() == TRANSITION


def test_default_positions_do_not_hide_a_reordered_numeric_scale() -> None:
    scale = migration.RatingScale.custom(["1", "0"], "0")
    ordered = pd.DataFrame([[0.9, 0.1], [0.0, 1.0]], index=[1, 0], columns=[1, 0])
    assert migration.TransitionMatrix(scale, ordered, 1.0).probability("1", "0") == 0.1
    with pytest.raises(ValueError, match="data rows are labelled"):
        migration.TransitionMatrix(scale, ordered.sort_index().sort_index(axis=1), 1.0)


def test_dataframe_transition_matrix_cannot_relabel_an_explicit_scale() -> None:

    labels = ["A", "B", "D"]
    permuted = ["B", "A", "D"]
    rows = [[0.90, 0.08, 0.02], [0.10, 0.80, 0.10], [0.0, 0.0, 1.0]]
    frame = pd.DataFrame(rows, index=permuted, columns=permuted)
    scale = migration.RatingScale.custom(labels, "D")
    with pytest.raises(ValueError, match="scale mismatch"):
        migration.TransitionMatrix.from_dataframe(frame, 1.0, scale)
    explicit = migration.TransitionMatrix.from_dataframe(frame, 1.0, migration.RatingScale.custom(permuted, "D"))
    assert explicit.scale.labels() == permuted
    assert explicit.to_rows() == rows
    assert explicit.probability("B", "A") == 0.08
    frame.columns = labels
    with pytest.raises(ValueError, match="scale mismatch"):
        migration.TransitionMatrix.from_dataframe(frame, 1.0, scale)
