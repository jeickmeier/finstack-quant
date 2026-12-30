"""Goldens for ``finstack_quant.core``."""

from __future__ import annotations

from typing import Any

import pytest

from finstack_quant.core.math.stats import realized_variance_ohlc

from .fixtures import load

VARIANCE_CASES = load("core/realized_variance.json")["cases"]


@pytest.mark.parametrize("case", VARIANCE_CASES, ids=lambda case: case["id"])
def test_realized_variance_matches_the_cited_formulas(case: dict[str, Any]) -> None:
    """Each OHLC estimator reproduces its published formula."""
    expected = case["expected"]["annualized_variance"]
    assert expected["tolerance"]["type"] == "abs"
    assert realized_variance_ohlc(**case["inputs"]) == pytest.approx(
        expected["value"], rel=0, abs=expected["tolerance"]["value"]
    )
