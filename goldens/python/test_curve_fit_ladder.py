"""CURVE-FIT-009 comparisons with the R programs in ladder_reference.R."""

import pandas as pd
import pytest

from finstack_quant.curve_fit import ModelSpec, fit

from .fixtures import load


def test_stepped_ladder_and_dense_equalities_match_r() -> None:
    """Check all ozone predictions, merged points, slacks, bindings and violations."""
    cases = load("curve_fit/ladder_reference.json")["cases"]
    assert [case["id"] for case in cases] == ["union", "overlap"]
    for case in cases:
        inputs, expected = case["inputs"], case["expected"]
        frame = pd.DataFrame({col["name"]: col["data"]["values"] for col in inputs["data"]["columns"]})
        model = fit(ModelSpec(inputs["spec"]), frame)
        diag = model.get_diagnostics()
        assert len(diag.cohorts) == 5
        for cohort in diag.cohorts:
            assert cohort["outcome"] == {"status": "converged"}
            assert cohort["binding_rows"] == expected["binding_rows"]
        assert len(expected["predictions"]) == 116
        assert model.predict(frame) == pytest.approx(expected["predictions"], abs=1e-7, rel=0)
        if case["id"] == "union":
            premium = expected["constraints"][4]["multiplier"]
            assert diag.constraints[4]["rows"][0]["multiplier"] == pytest.approx(premium, abs=1e-6, rel=0)
        for actual, target in zip(diag.constraints, expected["constraints"], strict=True):
            assert actual["outcome"] == {"status": "enforced"}
            assert actual["max_violation"] == pytest.approx(target["max_violation"], abs=1e-7, rel=0)
            rows = actual["rows"]
            for position in ("high_x", "low_x"):
                assert [row[position] for row in rows] == pytest.approx(target["x"], abs=1e-12, rel=0)
            assert [row["slack"] for row in rows] == pytest.approx(target["slack"], abs=1e-7, rel=0)
            assert [row["binding"] for row in rows] == target["binding"]
