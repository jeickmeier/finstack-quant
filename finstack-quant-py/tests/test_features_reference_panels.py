"""Multi-column feature functions against the fixed references shared with Rust and WASM."""

import json
from pathlib import Path

import pytest

from finstack_quant import features

_DATA = Path(__file__).resolve().parents[2] / "finstack-quant/features/tests/data/reference_panels.json"
_REFERENCE = json.loads(_DATA.read_text())
_CASES = _REFERENCE["cases"]


def _run(case: dict) -> list[float | None]:
    params = case.get("params")
    if case["function"] == "combine_columns":
        return features.combine_columns(columns=case["columns"], params=params)
    raise AssertionError(f"no runner for {case['function']}")


@pytest.mark.parametrize("case", _CASES, ids=[f"{case['function']}-{case['id']}" for case in _CASES])
def test_reference_panels(case: dict) -> None:
    if "error" in case:
        assert case["error"] == "validation"
        with pytest.raises(ValueError):  # noqa: PT011
            _run(case)
        return
    tolerance = _REFERENCE["tolerance"][case["function"]]
    actual = _run(case)
    assert [value is None for value in actual] == [value is None for value in case["y"]]
    for observed, expected in zip(actual, case["y"], strict=True):
        if expected is not None:
            assert abs(observed - expected) <= tolerance * max(1.0, abs(expected))
