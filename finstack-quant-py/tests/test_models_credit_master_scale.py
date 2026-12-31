"""PD master-scale bindings."""

from __future__ import annotations

import pytest

from finstack_quant.models.credit import pd
from tests.models.credit_snapshots import BASIS, SCALE_A, SCALE_B, SOURCE


def test_library_scales_load_and_are_ordered() -> None:
    scale = pd.MasterScale.from_json(SCALE_A)
    assert scale.n_grades == len(scale) == 8

    uppers = [g.upper_pd for g in scale.grades]
    assert uppers == sorted(uppers), "bands must be ascending in PD"
    assert uppers[-1] == pytest.approx(1.0)

    for grade in scale.grades:
        assert grade.central_pd <= grade.upper_pd

    assert pd.MasterScale.from_json(SCALE_B).n_grades > 0


def test_map_pd_notches_to_the_owning_band() -> None:
    scale = pd.MasterScale.from_json(SCALE_A)

    result = scale.map_pd(0.003, BASIS)
    assert result.grade == "BBB"
    assert result.input_pd == pytest.approx(0.003)
    assert result.central_pd == pytest.approx(0.002)
    assert scale.grades[result.grade_index].label == "BBB"

    # A PD exactly on a band's upper bound belongs to that band, not the next.
    boundary = 0.005
    assert scale.map_pd(boundary, BASIS).grade == "BBB"


def test_map_pd_rejects_non_finite() -> None:
    scale = pd.MasterScale.from_json(SCALE_A)
    for bad in (float("nan"), float("inf"), float("-inf")):
        with pytest.raises(ValueError, match="non-finite"):
            scale.map_pd(bad, BASIS)


def test_map_pd_rejects_out_of_range_probabilities() -> None:
    """A sign error or a percent/decimal mix-up (5.0 for "5%") raises."""
    scale = pd.MasterScale.from_json(SCALE_A)

    for bad in (-0.1, 1.5, 5.0):
        with pytest.raises(ValueError, match=r"outside \[0, 1\]"):
            scale.map_pd(bad, BASIS)
    # The closed unit interval itself is accepted.
    assert scale.map_pd(0.0, BASIS).grade == "AAA"
    assert scale.map_pd(1.0, BASIS).grade == "CC/C"


def test_map_pds_builds_a_grading_table() -> None:
    scale = pd.MasterScale.from_json(SCALE_A)
    table = scale.map_pds([0.0005, 0.003, 0.05], BASIS)
    assert table.column_names() == [
        "grade",
        "grade_index",
        "input_pd",
        "central_pd",
        "scale_id",
        "scale_version",
        "probability_basis",
    ]
    df = table.to_pandas()
    assert list(df["grade"]) == ["AA", "BBB", "B"]
    assert scale.map_pds([], BASIS).column_names() == [
        "grade",
        "grade_index",
        "input_pd",
        "central_pd",
        "scale_id",
        "scale_version",
        "probability_basis",
    ]


def test_master_scale_json_pickle_and_frame() -> None:
    import pickle

    scale = pd.MasterScale.from_json(SCALE_A)
    # Illustrative eight-band calibration, decimal PDs, inclusive upper limits.
    expected = [
        ("AAA", 0.0001, 0.00004),
        ("AA", 0.0005, 0.0002),
        ("A", 0.001, 0.0007),
        ("BBB", 0.005, 0.002),
        ("BB", 0.02, 0.01),
        ("B", 0.07, 0.04),
        ("CCC", 0.25, 0.12),
        ("CC/C", 1.0, 0.4),
    ]
    unpickled = pickle.loads(pickle.dumps(scale))  # noqa: S301 - trusted in-process round trip
    for restored in (unpickled, pd.MasterScale.from_json(scale.to_json())):
        assert restored.to_json() == scale.to_json()
        assert [(row.label, row.upper_pd, row.central_pd) for row in restored.grades] == expected
    frame = scale.to_pandas()
    assert list(frame.columns) == ["label", "upper_pd", "central_pd"]
    assert len(frame) == scale.n_grades
    grade = scale.grades[0]
    assert pd.MasterScaleGrade.from_json(grade.to_json()) == grade
    assert repr(grade).startswith("MasterScaleGrade(")
    assert 'label="AAA"' in repr(grade)


def test_custom_scale_round_trips() -> None:
    grades = [
        pd.MasterScaleGrade("GOOD", 0.01, 0.005),
        pd.MasterScaleGrade("BAD", 1.0, 0.30),
    ]
    scale = pd.MasterScale(SOURCE, BASIS, grades)
    with pytest.raises(ValueError, match="basis"):
        scale.map_pd(0.002, "different")
    assert scale.n_grades == 2
    assert scale.map_pd(0.002, BASIS).grade == "GOOD"
    assert scale.map_pd(0.5, BASIS).grade == "BAD"
