"""Independent feature estimates, unavailable cells and row-specific failures."""

import json
from pathlib import Path

import pytest

from finstack_quant import features

_DATA = Path(__file__).resolve().parents[2] / "finstack-quant/features/tests/data"
_CASES = [
    case
    for name in ("estimator_contract.json", "ewma_contract.json")
    for case in json.loads((_DATA / name).read_text())["cases"]
]


@pytest.mark.parametrize("case", _CASES, ids=[case["id"] for case in _CASES])
def test_estimator_contract(case: dict) -> None:
    x, op, params = case["x"], case["op"], case.get("params")
    keys = case.get("keys", ["a"] * len(x))
    order = case.get("order", ["t"] * len(x))

    def calculate() -> list[float | None]:
        if op == "risk_scaled_weights":
            return features.risk_scaled_weights(x, keys, case["vol"])
        if op == "neutralize":
            return features.neutralize(x, keys, case["exposures"], params)
        if "other" in case:
            return features.transform_timeseries_pairwise(x, case["other"], keys, order, op, params)
        if case.get("cross"):
            return features.transform_cross_sectional(x, keys, op, params)
        return features.transform_timeseries(x, keys, order, op, params)

    if "error" in case:
        with pytest.raises(ValueError, match=case["error"]):
            calculate()
        return
    for actual, expected in zip(calculate(), case["y"], strict=True):
        if expected is None:
            assert actual is None
        else:
            assert actual == pytest.approx(expected, rel=case.get("rtol", 0), abs=0)
