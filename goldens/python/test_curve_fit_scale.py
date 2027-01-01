"""Kish smoothing and Huber fits against SciPy, statsmodels and R."""

from __future__ import annotations

from typing import Any

import pandas as pd
import pytest

from finstack_quant.curve_fit import ModelSpec, fit

from .fixtures import load


def _check(actual: float, expected: dict[str, Any]) -> None:
    assert expected["tolerance"]["type"] == "abs"
    assert actual == pytest.approx(expected["value"], rel=0, abs=expected["tolerance"]["value"])


def test_kish_smoothing_and_huber_scales() -> None:
    """Compare all fitted tenors and scales after zero, one and five updates."""
    cases = load("curve_fit/robust_scale.json")["cases"]
    assert [case["id"] for case in cases] == ["kish_smoothing", "lower_mad_0", "lower_mad_1", "lower_mad_5"]
    for case in cases:
        inputs, expected = case["inputs"], case["expected"]
        data = pd.DataFrame({column["name"]: column["data"]["values"] for column in inputs["data"]["columns"]})
        model = fit(ModelSpec(inputs["spec"]), data)
        [summary] = model.get_diagnostics().cohorts
        assert summary["outcome"] == {"status": "converged"}
        assert summary["weight_sum"] == expected["weight_sum"]
        _check(summary["effective_sample_size"], expected["effective_sample_size"])
        for key in ("scale", "threshold"):
            if case["id"] == "kish_smoothing":
                assert summary[key] is expected[key] is None
            else:
                _check(summary[key], expected[key])
        assert len(expected["predictions"]) == 12
        for prediction, target in zip(model.predict(data), expected["predictions"], strict=True):
            _check(prediction, target)
