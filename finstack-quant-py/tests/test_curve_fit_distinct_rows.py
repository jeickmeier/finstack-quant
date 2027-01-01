"""Small but distinct curve-fit comparisons. See Rust distinct_rows.rs for the hand derivation."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import ModelSpec, fit

INPUTS = Path(__file__).resolve().parents[2] / "finstack-quant/curve_fit/tests/data/distinct_rows.json"


def _table(data: dict[str, Any]) -> pd.DataFrame:
    return pd.DataFrame({column["name"]: column["data"]["values"] for column in data["columns"]})


@pytest.mark.parametrize(
    ("index", "feasibility", "slack"),
    [
        (0, 1e-9, 4.094947017729282e-9),
        (1, 1e-9, 4.094947017729282e-9),
        (2, 1e-9, 4.094947017729282e-9),
        (3, 1e-13, 2.440892098500626e-12),
    ],
)
def test_distinct_points_and_mixes_hold_their_gaps(index: int, feasibility: float, slack: float) -> None:
    inputs = json.loads(INPUTS.read_text(encoding="utf-8"))
    spec = inputs["spec"]
    spec["constraints"] = [inputs["comparisons"][index]]
    spec["control"]["feasibility_tolerance"] = feasibility
    model = fit(ModelSpec(spec), _table(inputs["data"]))
    [constraint] = model.get_diagnostics().constraints
    [row] = constraint["rows"]
    assert row["binding"] is False
    assert row["multiplier"] == 0.0
    assert row["slack"] == pytest.approx(slack, abs=1e-19, rel=0)
    assert model.predict(_table(inputs["probe"])) == pytest.approx([5000.0, 35000.0], abs=1e-9, rel=0)
