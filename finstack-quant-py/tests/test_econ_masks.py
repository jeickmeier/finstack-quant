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


def test_cross_domain_masked_arrays_and_boolean_rejection() -> None:
    import datetime as dt

    import pandas as pd

    from finstack_quant import analytics, core, features

    # Dense calls must reject active masks regardless of the masked backing value.
    for x in (0.05, 0.99):
        masked_float = np.ma.array([0.01, 0.02, 0.04, x], mask=[False, False, False, True])
        with pytest.raises(ValueError, match="masked"):
            core.math.stats.mean(masked_float)
        with pytest.raises(ValueError, match="masked"):
            analytics.sharpe(masked_float, 0.0, 252.0)
        with pytest.raises(ValueError, match="masked"):
            analytics.constrained_least_squares(masked_float, 1, [0.01, 0.02, 0.04, 0.05], [0.25] * 4)

    # Noncontiguous sliced integer/float views and all-false masks.
    base_int = np.ma.array([10, 99, 20, 99, 30, 99], mask=[False, True, False, False, False, True])
    sliced_unmasked = base_int[::2]
    assert core.math.stats.mean(sliced_unmasked) == pytest.approx(20.0)
    assert core.math.stats.mean(np.ma.array([1.0, 2.0, 3.0], mask=False)) == pytest.approx(2.0)

    # Nullable Features map masked cells to None without reading the backing value.
    time_key = ["2025-01-01"] * 4
    ranked_05 = features.transform_cross_sectional(
        np.ma.array([0.01, 0.02, 0.04, 0.05], mask=[False, False, False, True]),
        time_key,
        "rank",
    )
    ranked_99 = features.transform_cross_sectional(
        np.ma.array([0.01, 0.02, 0.04, 0.99], mask=[False, False, False, True]),
        time_key,
        "rank",
    )
    assert ranked_05 == [0.0, 0.5, 1.0, None]
    assert ranked_99 == [0.0, 0.5, 1.0, None]

    # Noncontiguous masked view & integer masked array in Features.
    sliced_masked = np.ma.array([0, 10, 0, 20, 0, 999], mask=[False, False, False, False, False, True])[1::2]
    assert features.transform_cross_sectional(sliced_masked, ["t"] * 3, "rank") == [0.0, 1.0, None]

    # Single-use iterator and nested masked exposures in Features.
    exposures_05 = [np.ma.array([1.0, 2.0, 3.0, 0.05], mask=[False, False, False, True])]
    exposures_99 = [np.ma.array([1.0, 2.0, 3.0, 0.99], mask=[False, False, False, True])]
    res_05 = features.neutralize(iter([0.01, 0.02, 0.04, 0.05]), time_key, exposures_05)
    res_99 = features.neutralize([0.01, 0.02, 0.04, 0.05], time_key, exposures_99)
    assert res_05[:3] == pytest.approx(res_99[:3])
    assert res_05[3] is None
    assert res_99[3] is None

    # Analytics rejects booleans as financial parameters while retaining genuine bool switches.
    with pytest.raises(TypeError, match="bool"):
        analytics.constrained_least_squares([1.0, 2.0], True, [0.01, 0.02], [0.5, 0.5])  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="bool"):
        analytics.constrained_least_squares([True, False], 1, [0.01, 0.02], [0.5, 0.5])  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="bool"):
        analytics.sharpe([0.01, 0.02], False, 12.0)  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="bool"):
        analytics.sharpe([0.01, 0.02], 0.0, True)  # type: ignore[arg-type]

    df = pd.DataFrame(
        {"A": [100.0, 101.0, 102.0]},
        index=[dt.date(2025, 1, 1), dt.date(2025, 1, 2), dt.date(2025, 1, 3)],
    )
    perf = analytics.Performance(df, frequency="daily")
    assert len(perf.mean_return(True)) == 1
    assert len(perf.volatility(False)) == 1
    with pytest.raises(TypeError, match="bool"):
        perf.sharpe(False)  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="bool"):
        perf.rolling_volatility(0, True)  # type: ignore[arg-type]
