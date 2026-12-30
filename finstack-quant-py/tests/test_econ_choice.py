"""Replay the independent R choice references through the Python extension."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant import econ

_SUITE = Path(__file__).resolve().parents[2] / "finstack-quant/econ/tests/golden/choice.json"


def test_pooled_choice_fits_match_glm_polr_and_multinom() -> None:
    cases = json.loads(_SUITE.read_text(encoding="utf-8"))["cases"]
    assert len(cases) == 6
    for case in cases:
        spec = case["spec"]
        tolerance = 2e-7 if spec["model"].startswith("binary") else 2e-5
        fit = econ.choice(spec)
        assert fit["model"] == spec["model"]
        assert fit["categories"] == spec["categories"]
        assert fit["names"] == spec["names"]
        assert fit["effects"] == spec["effects"]
        assert fit["classification"] == case["classification"]
        assert fit["coefficients"] == pytest.approx(case["coefficients"], abs=tolerance)
        assert fit["log_likelihood"] == pytest.approx(case["log_likelihood"], abs=tolerance)
        for actual, expected in zip(fit["probabilities"], case["probabilities"], strict=True):
            assert actual == pytest.approx(expected, abs=tolerance)
        for actual, expected in zip(fit["marginal_effects"], case["marginal_effects"], strict=True):
            assert actual == pytest.approx([expected], abs=tolerance)
        if case["effect_std_errors"] is not None:
            for actual, expected in zip(fit["effect_std_errors"], case["effect_std_errors"], strict=True):
                assert actual == pytest.approx([expected], abs=tolerance)
        diagnostic = fit["diagnostic"]
        expected_test = case["diagnostic"]
        if expected_test is None:
            assert diagnostic is None
        else:
            assert diagnostic is not None
            assert diagnostic["test"] == expected_test["name"]
            assert diagnostic["df"] == expected_test["df"]
            assert diagnostic["statistic"] == pytest.approx(expected_test["statistic"], abs=tolerance)
            assert diagnostic["p_value"] == pytest.approx(expected_test["probability"], abs=tolerance)
