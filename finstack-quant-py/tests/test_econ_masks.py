"""Nested Econ inputs must preserve the distinction between a mask and explicit missing data."""

from __future__ import annotations

import json
from typing import Any

import numpy as np
import pytest

from finstack_quant import econ


def _example(name: str) -> Any:
    return json.loads(econ.schema.get(f"{name}_spec.schema.json"))["examples"][0]


def test_masked_measurement_requires_explicit_missing_value(monkeypatch: pytest.MonkeyPatch) -> None:
    spec = _example("dynamic_regression")
    spec["y"] = np.ma.array([1.0, 4.0, 2.0], mask=[False, True, False])

    def forbid_conversion(_array: object) -> None:
        pytest.fail("active mask reached tolist()")

    monkeypatch.setattr(np.ma.MaskedArray, "tolist", forbid_conversion)
    with pytest.raises(ValueError, match="masked"):
        econ.dynamic_regression(spec)
    spec["y"] = [1.0, None, 2.0]
    assert econ.dynamic_regression(spec)["predicted"] == pytest.approx([0.0, 1.0, 1.5])


def test_nested_signal_vector_rejects_active_mask() -> None:
    spec = _example("evaluate_signals")
    expected = econ.evaluate_signals(spec)
    row = spec["signals"][0]
    row["values"] = np.ma.array(row["values"], mask=False)
    assert econ.evaluate_signals(spec) == expected
    row["values"].mask = True
    with pytest.raises(ValueError, match="masked"):
        econ.evaluate_signals(spec)


def test_penalized_imputation_never_treats_masks_as_nulls() -> None:
    spec = _example("penalized")
    spec["impute"] = True
    expected = econ.penalized(spec)
    matrix = np.ma.array(spec["x"], mask=False)
    for rows in (matrix, list(matrix)):
        spec["x"] = rows
        assert econ.penalized(spec) == expected
    matrix[0, 0] = np.ma.masked
    for rows in (matrix, list(matrix)):
        spec["x"] = rows
        with pytest.raises(ValueError, match="masked"):
            econ.penalized(spec)
    spec["x"] = matrix.tolist()
    assert econ.penalized(spec)["model"]["imputation"] == pytest.approx([1 / 7])


def test_saved_model_rejects_masked_coefficients() -> None:
    spec = _example("predict_penalized")
    model = spec["model"]
    model["coefficients"] = np.ma.array(model["coefficients"], mask=True)
    with pytest.raises(ValueError, match="masked"):
        econ.predict_penalized(spec)


@pytest.mark.parametrize("values", [[[1], [2], [3]], ["a", "b", "c"], [1, 2, np.inf]])
def test_unmasked_arrays_still_require_numeric_finite_vector(values: list[object]) -> None:
    spec = _example("dynamic_regression")
    spec["x"] = np.ma.array(values, mask=False)
    with pytest.raises(ValueError, match=r"invalid type|non-finite"):
        econ.dynamic_regression(spec)
