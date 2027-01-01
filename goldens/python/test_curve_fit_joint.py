"""Joint curve fits on datasets::CO2 against mgcv, MASS and LAPACK."""

from __future__ import annotations

from copy import deepcopy
from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import ModelSpec, fit

from .fixtures import load


def _table(wire: dict[str, Any]) -> pd.DataFrame:
    return pd.DataFrame({
        column["name"]: pd.Series(column["data"]["values"], dtype=column["data"]["type"]) for column in wire["columns"]
    })


@pytest.mark.parametrize(("loss", "budget"), [("squared", 1e-10), ("huber", 1e-8)])
def test_shared_spline(loss: str, budget: float) -> None:
    """Check the shared trace, local traces, Huber thresholds and all off-sample probes."""
    case, _ = load("curve_fit/joint_reference.json")["cases"]
    assert case["id"] == "shared_spline"
    inputs, reference = case["inputs"], case["expected"][loss]
    model = fit(ModelSpec(inputs[loss]), _table(inputs["data"]))
    diagnostics = model.get_diagnostics()
    assert diagnostics.shared_degrees_of_freedom == pytest.approx(reference["shared_df"], rel=0, abs=budget)
    cohorts = diagnostics.cohorts
    assert [c["cohort"] for c in cohorts] == ["Qn", "Qc", "Mn", "Mc"]
    assert all(c["outcome"] == {"status": "converged"} for c in cohorts)
    assert [c["degrees_of_freedom"] for c in cohorts] == pytest.approx(reference["df"], rel=0, abs=budget)
    if loss == "huber":
        for field in ("scale", "threshold"):
            assert [c[field] for c in cohorts] == pytest.approx(reference[field], rel=0, abs=1e-10)
    assert model.predict(_table(inputs["probe"])) == pytest.approx(reference["predictions"], rel=0, abs=budget)


def test_shared_treatment_pivot() -> None:
    """The matrix has 85 columns. One pivot governs all twelve cohorts."""
    _, case = load("curve_fit/joint_reference.json")["cases"]
    assert case["id"] == "shared_treatment"
    inputs, reference = case["inputs"], case["expected"]
    for i, accepted in enumerate((False, False, True, True, True)):
        spec = deepcopy(inputs["spec"])
        spec["search"]["values"]["ridge"]["scalar"] = inputs["ridges"][i]
        model = fit(ModelSpec(spec), _table(inputs["data"]))
        diagnostics = model.get_diagnostics()
        assert len(diagnostics.cohorts) == 12
        for cohort in diagnostics.cohorts:
            outcome = {"status": "converged"} if accepted else {"status": "unidentified", "check": "pivot"}
            assert cohort["outcome"] == outcome
            assert cohort["min_pivot"] == pytest.approx(reference["panel"][i]["pivot"], rel=0, abs=1e-13)
        if accepted:
            budget = 1e-10 if i == 4 else 2e-4
            assert diagnostics.shared_degrees_of_freedom == pytest.approx(reference["shared_df"], abs=budget, rel=0)
            for cohort in diagnostics.cohorts:
                assert cohort["degrees_of_freedom"] == pytest.approx(reference["df"], abs=budget, rel=0)
            assert model.predict(_table(inputs["probe"])) == pytest.approx(reference["predictions"], rel=0, abs=1e-10)
        else:
            assert diagnostics.shared_degrees_of_freedom is None
