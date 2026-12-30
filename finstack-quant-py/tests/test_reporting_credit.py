"""Verify labels and presentation of Econ forecasts using published scenario inputs."""

import json

import numpy as np

from finstack_quant import econ
from finstack_quant.reporting import credit


def test_borrower_projection_preserves_hazards_and_cumulative_default() -> None:
    # The two logit rows in the published scenario have 1:9 and 1:4 default odds.
    spec = json.loads(econ.schema.get("predict_survival_spec.schema.json"))["examples"][0]
    path = credit.survival_path(econ.predict_survival(spec))
    assert path.index.name == "horizon"
    assert path.index.tolist() == [1, 2]
    assert path["population"].tolist() == ["borrower", "borrower"]
    assert path["as_of"].tolist() == [10, 10]
    assert path["scenario"].tolist() == ["downside", "downside"]
    assert path["facility"].isna().all()
    np.testing.assert_allclose(
        path[["hazard_default", "incidence_default", "survival"]],
        [[0.1, 0.1, 0.9], [0.2, 0.28, 0.72]],
        atol=1e-10,
        rtol=0,
    )


def test_facility_projection_preserves_cause_order_and_closed_loan() -> None:
    # Independent absorbing-state benchmark in econ/src/survival/facility.rs.
    spec = json.loads(econ.schema.get("facility_path_spec.schema.json"))["examples"][0]
    path = credit.survival_path(econ.facility_path(spec))
    assert path.loc[1, ["population", "issuer", "facility"]].tolist() == ["facility", "Juniper", "loan-1"]
    assert path.index.tolist() == [1, 2, 3]
    hazards = path.filter(like="hazard_")
    assert hazards.columns.tolist() == ["hazard_default", "hazard_maturity", "hazard_refinancing", "hazard_prepayment"]
    np.testing.assert_allclose(
        hazards,
        [[0.1, 0.0, 0.225, 0.135], [0.2, 0.8, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]],
        atol=1e-14,
        rtol=0,
    )
    np.testing.assert_allclose(
        path[["incidence_default", "incidence_maturity", "incidence_refinancing", "incidence_prepayment", "survival"]],
        [[0.1, 0.0, 0.225, 0.135, 0.54], [0.208, 0.432, 0.225, 0.135, 0.0], [0.208, 0.432, 0.225, 0.135, 0.0]],
        atol=1e-14,
        rtol=0,
    )


def test_grade_projection_labels_both_axes_and_the_absorbing_state() -> None:
    # Scenario has 75% survivor retention per quarter and 10%, 20% default hazards.
    spec = json.loads(econ.schema.get("predict_migration_spec.schema.json"))["examples"][0]
    grades = credit.grade_transitions(econ.predict_migration(spec))
    assert grades.attrs == {"as_of": 5, "scenario": "base"}
    assert grades.index.names == ["horizon", "start"]
    assert grades.columns.name == "end"
    assert grades.columns.tolist() == ["A", "B", "default"]
    assert grades.loc[1].index.tolist() == ["A", "B", "default"]
    assert grades.loc[2, "default"].tolist() == [0.0, 0.0, 1.0]
    np.testing.assert_allclose(
        grades.xs("B", level="start"),
        [[0.225, 0.675, 0.1], [0.27, 0.45, 0.28]],
        atol=1e-10,
        rtol=0,
    )
