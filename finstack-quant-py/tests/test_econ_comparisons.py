"""Replay the offline R location, scale and association cases through Python."""

from __future__ import annotations

import json
from pathlib import Path
from typing import TYPE_CHECKING, TypedDict

import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from finstack_quant._wire.econ import ComparisonSpec


class _Case(TypedDict):
    spec: ComparisonSpec
    law: str
    statistic: float
    p_value: float
    df: float | None
    denominator_df: float | None
    ties: list[list[int]]
    excluded: int
    continuity_correction: bool
    interval: list[float] | None


_SUITE = Path(__file__).resolve().parents[2] / "finstack-quant/econ/tests/golden/comparisons.json"
_CASES: list[_Case] = json.loads(_SUITE.read_text(encoding="utf-8"))["cases"]


@pytest.mark.parametrize("case", _CASES, ids=[case["spec"]["method"] for case in _CASES])
def test_comparisons_match_r(case: _Case) -> None:
    """Check each numerical result, reference law, exclusions and tie handling."""
    fit = econ.compare_groups(case["spec"])
    assert fit["method"] == case["spec"]["method"]
    assert fit["law"] == case["law"]
    assert fit["ties"] == case["ties"]
    assert fit["excluded"] == case["excluded"]
    assert fit["continuity_correction"] is case["continuity_correction"]
    assert fit["statistic"] == pytest.approx(case["statistic"], abs=2e-12, rel=0)
    assert fit["p_value"] == pytest.approx(case["p_value"], abs=2e-12, rel=0)
    for actual, expected in [(fit["df"], case["df"]), (fit["denominator_df"], case["denominator_df"])]:
        if expected is None:
            assert actual is None
        else:
            assert actual == pytest.approx(expected, abs=2e-12, rel=0)
    if case["interval"] is not None:
        assert fit["interval"] == pytest.approx(case["interval"], abs=2e-12, rel=0)


def test_comparisons_reject_incomplete_pairs_and_all_tied_ranks() -> None:
    """Require typed validation failures for undefined tests."""
    with pytest.raises(ValueError, match="dimensions"):
        econ.compare_groups({"method": "paired_t", "groups": [[1, 2], [1, 2, 3]]})
    with pytest.raises(ValueError, match="variation"):
        econ.compare_groups({"method": "kendall", "groups": [[1, 1, 1], [2, 1, 3]]})
