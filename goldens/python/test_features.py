"""Goldens for ``finstack_quant.features``."""

from __future__ import annotations

from typing import Any

import pytest

from finstack_quant.features import risk_scaled_weights, transform_cross_sectional

from .fixtures import load

SUITE = load("features/cross_section.json")
each_date = pytest.mark.parametrize("case", SUITE["cases"], ids=lambda case: case["id"])


def _assert_close(actual: list[float | None], case: dict[str, Any], name: str) -> None:
    """Compare one output with the fixture. The same names must have no value."""
    expected = case[name]
    assert [value is None for value in actual] == [value is None for value in expected]
    held = [value for value in expected if value is not None]
    bound = SUITE["meta"]["extra"]["tolerance"][name]
    assert [value for value in actual if value is not None] == pytest.approx(held, rel=0, abs=bound)


@each_date
def test_risk_scaled_weights_match_exact_fractions(case: dict[str, Any]) -> None:
    dates = [case["id"]] * len(case["signals"])
    _assert_close(risk_scaled_weights(case["signals"], dates, case["volatilities"]), case, "weights")


@each_date
def test_robust_zscores_match_exact_medians(case: dict[str, Any]) -> None:
    dates = [case["id"]] * len(case["signals"])
    _assert_close(transform_cross_sectional(case["signals"], dates, "robust_zscore"), case, "robust_zscore")
