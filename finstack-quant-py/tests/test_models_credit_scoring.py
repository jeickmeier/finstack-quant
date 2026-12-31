"""Behavioral coverage for models-owned credit-scoring bindings."""

import pickle

import pytest

from finstack_quant.models.credit import pd, scoring

ALTMAN_Z = {
    "working_capital_to_total_assets": 0.10,
    "retained_earnings_to_total_assets": 0.20,
    "ebit_to_total_assets": 0.15,
    "market_equity_to_total_liabilities": 1.50,
    "sales_to_total_assets": 1.80,
}
ZMIJEWSKI = {
    "net_income_to_total_assets": 0.05,
    "total_debt_to_total_assets": 0.5,
    "current_assets_to_current_liabilities": 1.5,
}
OHLSON = {
    "log_total_assets_adjusted": 8.0,
    "total_liabilities_to_total_assets": 0.4,
    "working_capital_to_total_assets": 0.2,
    "current_liabilities_to_current_assets": 0.5,
    "liabilities_exceed_assets": 0.0,
    "net_income_to_total_assets": 0.1,
    "funds_from_operations_to_total_liabilities": 0.3,
    "negative_net_income_two_years": 0.0,
    "net_income_change": 0.1,
}


def test_altman_score_does_not_publish_uncalibrated_pd() -> None:
    result = scoring.altman_z_score(scoring.AltmanZScoreInput(**ALTMAN_Z))
    assert isinstance(result, scoring.ScoringResult)
    assert result.score > 2.99
    assert result.zone == "safe"
    assert result.model_probability is None
    assert result.model == "altman_z_score"


def test_input_classes_are_keyword_only_and_round_trip() -> None:
    ratios = scoring.ZmijewskiInput(**ZMIJEWSKI)
    assert ratios.current_assets_to_current_liabilities == 1.5
    assert scoring.ZmijewskiInput.from_json(ratios.to_json()) == ratios
    assert pickle.loads(pickle.dumps(ratios)) == ratios  # noqa: S301 - trusted in-process round trip
    assert repr(ratios).startswith("ZmijewskiInput(")
    with pytest.raises(TypeError, match="positional"):
        scoring.ZmijewskiInput(0.05, 0.5, 1.5)  # type: ignore[misc]
    with pytest.raises(ValueError, match="missing field"):
        scoring.ZmijewskiInput.from_json('{"net_income_to_total_assets": 0.05}')


def test_scoring_result_round_trips_and_exports() -> None:
    result = scoring.zmijewski_score(scoring.ZmijewskiInput(**ZMIJEWSKI))
    assert result.model_probability is not None
    assert scoring.ScoringResult.from_json(result.to_json()) == result
    frame = result.to_pandas()
    assert list(frame.columns) == ["model", "score", "zone", "model_probability"]
    assert result.zone is None
    assert frame["zone"].isna().iloc[0]
    assert frame["model_probability"].iloc[0] == result.model_probability
    assert repr(result).startswith("ScoringResult(")


def test_credit_score_returns_native_probability_without_grade() -> None:
    report = scoring.credit_score({"model": "zmijewski_score", "input": ZMIJEWSKI})
    # Independent standard normal CDF at the named three-factor predictor.
    assert report.score == pytest.approx(-1.71615, abs=1e-12)
    assert report.model_probability == pytest.approx(0.04306729592152075, abs=1e-12)
    assert report.zone is None
    assert scoring.ScoringResult.from_json(report.to_json()) == report
    altman = scoring.credit_score({"model": "altman_z_score", "input": ALTMAN_Z})
    assert altman.model_probability is None
    assert altman.score == pytest.approx(3.5932, abs=1e-12)
    with pytest.raises(RuntimeError, match="range"):
        scoring.altman_z_score(scoring.AltmanZScoreInput(**{**ALTMAN_Z, "ebit_to_total_assets": 1e308}))


def test_credit_score_rejects_malformed_requests() -> None:
    with pytest.raises(ValueError, match="unknown variant `beaver`"):
        scoring.credit_score({"model": "beaver", "input": ZMIJEWSKI})
    with pytest.raises(ValueError, match="unknown field `extra`"):
        scoring.credit_score({"model": "zmijewski_score", "input": {**ZMIJEWSKI, "extra": 1.0}})
    with pytest.raises(ValueError, match="CreditScoreRequest"):
        scoring.credit_score({
            "model": "zmijewski_score",
            "input": {**ZMIJEWSKI, "net_income_to_total_assets": float("nan")},
        })


def test_pit_cycle_sign_matches_documented_convention() -> None:
    ttc_pd = 0.02
    downturn = pd.ttc_to_pit(ttc_pd, 0.12, -1.0)
    benign = pd.ttc_to_pit(ttc_pd, 0.12, 1.0)
    assert downturn > ttc_pd > benign


def test_ohlson_indicators_must_be_exactly_binary() -> None:
    scoring.ohlson_o_score(scoring.OhlsonOScoreInput(**OHLSON))

    with pytest.raises(ValueError, match="exactly 0 or 1"):
        scoring.ohlson_o_score(scoring.OhlsonOScoreInput(**{**OHLSON, "liabilities_exceed_assets": 0.5}))
    with pytest.raises(ValueError, match="exactly 0 or 1"):
        scoring.ohlson_o_score(scoring.OhlsonOScoreInput(**{**OHLSON, "negative_net_income_two_years": 2.0}))
