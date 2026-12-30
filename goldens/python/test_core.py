"""Goldens for ``finstack_quant.core``."""

from __future__ import annotations

import json
import pickle
import re
from typing import Any

import pytest

from finstack_quant.core.dates import Schedule
from finstack_quant.core.math.stats import realized_variance_ohlc

from .fixtures import load

VARIANCE_CASES = load("core/realized_variance.json")["cases"]
RESTORE_CASES = [case for case in load("core/schedule_formula.json")["cases"] if "schedule" in case]


@pytest.mark.parametrize("case", RESTORE_CASES, ids=lambda case: case["id"])
def test_schedule_restoration(case: dict[str, Any]) -> None:
    """Replay the stored grids, including payment collisions and malformed arrays."""
    expected = case["expected"]
    payload = json.dumps(case["schedule"])
    if expected.get("accepted") is True:
        schedule = Schedule.from_json(payload)
        assert json.loads(schedule.to_json()) == case["schedule"]
        restored = pickle.loads(pickle.dumps(schedule))  # noqa: S301 - bytes produced above in this test
        assert json.loads(restored.to_json()) == case["schedule"]
    else:
        assert expected["error"] == "wire"
        with pytest.raises(ValueError, match=re.escape(expected["message"]) or r".+"):
            Schedule.from_json(payload)


@pytest.mark.parametrize("case", VARIANCE_CASES, ids=lambda case: case["id"])
def test_realized_variance_matches_the_cited_formulas(case: dict[str, Any]) -> None:
    """Each OHLC estimator reproduces its published formula."""
    expected = case["expected"]["annualized_variance"]
    assert expected["tolerance"]["type"] == "abs"
    assert realized_variance_ohlc(case["inputs"]) == pytest.approx(
        expected["value"], rel=0, abs=expected["tolerance"]["value"]
    )
