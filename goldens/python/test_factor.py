"""Goldens for ``finstack_quant.models.factor``."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.models.factor.credit import CreditCalibrator, CreditFactorModel, FactorCovarianceForecast
from finstack_quant.models.factor.risk import (
    RiskBudgetResult,
    evaluate_risk_budget,
    evaluate_risk_budget_from_decomposition,
    position_component_var,
    position_risk_report,
)

from .fixtures import load

BUDGET = load("models/risk_budget.json")
CREDIT = load("models/credit_factor.json")
CANONICAL_MODEL = (
    Path(__file__).resolve().parents[2] / "finstack-quant/factor/tests/data/canonical/credit_factor_model.json"
)
TARGETS = [0.5, 0.5]


def _assert_budget(result: RiskBudgetResult) -> None:
    tolerance = BUDGET["absolute_tolerance"]
    actual = json.loads(result.to_json())
    assert actual["has_breach"] is BUDGET["has_breach"]
    assert actual["total_overbudget"] == pytest.approx(BUDGET["total_overbudget"], abs=tolerance)
    for row, reference in zip(actual["positions"], BUDGET["positions"], strict=True):
        assert row["position_id"] == reference["position_id"]
        assert row["breach"] is reference["breach"]
        for key in ("actual_component_var", "target_component_var", "utilization", "excess"):
            assert row[key] == pytest.approx(reference[key], abs=tolerance)


def test_risk_budget_of_a_two_position_normal_portfolio() -> None:
    tolerance = BUDGET["absolute_tolerance"]
    decomposition = position_risk_report({
        "position_ids": ["A", "B"],
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": [0.6, 0.4], "covariance": [[0.04, 0.0], [0.0, 0.01]]},
    }).decomposition
    assert decomposition.portfolio_var == pytest.approx(BUDGET["portfolio_var"], abs=tolerance)
    assert decomposition.portfolio_es == pytest.approx(BUDGET["portfolio_es"], abs=tolerance)
    for position in BUDGET["positions"]:
        assert position_component_var(decomposition, position["position_id"]) == pytest.approx(
            position["actual_component_var"], abs=tolerance
        )
    for threshold in (1.1, 1.2):
        _assert_budget(evaluate_risk_budget_from_decomposition(decomposition, TARGETS, threshold))
    components = [position["actual_component_var"] for position in BUDGET["positions"]]
    _assert_budget(evaluate_risk_budget(["A", "B"], components, TARGETS, BUDGET["portfolio_var"], 1.2))


def test_credit_forecast_covariance_and_idiosyncratic_volatility() -> None:
    model = CreditCalibrator({
        "policy": "globally_off",
        "hierarchy": {"levels": ["rating", "region"]},
        "min_bucket_size_per_level": {"per_level": [3, 3]},
        "vol_model": "sample",
        "covariance_strategy": "diagonal",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "bucket_weighting": "equal",
    }).calibrate({**CREDIT["inputs"], "idiosyncratic_overrides": {"ISSUER-A": 0.001}})
    forecast = FactorCovarianceForecast(model)
    # The absolute allowance covers differences in centering and annualization order.
    for case in CREDIT["forecasts"]:
        years = case["years"]
        config = forecast.factor_model_at(years=years)
        assert config.covariance.data == pytest.approx(case["covariance"], abs=1e-12)
        assert forecast.covariance_at(years).data == pytest.approx(case["covariance"], abs=1e-12)
        assert forecast.idiosyncratic_vol("ISSUER-A", years) == pytest.approx(case["idiosyncratic_vol"], abs=1e-12)


def test_quarterly_forecast_of_the_canonical_credit_model() -> None:
    model = CreditFactorModel.from_json(CANONICAL_MODEL.read_text(encoding="utf-8"))
    actual = FactorCovarianceForecast(model).covariance_at(0.25).data
    assert actual == pytest.approx(CREDIT["canonical_quarter"], abs=1e-12)
