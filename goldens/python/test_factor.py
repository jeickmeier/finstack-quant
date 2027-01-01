"""Goldens for ``finstack_quant.models.factor``."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.models.factor.credit import (
    CreditCalibrator,
    CreditFactorModel,
    FactorCovarianceForecast,
    decompose_levels,
)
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
LEVELS = load("models/credit_levels.json")
CANONICAL_MODEL = (
    Path(__file__).resolve().parents[2] / "finstack-quant/factor/tests/data/canonical/credit_factor_model.json"
)
TARGETS = {"A": 0.5, "B": 0.5}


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
        "horizon_years": 1.0,
        "units": "returns",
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
    components = [position_component_var(decomposition, name) for name in ("A", "B")]
    _assert_budget(evaluate_risk_budget(["A", "B"], components, [0.5, 0.5], decomposition.portfolio_var, 1.2))


def test_credit_forecast_covariance_and_idiosyncratic_volatility() -> None:
    model = CreditCalibrator({
        "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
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
        config = forecast.factor_model_at(years=years, risk_measure="variance")
        assert config.covariance.data == pytest.approx(case["covariance"], abs=1e-12)
        assert forecast.covariance_at(years).data == pytest.approx(case["covariance"], abs=1e-12)
        assert forecast.idiosyncratic_vol("ISSUER-A", years) == pytest.approx(case["idiosyncratic_vol"], abs=1e-12)


def test_quarterly_forecast_of_the_canonical_credit_model() -> None:
    model = CreditFactorModel.from_json(CANONICAL_MODEL.read_text(encoding="utf-8"))
    actual = FactorCovarianceForecast(model).covariance_at(0.25).data
    assert actual == pytest.approx(CREDIT["canonical_quarter"], abs=1e-12)


@pytest.mark.parametrize("strategy", ["full_sample_repaired", "ledoit_wolf"])
@pytest.mark.parametrize("case", LEVELS["cases"], ids=lambda case: case["id"])
def test_three_level_credit_model_matches_numpy(case: dict[str, Any], strategy: str) -> None:
    bound = LEVELS["meta"]["extra"]["tolerance"]["absolute"]
    calibrator = CreditCalibrator({**case["config"], "covariance_strategy": strategy})
    calibrated = calibrator.calibrate(case["inputs"])
    model = json.loads(calibrated.to_json())

    def approx(value: float | list[float]) -> object:
        return pytest.approx(value, rel=0, abs=bound)

    covariance = model["config"]["covariance"]
    assert covariance["factor_ids"] == [factor["id"] for factor in case["factors"]]
    assert covariance["data"] == approx(case["covariance"][strategy])
    if strategy == "ledoit_wolf":
        assert model["diagnostics"]["covariance"]["shrinkage_intensity"] == approx(case["shrinkage_intensity"])

    anchor = model["anchor_state"]
    levels = [value for level in anchor["by_level"] for _, value in sorted(level["values"].items())]
    assert [anchor["pc"], *levels] == approx([factor["anchor"] for factor in case["factors"]])
    for factor in case["factors"]:
        assert model["factor_histories"]["values"][factor["id"]] == approx(factor["history"]), factor["id"]

    assert [row["issuer_id"] for row in model["issuer_betas"]] == [issuer["id"] for issuer in case["issuers"]]
    for row, issuer in zip(model["issuer_betas"], case["issuers"], strict=True):
        assert [row["betas"]["pc"], *row["betas"]["levels"]] == approx(issuer["betas"]), issuer["id"]
        assert row["adder_at_anchor"] == approx(issuer["adder"]), issuer["id"]
        assert row["adder_vol_annualized"] == approx(issuer["volatility"]), issuer["id"]
        fits = [fit for fit in (row.get("fit_quality"), *row["level_fit_quality"]) if fit is not None]
        for fit, expected in zip(fits, issuer["quality"], strict=True):
            assert [fit["r_squared"], fit["residual_std"]] == approx([expected["r_squared"], expected["residual_std"]])

    for name, expected in case["diagnostics"].items():
        assert model["diagnostics"].get(name) == expected, name

    inputs = case["inputs"]
    split = decompose_levels(
        calibrated, inputs["as_of_spreads"], inputs["generic_factor"]["values"][-1], inputs["as_of"]
    )
    snapshot = json.loads(split.to_json())
    levels = [value for level in snapshot["by_level"] for _, value in sorted(level["values"].items())]
    assert [snapshot["generic"], *levels] == approx([factor["anchor"] for factor in case["factors"]])
    for issuer in case["issuers"]:
        row = snapshot["issuers"][issuer["id"]]
        assert snapshot["adder"][issuer["id"]] == approx(issuer["adder"]), issuer["id"]
        assert [row["betas"]["pc"], *row["betas"]["levels"]] == approx(issuer["betas"]), issuer["id"]
        assert row["folded"] == [False] * 3
        assert row["tags"] == inputs["issuer_tags"]["tags"][issuer["id"]]
        assert row.get("proxy_source") is None
        assert row.get("spread_duration") is None


def test_canonical_credit_replay_matches_numpy() -> None:
    """Check estimates independently, then alter only one aligned history value."""
    expected = CREDIT["replay"]
    model = CreditFactorModel.from_json(CANONICAL_MODEL.read_text(encoding="utf-8"))
    assert model.issuer_ids() == expected["issuer_ids"]
    assert model.factor_ids() == expected["factor_ids"]
    payload = json.loads(model.to_json())
    assert "calibrated_v1" in payload["source"]
    for row, target in zip(payload["issuer_betas"], expected["betas"], strict=True):
        assert [row["betas"]["pc"], *row["betas"]["levels"]] == pytest.approx(target, rel=0, abs=expected["beta_abs"])
    anchor = payload["anchor_state"]
    levels = [value for level in anchor["by_level"] for _, value in sorted(level["values"].items())]
    assert [anchor["pc"], *levels] == pytest.approx(expected["anchors_bp"], rel=0, abs=expected["anchor_abs_bp"])
    quarter = FactorCovarianceForecast(model).covariance_at(0.25)
    assert quarter.data == pytest.approx(expected["quarter_bp2"], rel=0, abs=expected["covariance_abs_bp2"])
    payload["factor_histories"]["values"]["credit::generic"][0] = 0.5
    with pytest.raises(ValueError, match="disagrees with its recorded calibration"):
        CreditFactorModel.from_json(json.dumps(payload))
