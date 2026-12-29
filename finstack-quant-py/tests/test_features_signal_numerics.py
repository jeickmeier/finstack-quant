"""Public signal operations against fixed analytical portfolios and robust scores."""

import json
from pathlib import Path

import pytest

from finstack_quant import features

_DATA = Path(__file__).resolve().parents[2] / "finstack-quant/features/tests/data/signal_numerics.json"
_CASES = json.loads(_DATA.read_text())["cases"]


@pytest.mark.parametrize("case", _CASES, ids=[case["id"] for case in _CASES])
def test_signal_numerics(case: dict) -> None:
    values, op = case["x"], case["op"]
    keys = case.get("keys", ["t"] * len(values))

    def calculate() -> list[float | None]:
        if op == "risk_scaled_weights":
            return features.risk_scaled_weights(values, keys, case["vol"])
        if op == "hampel_filter":
            return features.transform_timeseries(values, keys, ["1", "2", "3", "4"][: len(values)], op, case["params"])
        return features.transform_cross_sectional(values, keys, op, case.get("params"))

    if "error" in case:
        assert case["error"] == "validation"
        with pytest.raises(ValueError, match=r"negative|infeasible"):
            calculate()
        return
    actual = calculate()
    for observed, expected in zip(actual, case["y"], strict=True):
        if op == "robust_zscore" and expected not in (None, 0):
            assert observed == pytest.approx(expected, rel=2e-15, abs=0)
        else:
            assert observed == expected


def test_unresolved_center_exceeds_precision_budget() -> None:
    # The first 1,466 odd reciprocals have a 65,555-bit reduced denominator.
    vol = [4_503_599_627_370_495.0 - 2 * i for i in range(1467)]
    with pytest.raises(ValueError, match="exact centering exceeds precision budget"):
        features.risk_scaled_weights([1.0] * 1467, ["t"] * 1467, vol)
