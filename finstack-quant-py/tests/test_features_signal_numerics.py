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
