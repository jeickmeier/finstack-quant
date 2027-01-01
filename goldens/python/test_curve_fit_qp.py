"""Public constrained fits against SciPy, OSQP and LAPACK. See qp_reference.py."""

from __future__ import annotations

from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import ModelSpec, fit

from .fixtures import load


@pytest.mark.parametrize("case", load("curve_fit/qp_reference.json")["cases"], ids=lambda case: case["id"])
def test_curve_fit_qp(case: dict[str, Any]) -> None:
    inputs, expected = case["inputs"], case["expected"]
    spec = ModelSpec(inputs["spec"])
    frame = pd.DataFrame({key: inputs[key] for key in ("x", "y", "w")}, dtype=float)
    if case["id"] in ("infeasible_floor", "infeasible_reverse"):
        assert expected["status"] == "primal infeasible"
        with pytest.raises(ValueError, match="cannot all hold") as exc:
            fit(spec, frame)
        assert f"constraint '{expected['constraint']}'" in str(exc.value)
        assert expected["point"] in str(exc.value)
        return

    model = fit(spec, frame)
    diagnostics = model.get_diagnostics()
    [summary] = diagnostics.cohorts
    assert summary["outcome"] == {"status": "converged"}
    assert expected["tolerance"]["type"] == "abs"
    actual = model.predict(pd.DataFrame({"x": inputs["probe"]}, dtype=float))
    assert actual == pytest.approx(expected["values"], rel=0, abs=expected["tolerance"]["value"])
    [constraint] = diagnostics.constraints
    assert [row["binding"] for row in constraint["rows"]] == expected["binding"]
    if case["id"] == "near_pivot":
        assert summary["min_pivot"] == pytest.approx(expected["min_pivot"], rel=0, abs=4e-15)
