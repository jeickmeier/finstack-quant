"""Smoke tests for the credit factor hierarchy Python bindings.

Covers:
- CreditFactorModel.from_json / to_json round-trip.
- CreditCalibrator.calibrate on a small synthetic panel.
- decompose_levels: single-snapshot decomposition.
- decompose_period: period-over-period delta.
- FactorCovarianceForecast: covariance_at + idiosyncratic_vol.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from types import MappingProxyType

import pandas as pd
import pytest

from finstack_quant.models.factor import FactorCovarianceMatrix, FactorModelConfig
from finstack_quant.models.factor.credit import (
    CreditCalibrator,
    CreditFactorModel,
    FactorCovarianceForecast,
    LevelsAtDate,
    PeriodDecomposition,
    decompose_levels,
    decompose_period,
)

_CREDIT_CASES = Path(__file__).resolve().parents[2] / "finstack-quant/factor/tests/data/credit_host_cases.json"
_INPUTS = Path(__file__).parent / "data" / "credit_factor_inputs.json"


def _fixture_inputs() -> dict:
    """Read an independent 24-month panel for each caller, including mutation tests."""
    return json.loads(_INPUTS.read_text())


def _calibration_config() -> dict:
    return {
        "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        "policy": "globally_off",
        "hierarchy": {
            "levels": ["rating", "region"],
        },
        "min_bucket_size_per_level": {"per_level": [3, 3]},
        "vol_model": "sample",
        "covariance_strategy": "diagonal",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "bucket_weighting": "equal",
    }


def _calibrate() -> CreditFactorModel:
    config = _calibration_config()
    cal = CreditCalibrator(config)
    inputs = _fixture_inputs()
    return cal.calibrate(inputs)


# Minimal JSON — just enough for from_json / to_json tests.
# We use a trivial model with no issuers and no factors.

_MINIMAL_MODEL_JSON = json.dumps({
    "schema": "finstack_quant.credit_factor_model/1",
    "source": "supplied",
    "as_of": "2024-03-29",
    "calibration_window": {
        "start": "2022-03-29",
        "end": "2024-03-29",
    },
    "policy": "globally_off",
    "generic_factor": {"name": "CDX IG", "series_id": "cdx.ig.5y"},
    "hierarchy": {"levels": ["rating", "region"]},
    "panel_frequency": "monthly",
    "use_returns_or_levels": "returns",
    "bucket_weighting": "equal",
    "config": {
        "horizon_years": 1.0,
        "risk_measure": "variance",
        "factors": [],
        "covariance": {"n": 0, "factor_ids": [], "data": []},
        "matching": {"mapping_table": []},
    },
    "issuer_betas": [],
    "anchor_state": {"pc": 0.0, "by_level": []},
    "static_correlation": {"factor_ids": [], "data": []},
    "vol_state": {"factors": {}, "idiosyncratic": {}},
    "factor_histories": None,
    "diagnostics": {
        "mode_counts": {},
        "bucket_sizes_per_level": [],
        "fold_ups": [],
        "r_squared_histogram": None,
        "tag_taxonomy": {},
    },
})


# T1 — CreditFactorModel JSON round-trip


def test_credit_factor_model_from_json_minimal() -> None:
    model = CreditFactorModel.from_json(_MINIMAL_MODEL_JSON)
    assert model.schema == "finstack_quant.credit_factor_model/1"
    assert model.as_of == "2024-03-29"
    assert model.n_levels == 2
    assert model.n_issuers == 0
    assert model.n_factors == 0
    assert model.level_names() == ["rating", "region"]
    assert model.issuer_ids() == []
    assert model.factor_ids() == []

    parsed = json.loads(model.to_json())
    assert parsed["schema"] == "finstack_quant.credit_factor_model/1"
    assert parsed["as_of"] == "2024-03-29"
    assert len(parsed["issuer_betas"]) == 0


def test_credit_factor_model_repr_is_informative() -> None:
    model = CreditFactorModel.from_json(_MINIMAL_MODEL_JSON)
    r = repr(model)
    assert "CreditFactorModel" in r
    assert "2024-03-29" in r


def test_credit_factor_model_bad_json_raises() -> None:
    with pytest.raises(ValueError, match=r"missing field|unknown field|invalid"):
        CreditFactorModel.from_json('{"not": "a model"}')


# T2 — CreditCalibrator.calibrate produces a valid artifact


def test_calibrator_produces_valid_artifact() -> None:
    model = _calibrate()
    assert isinstance(model, CreditFactorModel)
    assert model.schema == "finstack_quant.credit_factor_model/1"
    # At least the generic factor should exist.
    assert model.n_factors >= 1
    # The panel has 6 issuers.
    assert model.n_issuers == 6


def test_calibrated_model_level_names() -> None:
    model = _calibrate()
    names = model.level_names()
    assert "rating" in names
    assert "region" in names
    decisions = json.loads(model.to_pandas().set_index("issuer_id").loc["ISSUER-A", "loadings"])
    assert [entry["source"] for entry in decisions] == ["elected", "elected", "folded"]
    # MODB-004: level names are the keys the model's own tag maps and JSON use.
    issuer_tags = json.loads(model.to_json())["issuer_betas"][0]["tags"]
    assert all(name in issuer_tags for name in names)


def test_calibrated_model_round_trips_json() -> None:
    """from_json(to_json(model)) should preserve key structural fields."""
    model = _calibrate()
    json1 = model.to_json()
    parsed = json.loads(json1)
    assert parsed["schema"] == "finstack_quant.credit_factor_model/1"
    assert len(parsed["issuer_betas"]) == 6

    model2 = CreditFactorModel.from_json(json1)
    # Schema version, as_of, issuer count, and factor count must be preserved.
    assert model2.schema == model.schema
    assert model2.as_of == model.as_of
    assert model2.n_issuers == model.n_issuers
    assert model2.n_factors == model.n_factors
    assert model2.n_levels == model.n_levels
    assert model2.issuer_ids() == model.issuer_ids()
    # Double round-trip: from_json(to_json(model2)) should also succeed.
    json2 = model2.to_json()
    model3 = CreditFactorModel.from_json(json2)
    assert model3.n_issuers == model.n_issuers


def test_calibrator_bad_config_raises() -> None:
    with pytest.raises(ValueError, match=r"missing field|unknown field|invalid"):
        CreditCalibrator({"completely": "wrong"})


def test_credit_requires_explicit_clock_estimators_and_qualified_panel() -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    with pytest.raises(TypeError):
        CreditCalibrator()  # type: ignore[call-arg]
    for key in (
        "policy",
        "panel_frequency",
        "bucket_weighting",
        "vol_model",
        "covariance_strategy",
        "correlation_repair",
    ):
        incomplete = case["config"].copy()
        del incomplete[key]
        with pytest.raises(ValueError, match=key):
            CreditCalibrator(incomplete)
    daily = {**case["config"], "panel_frequency": "daily"}
    with pytest.raises(ValueError, match="daily_calendar"):
        CreditCalibrator(daily).calibrate(case["inputs"])
    cal = CreditCalibrator(case["config"])
    inputs = case["inputs"]
    with pytest.raises(ValueError, match="observation_cut"):
        cal.calibrate({**inputs, "generic_factor": {**inputs["generic_factor"], "observation_cut": "open"}})
    with pytest.raises(ValueError, match="final panel observation"):
        cal.calibrate({**inputs, "as_of_spreads": {"ISSUER-A": 0.012, "ISSUER-B": 0.011}})


def test_calibrator_rejects_series_config() -> None:
    config = _calibration_config()
    with pytest.raises(TypeError):
        CreditCalibrator(pd.Series(config))


@pytest.mark.parametrize("vol_model", ["garch", "egarch"])
def test_calibrator_removed_vol_models_rejected_at_parse(vol_model: str) -> None:
    """Garch/Egarch were removed in 0.6: the config no longer parses."""
    config = _calibration_config()
    config["vol_model"] = vol_model
    with pytest.raises(ValueError, match="unknown variant"):
        CreditCalibrator(config)


def test_calibrator_ewma_vol_model_calibrates() -> None:
    """EWMA calibrates and persists the estimator in vol_state JSON."""
    config = _calibration_config()
    config["vol_model"] = {"ewma": {"lambda": 0.94}}
    cal = CreditCalibrator(config)
    model = cal.calibrate(_fixture_inputs())
    assert model.n_factors >= 1
    artifact = json.loads(model.to_json())
    factor_models = artifact["vol_state"]["factors"]
    assert factor_models, "vol_state.factors must not be empty"
    for entry in factor_models.values():
        assert "ewma" in entry, f"expected ewma vol model, got {entry}"
        assert set(entry["ewma"]) == {"variance"}
        assert entry["ewma"]["variance"] >= 0.0


def test_calibrator_ledoit_wolf_strategy_calibrates() -> None:
    """Ledoit-Wolf covariance strategy is accepted end-to-end via the config dict."""
    config = _calibration_config()
    config["covariance_strategy"] = "ledoit_wolf"
    cal = CreditCalibrator(config)
    model = cal.calibrate(_fixture_inputs())
    assert model.n_factors >= 1


def test_calibrator_ewma_bad_lambda_rejected() -> None:
    """Lambda outside (0, 1) fails calibration validation."""
    config = _calibration_config()
    config["vol_model"] = {"ewma": {"lambda": 1.0}}
    cal = CreditCalibrator(config)
    with pytest.raises(ValueError, match="ewma lambda"):
        cal.calibrate(_fixture_inputs())


def test_calibrator_bad_inputs_raises() -> None:
    config = _calibration_config()
    cal = CreditCalibrator(config)
    with pytest.raises(ValueError, match=r"missing field|unknown field|invalid"):
        cal.calibrate({"not_inputs": True})


# T3 — decompose_levels


def _simple_decompose_model_and_spreads() -> tuple[CreditFactorModel, dict[str, float]]:
    """Return a calibrated model + a spread map for decomposition tests."""
    model = _calibrate()
    # Use the as_of_spreads from the fixture as observed spreads.
    inputs = _fixture_inputs()
    observed: dict[str, float] = inputs["as_of_spreads"]
    return model, observed


def test_decompose_levels_runs_without_error() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap = decompose_levels(model, observed, 0.0100, "2024-03-31")
    assert isinstance(snap, LevelsAtDate)
    assert snap.date == "2024-03-31"
    assert snap.generic == pytest.approx(100.0)
    assert snap.n_levels == model.n_levels
    for k in range(snap.n_levels):
        vals = snap.level_values(k)
        assert isinstance(vals, dict)
        for v in vals.values():
            assert isinstance(v, float)
    assert set(snap.adder()) == set(observed)


def test_decompose_levels_level_index_out_of_range_raises() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap = decompose_levels(model, observed, 0.0100, "2024-03-31")
    with pytest.raises(ValueError, match=r"out of range"):
        snap.level_values(999)
    with pytest.raises(TypeError, match="bool"):
        snap.level_values(False)


def test_decompose_levels_unknown_issuer_raises() -> None:
    model, _ = _simple_decompose_model_and_spreads()
    bad = {"UNKNOWN-ISSUER": 0.0200}
    with pytest.raises(KeyError, match="UNKNOWN-ISSUER"):
        decompose_levels(model, bad, 0.0100, "2024-03-31")


def test_decompose_levels_requires_an_authorized_proxy_and_records_membership() -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    model = CreditCalibrator(case["config"]).calibrate(case["inputs"])
    start = decompose_levels(model, {"ISSUER-A": 0.011, "ISSUER-B": 0.012}, 0.01, "2024-04-01")
    observed = {"ISSUER-A": 0.011, "ISSUER-C": 0.016}
    with pytest.raises(ValueError, match="proxies"):
        decompose_levels(model, observed, 0.01, "2024-05-01", proxies={"ISSUER-C": {"rating": "IG"}})
    for invalid in ({"source": ""}, {"tags": {"rating": "HY"}}, {"betas": {"pc": 1, "levels": []}}):
        bad = {"ISSUER-C": {**case["proxies"]["ISSUER-C"], **invalid}}
        with pytest.raises(ValueError, match="ISSUER-C"):
            decompose_levels(model, observed, 0.01, "2024-05-01", proxies=bad)
    end = decompose_levels(model, observed, 0.01, "2024-05-01", proxies=MappingProxyType(case["proxies"]))
    assert json.loads(end.to_json())["issuers"]["ISSUER-C"]["proxy_source"] == "Analyst approval 2024-05-01"
    period = decompose_period(LevelsAtDate.from_json(start.to_json()), LevelsAtDate.from_json(end.to_json()))
    assert period.level_deltas(0) == {"IG": 20.0}
    assert period.d_adder() == {"ISSUER-A": -20.0}
    delta = json.loads(period.to_json())
    assert delta["entered_issuers"] == ["ISSUER-C"]
    assert delta["exited_issuers"] == ["ISSUER-B"]
    assert delta["by_level"][0]["changed_membership"] == ["IG"]


def test_credit_snapshot_uses_calibrated_rows_and_requires_a_common_basis() -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    model = CreditCalibrator(case["config"]).calibrate(case["inputs"])
    observed = case["inputs"]["as_of_spreads"]
    conflicting = {"ISSUER-A": {**case["proxies"]["ISSUER-C"], "tags": {"rating": "HY"}}}
    start = decompose_levels(model, observed, 0.01, "2024-04-01", proxies=conflicting)
    assert start.level_values(0) == {"IG": 10}
    dts = CreditCalibrator({**case["config"], "bucket_weighting": "dts", "covariance_strategy": "diagonal"}).calibrate({
        **case["inputs"],
        "spread_durations": {"ISSUER-A": 4.0, "ISSUER-B": 5.0},
    })
    with pytest.raises(ValueError, match="ISSUER-C"):
        decompose_levels(dts, {"ISSUER-A": 0.011, "ISSUER-C": 0.016}, 0.01, "2024-05-01", proxies=case["proxies"])
    end = decompose_levels(dts, observed, 0.01, "2024-05-01")
    with pytest.raises(ValueError, match="snapshot"):
        decompose_period(start, end)


def test_proxy_covers_systematic_assignment_but_cannot_supply_attribution_detail() -> None:
    from finstack_quant.attribution import AttributionInputs, attribute_pnl
    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.portfolio import FactorModel, Portfolio, PortfolioError

    case = json.loads(_CREDIT_CASES.read_text())
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/attribution/tests/fixtures/production_convertible_credit.json"
        ).read_text()
    )
    instrument = fixture["instrument"]
    spec = instrument["instrument"]
    spec["spec"]["attributes"] = {"meta": {"credit::issuer_id": "ISSUER-C", "rating": "IG"}}
    book = Portfolio.from_json(
        json.dumps({
            "id": "CREDIT",
            "base_currency": "USD",
            "as_of": fixture["as_of_t0"],
            "entities": {"FUND": {"id": "FUND"}},
            "positions": [
                {
                    "position_id": "POS-C",
                    "entity_id": "FUND",
                    "instrument_id": "CONV-CREDIT-ATTR",
                    "instrument_spec": spec,
                    "quantity": 1,
                    "unit": "units",
                }
            ],
        })
    )
    market = MarketContext.from_json(json.dumps(fixture["market_t0"]))
    model = CreditCalibrator(case["config"]).calibrate(case["inputs"])
    # Calibration has no pricing step. The portfolio engine requires an explicit
    # CDS quote bump, supplied on a copy so the calibration artifact stays intact.
    with pytest.raises(ValueError, match="missing explicit bump"):
        FactorModel.from_config(model.config)
    pricing = {**json.loads(model.config.to_json()), "bump_config": {"credit_bp": 1.0}}
    assert pricing["unmatched_policy"] == "strict"
    with pytest.raises(PortfolioError, match="No factor matched dependency"):
        FactorModel.from_config(FactorModelConfig.from_json(json.dumps(pricing))).assign_factors(book, market)
    # Warn exposes the unmatched rows for diagnostics on this multi-asset book.
    diagnostic = FactorModelConfig.from_json(json.dumps({**pricing, "unmatched_policy": "warn"}))
    uncovered = FactorModel.from_config(diagnostic).assign_factors(book, market)
    credit_curve = {"credit_curve": {"id": "USD-CREDIT"}}
    assert uncovered.assignments[0].mappings == []
    assert credit_curve in [entry.dependency for entry in uncovered.unmatched]

    # Only grant a matching authorization. The original fitted rows stay unchanged.
    request = json.loads(model.to_json())
    request["config"]["matching"]["credit_hierarchical"]["proxies"] = case["proxies"]
    authorized = CreditFactorModel.from_json(json.dumps(request))
    with pytest.raises(ValueError, match="missing explicit bump"):
        FactorModel.from_config(authorized.config)
    priced_proxy = {**json.loads(authorized.config.to_json()), "bump_config": {"credit_bp": 1.0}}
    assert priced_proxy["unmatched_policy"] == "strict"
    with pytest.raises(PortfolioError, match="No factor matched dependency"):
        FactorModel.from_config(FactorModelConfig.from_json(json.dumps(priced_proxy))).assign_factors(book, market)
    proxy_diagnostic = FactorModelConfig.from_json(json.dumps({**priced_proxy, "unmatched_policy": "warn"}))
    covered = FactorModel.from_config(proxy_diagnostic).assign_factors(book, market)
    assert covered.assignments[0].mappings == [
        (credit_curve, "credit::generic", 1.0),
        (credit_curve, "credit::level0::Rating::IG", 1.0),
    ]
    assert credit_curve not in [entry.dependency for entry in covered.unmatched]
    snap = decompose_levels(authorized, {"ISSUER-C": 0.016}, 0.01, "2024-05-01")
    assert snap.level_values(0) == {"IG": 60.0}
    result = attribute_pnl(
        instrument,
        AttributionInputs(
            market,
            MarketContext.from_json(json.dumps(fixture["market_t1"])),
            fixture["as_of_t0"],
            fixture["as_of_t1"],
            "metrics_based",
            credit_factor_model=authorized,
        ),
    )
    # Independent 200-step CRR convertible reference in test_production_attribution_carry.py.
    assert result.credit_curves_pnl == pytest.approx(-63.47630955138, abs=0.01)
    assert result.credit_factor_detail is None
    assert any("ISSUER-C" in note and "issuer_betas" in note for note in result.notes)

    # A rating-only authorization has zero generic loading. A 10 bp generic
    # shock leaves this convertible unchanged, unlike an absent authorization.
    rating_only = json.loads(proxy_diagnostic.to_json())
    rating_only["matching"]["credit_hierarchical"]["proxies"]["ISSUER-C"] = {
        "source": "Desk authorization for rating-only exposure",
        "tags": {"rating": "IG"},
        "betas": {"pc": 0.0, "levels": [1.0]},
        "spread_duration": None,
    }
    zero_beta = FactorModel.from_config(FactorModelConfig.from_json(json.dumps(rating_only)))
    shock = [("credit::generic", 10.0)]
    pnl = zero_beta.factor_stress_pnl(book, market, fixture["as_of_t0"], shock)
    assert pnl.position_pnl == [("POS-C", 0.0)]
    assert pnl.total_pnl == 0.0
    without_authorization = FactorModel.from_config(diagnostic)
    for stress in (without_authorization.factor_stress_pnl, without_authorization.factor_stress):
        with pytest.raises(PortfolioError, match=r"No authorized credit loading.*USD-CREDIT"):
            stress(book, market, fixture["as_of_t0"], shock)


def test_credit_fit_selection_and_application_diagnostics() -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    cal = CreditCalibrator(case["fit_config"])
    assert cal.config["allow_unit_beta_proxy"] is False
    with pytest.raises(ValueError, match="issuer A"):
        cal.calibrate(case["short_inputs"])
    proxy = CreditCalibrator({**case["fit_config"], "allow_unit_beta_proxy": True}).calibrate(case["short_inputs"])
    row = json.loads(proxy.to_json())["issuer_betas"][0]
    assert row["loadings"][0]["source"] == "unit_proxy"
    assert row["loadings"][0]["aligned_count"] == 2
    assert row["loadings"][0]["applied"] == 1
    assert row["loadings"][0]["reason"]
    assert row["fit_quality"] is None
    model = cal.calibrate(case["fit_inputs"])
    row = json.loads(model.to_json())["issuer_betas"][0]
    assert row["loadings"][0] == {
        "source": "fitted",
        "aligned_count": 3,
        "raw_slope": 2,
        "applied": 2,
        "reason": None,
    }
    assert row["fit_quality"]["residual_std"] == 10
    assert row["fit_quality"]["r_squared"] == pytest.approx(-36.5, abs=1e-13)
    assert row["adder_vol_source"] == "from_history"
    assert row["adder_vol_annualized"] == 0


def test_monthly_subnormal_variances_survive_calibration_and_restoration() -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    model = CreditCalibrator(case["tiny_config"]).calibrate(case["tiny_inputs"])
    restored = CreditFactorModel.from_json(model.to_json())
    assert restored.covariance.data == [case["tiny_variance"]]
    state = json.loads(restored.to_json())
    assert state["vol_state"]["idiosyncratic"]["A"]["sample"]["variance"] == case["tiny_variance"]
    assert state["issuer_betas"][0]["adder_vol_source"] == "from_history"
    forecast = FactorCovarianceForecast(restored)
    assert forecast.idiosyncratic_vol("A", 0.25) == pytest.approx(case["tiny_quarter_volatility"], rel=1e-14, abs=0)


def test_global_peers_need_explicit_permission_and_two_historical_estimates() -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    with pytest.raises(ValueError, match="ISSUER-C"):
        CreditCalibrator(case["peer_config"]).calibrate(case["peer_inputs"])
    cal = CreditCalibrator({**case["peer_config"], "allow_global_residual_proxy": True})
    with pytest.raises(ValueError, match="ISSUER-C"):
        cal.calibrate({**case["peer_inputs"], "idiosyncratic_overrides": {"ISSUER-A": 0.0}})
    model = cal.calibrate(case["peer_inputs"])
    row = json.loads(model.to_json())["issuer_betas"][2]
    assert row["issuer_id"] == "ISSUER-C"
    assert row["adder_vol_source"] == {"global_peer_proxy": {"eligible_count": 2, "reason": "singleton"}}
    assert row["adder_vol_annualized"] == pytest.approx(case["global_peer_volatility"], abs=1e-12)
    assert model.to_pandas().set_index("issuer_id").loc["ISSUER-C", "adder_vol_source"] == "global_peer_proxy"


# T4 — decompose_period


def test_decompose_period_runs_without_error() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap_t0 = decompose_levels(model, observed, 0.0100, "2024-02-29")
    snap_t1 = decompose_levels(model, observed, 0.01015, "2024-03-31")
    period = decompose_period(snap_t0, snap_t1)
    assert isinstance(period, PeriodDecomposition)
    assert period.from_date == "2024-02-29"
    assert period.to_date == "2024-03-31"
    assert period.d_generic == pytest.approx(1.5)


def test_decompose_period_level_deltas() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap_t0 = decompose_levels(model, observed, 0.0100, "2024-02-29")
    snap_t1 = decompose_levels(model, observed, 0.0100, "2024-03-31")
    period = decompose_period(snap_t0, snap_t1)
    with pytest.raises(TypeError, match="bool"):
        period.level_deltas(True)
    # Same spreads + same generic → all deltas should be zero.
    for k in range(period.n_levels):
        deltas = period.level_deltas(k)
        for v in deltas.values():
            assert abs(v) < 1e-9, f"level {k} delta should be zero for unchanged spreads"


def test_generic_spread_and_bucketed_credit_shocks_reject_booleans() -> None:
    from finstack_quant.models.factor import MarketMapping

    model, observed = _simple_decompose_model_and_spreads()
    with pytest.raises(TypeError):
        decompose_levels(model, observed, False, "2024-03-31")
    for pair in ((True, 1.0), (1.0, True)):
        with pytest.raises(TypeError):
            MarketMapping.curve_bucketed("ACME-CDS", [pair])


def test_decompose_period_date_order_error() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap_t0 = decompose_levels(model, observed, 0.0100, "2024-01-31")
    snap_t1 = decompose_levels(model, observed, 0.0100, "2024-03-31")
    # Reverse order: from > to should raise.
    with pytest.raises(ValueError, match=r"from.*to|date"):
        decompose_period(snap_t1, snap_t0)


# T5 — FactorCovarianceForecast


def test_factor_covariance_forecast_annual_returns_typed_matrix() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    covariance = fcf.covariance_at(1.0)
    assert isinstance(covariance, FactorCovarianceMatrix)
    assert len(covariance.data) == covariance.n_factors * covariance.n_factors
    assert covariance.variance(covariance.factor_ids[0]) == pytest.approx(covariance.data[0])
    assert FactorCovarianceMatrix.from_json(covariance.to_json()).factor_ids == covariance.factor_ids


def test_calibrated_model_rejects_rescaled_matching_horizon_on_restore() -> None:
    doc = json.loads(_calibrate().to_json())
    doc["config"]["matching"]["credit_hierarchical"]["horizon_years"] = 0.25
    with pytest.raises(ValueError, match="annual calibration"):
        CreditFactorModel.from_json(json.dumps(doc))


@pytest.mark.parametrize("change", ["mismatched", "missing", "extra", "matching"])
def test_restoration_checks_the_entire_issuer_variance_basis(change: str) -> None:
    doc = json.loads(_calibrate().to_json())
    state = doc["vol_state"]["idiosyncratic"]
    if change == "mismatched":
        state["ISSUER-A"]["sample"]["variance"] = 999999.0
    elif change == "missing":
        del state["ISSUER-A"]
    elif change == "extra":
        state["UNKNOWN"] = state["ISSUER-A"]
    else:
        doc["config"]["matching"]["credit_hierarchical"]["issuer_betas"][0]["adder_vol_annualized"] = 4.0
    with pytest.raises(ValueError, match=r"issuer|matching"):
        CreditFactorModel.from_json(json.dumps(doc))


def test_credit_forecast_model_carries_its_horizon_and_annual_volatility() -> None:
    inp = _fixture_inputs()
    inp["idiosyncratic_overrides"] = {"ISSUER-A": 0.001}
    model = CreditCalibrator(_calibration_config()).calibrate(inp)
    forecast = FactorCovarianceForecast(model)
    for years in (0.0, 0.25, 1.0, 2.0):
        config = forecast.factor_model_at(years=years, risk_measure="variance")
        # Wiring invariant. The NumPy forecast golden independently checks both
        # public paths for this panel, including the annual override below.
        assert config.covariance.data == forecast.covariance_at(years).data
        payload = json.loads(config.to_json())
        assert payload["horizon_years"] == years
        matching = payload["matching"]["credit_hierarchical"]
        assert matching["horizon_years"] == years
        assert matching["issuer_betas"][0]["adder_vol_annualized"] == pytest.approx(10)


def test_quarterly_covariance_retains_its_basis_across_decomposition_and_restore() -> None:
    from finstack_quant.models.factor import SensitivityMatrix
    from finstack_quant.models.factor.risk import decompose_factors

    case = json.loads(_CREDIT_CASES.read_text())
    model = CreditCalibrator(case["config"]).calibrate(case["inputs"])
    forecast = FactorCovarianceForecast(model)
    quarter = forecast.covariance_at(0.25)
    origin = {"horizon_years": 0.25, "covariance_units": ["credit_bp", "credit_bp"]}
    assert quarter.origin == origin
    assert json.loads(quarter.to_json())["origin"] == origin
    restored = FactorCovarianceMatrix.from_json(quarter.to_json())
    assert restored.origin == origin
    exposure = SensitivityMatrix.from_json(
        json.dumps({
            "base_currency": "USD",
            "position_ids": ["P"],
            "factor_ids": ["credit::generic", "credit::level0::Rating::IG"],
            "data": [[1.0, 1.0]],
        })
    )
    basis = {**origin, "reporting_currency": "USD", "sensitivity_units": ["credit_bp", "credit_bp"]}
    # Two unit loadings sum the four entries of the hand-derived ridge quarter
    # in credit_host_cases.json. 3.125 + 6 + 6 + 12.125 = 27.25 USD².
    risk = decompose_factors(exposure, restored, "variance", basis)
    assert risk.total_risk == pytest.approx(27.25, abs=1e-12, rel=0)
    for invalid in (
        {**basis, "horizon_years": 1.0},
        {**basis, "sensitivity_units": ["hazard_bp", "hazard_bp"], "covariance_units": ["hazard_bp", "hazard_bp"]},
    ):
        with pytest.raises(ValueError, match="covariance origin"):
            decompose_factors(exposure, restored, "variance", invalid)


def test_ten_business_days_of_annual_credit_variance() -> None:
    inp = _fixture_inputs()
    inp["idiosyncratic_overrides"] = {"ISSUER-A": 0.0015874507866387544}
    model = CreditCalibrator(_calibration_config()).calibrate(inp)
    forecast = FactorCovarianceForecast(model)
    assert forecast.idiosyncratic_vol("ISSUER-A", 0.03968253968253968) == pytest.approx(3.1622776601683795, abs=1e-12)


def test_factor_covariance_forecast_idiosyncratic_vol_unknown_raises() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    with pytest.raises(ValueError, match="MISSING-ISSUER"):
        fcf.idiosyncratic_vol("MISSING-ISSUER", 1.0)


def test_factor_covariance_forecast_idiosyncratic_vol_known_issuers() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    for issuer_id in model.issuer_ids():
        vol = fcf.idiosyncratic_vol(issuer_id, 1.0)
        assert vol >= 0.0, f"idio vol must be non-negative for {issuer_id}"


@pytest.mark.parametrize("years", [-1.0, math.nan, math.inf, -math.inf])
def test_invalid_forecast_years(years: float) -> None:
    model = _calibrate()
    forecast = FactorCovarianceForecast(model)
    with pytest.raises(ValueError, match="finite and non-negative"):
        forecast.covariance_at(years)
    with pytest.raises(ValueError, match="finite and non-negative"):
        forecast.idiosyncratic_vol(model.issuer_ids()[0], years)
    with pytest.raises(ValueError, match="finite and non-negative"):
        forecast.factor_model_at(years, "variance")


@pytest.mark.parametrize("value", ["one_step", "unconditional", '{"years":1}', {"years": 1}, True, [1]])
def test_forecast_requires_numeric_years(value: object) -> None:
    model = _calibrate()
    forecast = FactorCovarianceForecast(model)
    with pytest.raises(TypeError):
        forecast.covariance_at(value)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        forecast.idiosyncratic_vol(model.issuer_ids()[0], value)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        forecast.factor_model_at(value, "variance")  # type: ignore[arg-type]


def test_factor_covariance_forecast_factor_model_at_runs() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    config = fcf.factor_model_at(1.0, "variance")
    assert isinstance(config, FactorModelConfig)
    assert config.factor_ids == config.covariance.factor_ids
    assert config.risk_measure.kind == "variance"
    assert config.risk_measure.confidence is None
    var_config = fcf.factor_model_at(2.0, {"var": {"confidence": 0.99}})
    assert var_config.risk_measure.kind == "var"
    assert var_config.risk_measure.confidence == pytest.approx(0.99)
    with pytest.raises(TypeError):
        fcf.factor_model_at(1.0)  # type: ignore[call-arg]
    assert FactorModelConfig.from_json(config.to_json()).factor_ids == config.factor_ids


def test_factor_covariance_forecast_repr_is_informative() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    r = repr(fcf)
    assert "FactorCovarianceForecast" in r


def test_idiosyncratic_override_is_decimal_spread_per_sqrt_year() -> None:
    inputs = _fixture_inputs()
    inputs["idiosyncratic_overrides"] = {"ISSUER-A": 0.001}
    model = CreditCalibrator(_calibration_config()).calibrate(inputs)
    row = model.to_pandas().set_index("issuer_id").loc["ISSUER-A"]
    assert row["adder_vol_annualized"] == pytest.approx(10.0)
    assert row["adder_vol_source"] == "caller_supplied"


def test_generic_series_and_tables_align_on_exact_panel_dates() -> None:
    import polars as pl
    import pyarrow as pa

    inp = _fixture_inputs()
    panel = inp["history_panel"]
    spreads = pd.DataFrame(panel["spreads"], index=pd.to_datetime(panel["dates"]))
    generic = pd.Series(inp["generic_factor"]["values"], index=spreads.index, name="market")
    tags = MappingProxyType({k: MappingProxyType(v) for k, v in inp["issuer_tags"]["tags"].items()})
    spec = MappingProxyType({**inp["generic_factor"]["spec"], "spread_cut": "close", "generic_cut": "close"})
    durations = MappingProxyType({
        "ISSUER-A": 3.0,
        "ISSUER-B": 4.0,
        "ISSUER-C": 5.0,
        "ISSUER-D": 6.0,
        "ISSUER-E": 7.0,
        "ISSUER-F": 8.0,
    })
    config = {**_calibration_config(), "bucket_weighting": "dts"}

    def calibrate(frame: object, values: object, date_col: str | None = None) -> dict:
        result = CreditCalibrator.from_dataframe(
            frame, tags, values, spec, spread_durations=durations, config=config, date_col=date_col
        )
        return json.loads(result.to_json())

    inp["spread_durations"] = dict(durations)
    baseline = json.loads(CreditCalibrator(config).calibrate(inp).to_json())
    assert calibrate(spreads, generic.tolist()) == baseline
    reversed_series = generic.iloc[::-1]
    dated = {"day": reversed_series.index.date.tolist(), "market": reversed_series.tolist()}
    for values in (
        reversed_series,
        reversed_series.to_frame(),
        pl.DataFrame(dated),
        pa.table(dated),
        pd.Series(generic.tolist()),
        pd.DataFrame({"market": generic.tolist()}),
        pl.DataFrame({"market": generic.tolist()}),
        pa.table({"market": generic.tolist()}),
        pl.Series("market", generic.tolist()),
    ):
        assert calibrate(spreads, values) == baseline
    dated_spreads = spreads.rename_axis("day").reset_index()
    for values in (pd.DataFrame(dated), pl.DataFrame(dated), pa.table(dated), reversed_series):
        assert calibrate(dated_spreads, values, date_col="day") == baseline

    extra = pd.Series([0.0], index=[pd.Timestamp("2040-01-01")])
    for invalid in (
        generic.iloc[:-1],
        pd.concat([generic, extra]),
        pd.concat([generic.iloc[:-1], extra]),
        pd.concat([generic.iloc[:-1], generic.iloc[:1]]),
        generic.to_frame().assign(other=1.0),
    ):
        with pytest.raises(ValueError, match="generic"):
            calibrate(spreads, invalid)
    keyed = pd.Series(dict(durations)).iloc[::-1]
    table = {"issuer": keyed.index.tolist(), "duration": keyed.tolist()}
    for source in (keyed, pd.DataFrame(table), pl.DataFrame(table), pa.table(table)):
        model = CreditCalibrator.from_dataframe(spreads, tags, generic, spec, spread_durations=source, config=config)
        assert json.loads(model.to_json()) == baseline
    for unkeyed in (pl.Series(keyed.tolist()), pd.Series(keyed.tolist())):
        with pytest.raises(TypeError, match="issuer"):
            CreditCalibrator.from_dataframe(spreads, tags, generic, spec, spread_durations=unkeyed, config=config)


def test_from_dataframe_matches_json_path_and_invents_no_generic_ids() -> None:
    """MODB-005: Rust derives the anchor; the caller names the generic series."""
    import pandas as pd

    cfg = _calibration_config()
    inp = _fixture_inputs()
    via_wire = CreditCalibrator(config=cfg).calibrate(inputs=inp)
    spreads = pd.DataFrame(inp["history_panel"]["spreads"], index=pd.to_datetime(inp["history_panel"]["dates"]).date)
    generic = pd.Series(inp["generic_factor"]["values"], index=spreads.index)
    spec = {**inp["generic_factor"]["spec"], "spread_cut": "close", "generic_cut": "close"}
    via_frames = CreditCalibrator.from_dataframe(spreads, inp["issuer_tags"]["tags"], generic, spec, config=cfg)
    assert json.loads(via_frames.to_json()) == json.loads(via_wire.to_json())
    with pytest.raises(ValueError, match="cut"):
        CreditCalibrator.from_dataframe(
            spreads, inp["issuer_tags"]["tags"], generic, {**spec, "generic_cut": "open"}, config=cfg
        )
    with pytest.raises(TypeError):
        CreditCalibrator.from_dataframe(spreads, inp["issuer_tags"]["tags"], generic, config=cfg)  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        CreditCalibrator.from_dataframe(  # type: ignore[call-arg]
            spreads, inp["issuer_tags"]["tags"], generic, spec, config=cfg, as_of=spreads.index[-1]
        )
    with pytest.raises(ValueError, match=r"history_panel\.dates is empty"):
        CreditCalibrator.from_dataframe(spreads.iloc[0:0], inp["issuer_tags"]["tags"], [], spec, config=cfg)


def test_factor_covariance_dataframe_validates_labels_and_matrix_values() -> None:
    ids = ["rates", "credit"]
    frame = pd.DataFrame([[0.04, -0.005], [-0.005, 0.01]], index=ids, columns=ids)
    matrix = FactorCovarianceMatrix.from_dataframe(frame)
    assert matrix.factor_ids == ids
    rendered = matrix.to_pandas()
    assert rendered.index.tolist() == ids
    assert rendered.columns.tolist() == ids
    assert rendered.dtypes.tolist() == frame.dtypes.tolist()
    assert rendered.to_numpy().tolist() == frame.to_numpy().tolist()
    with pytest.raises(ValueError, match="identifiers must match in order"):
        FactorCovarianceMatrix.from_dataframe(frame.reindex(index=ids[::-1]))
    with pytest.raises(TypeError):
        FactorCovarianceMatrix.from_dataframe(frame.rename(index={"rates": 1}, columns={"rates": 1}))
    indefinite = pd.DataFrame([[0.04, 0.05], [0.05, 0.01]], index=ids, columns=ids)
    with pytest.raises(ValueError, match=r"Cauchy-Schwarz|positive semi-definite"):
        FactorCovarianceMatrix.from_dataframe(indefinite)


def test_factor_covariance_constructor_checks_the_labels_of_a_frame() -> None:
    ids = ["rates", "credit"]
    values = [[0.04, -0.005], [-0.005, 0.01]]
    frame = pd.DataFrame(values, index=ids, columns=ids)
    assert FactorCovarianceMatrix(ids, frame) == FactorCovarianceMatrix(ids, values)
    assert FactorCovarianceMatrix(ids, pd.DataFrame(values)) == FactorCovarianceMatrix(ids, values)
    with pytest.raises(ValueError, match="data rows are labelled"):
        FactorCovarianceMatrix(ids, frame.sort_index().sort_index(axis=1))


def test_factor_covariance_lookups_reject_an_unknown_factor() -> None:
    matrix = FactorCovarianceMatrix(["rates", "cash"], [[0.04, 0.0], [0.0, 0.0]])
    for lookup in (
        lambda: matrix.variance(factor_id="Rates"),
        lambda: matrix.covariance(lhs="Rates", rhs="cash"),
        lambda: matrix.covariance(lhs="cash", rhs="Rates"),
        lambda: matrix.correlation(lhs="Rates", rhs="cash"),
        lambda: matrix.correlation(lhs="cash", rhs="Rates"),
    ):
        with pytest.raises(KeyError, match="'Rates'"):
            lookup()
    # A factor the matrix holds may have zero variance, which is no error.
    assert matrix.variance("cash") == 0.0
    assert matrix.covariance("rates", "cash") == 0.0
    # FACTOR-002. Cash has zero standard deviation, so correlation is undefined.
    assert matrix.correlation("rates", "cash") is None
    assert matrix.correlation("cash", "cash") is None
    restored = FactorCovarianceMatrix.from_json(matrix.to_json())
    assert restored.correlation("cash", "rates") is None
    orthogonal = FactorCovarianceMatrix(["rates", "equity"], [[0.04, 0.0], [0.0, 0.09]])
    assert orthogonal.correlation("rates", "equity") == 0.0


def test_covariance_rejects_blank_axis_and_indefinite_active_block() -> None:
    with pytest.raises(ValueError, match="Blank factor id"):
        FactorCovarianceMatrix([" "], [[1.0]])
    # The all-ones eigenvector has eigenvalue 1 + 2r = -2^-52.
    r = -0.5000000000000001
    with pytest.raises(ValueError, match="positive semi-definite"):
        FactorCovarianceMatrix(["A", "B", "C"], [[1.0, r, r], [r, 1.0, r], [r, r, 1.0]])


def test_mixed_unit_covariance_enforces_correlation_bounds() -> None:
    ids = ["index", "rate"]
    matrix = FactorCovarianceMatrix(ids, [[10_000.0, 0.005], [0.005, 1e-8]])
    assert matrix.correlation("index", "rate") == pytest.approx(0.5)
    with pytest.raises(ValueError, match=r"Cauchy-Schwarz|positive semi-definite"):
        FactorCovarianceMatrix(ids, [[10_000.0, 0.02], [0.02, 1e-8]])


def test_credit_calibrator_repr_names_struct_variants() -> None:
    cal = CreditCalibrator({
        "min_bucket_size_per_level": {"per_level": []},
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        "policy": {"dynamic": {"min_history": 12, "overrides": {}}},
        "hierarchy": {"levels": []},
        "vol_model": {"ewma": {"lambda": 0.94}},
        "covariance_strategy": {"ridge": {"alpha": 1.0}},
        "bucket_weighting": "equal",
    })
    rendered = repr(cal)
    assert 'policy="dynamic"' in rendered
    assert 'vol_model="ewma"' in rendered
    assert 'covariance_strategy="ridge"' in rendered
    assert 'bucket_weighting="equal"' in rendered


def test_factor_covariance_from_dataframe_propagates_square_table_errors() -> None:
    import polars as pl
    import pyarrow as pa

    bad_polars = pl.DataFrame({"rates": [0.04, 0.0], "credit": ["bad", "data"]})
    with pytest.raises((ValueError, TypeError)):
        FactorCovarianceMatrix.from_dataframe(bad_polars)

    bad_arrow = pa.table({"rates": [0.04, 0.0], "credit": ["bad", "data"]})
    with pytest.raises((ValueError, TypeError)):
        FactorCovarianceMatrix.from_dataframe(bad_arrow)


def test_ridge_publishes_post_ridge_static_correlation_and_pre_ridge_diagnostic() -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    model = CreditCalibrator(case["config"]).calibrate(case["inputs"])
    assert model.covariance.data == pytest.approx(case["annual"], abs=1e-12)
    assert model.static_correlation["data"][0][1] == pytest.approx(case["post_ridge_correlation"], abs=1e-13)
    pre = model.diagnostics["covariance"]["pre_ridge_correlation"]
    assert pre["data"][0][1] == pytest.approx(case["pre_ridge_correlation"], abs=1e-13)
    restored = CreditFactorModel.from_json(model.to_json())
    assert FactorCovarianceForecast(restored).covariance_at(0.25).data == pytest.approx(case["quarter"], abs=1e-12)


@pytest.mark.parametrize("change", ["input_id", "calendar_id", "inputs", "loading", "source"])
def test_credit_replay_rejects_tampered_evidence(change: str) -> None:
    case = json.loads(_CREDIT_CASES.read_text())
    model = CreditCalibrator(case["config"]).calibrate(case["inputs"])
    payload = json.loads(model.to_json())
    source = payload["source"]["calibrated_v1"]
    assert source["inputs"]["history_panel"] == case["inputs"]["history_panel"]
    if change == "loading":
        payload["issuer_betas"][0]["loadings"][0]["source"] = "fitted"
    elif change == "source":
        payload["source"] = "supplied"
    elif change == "inputs":
        source["inputs"]["history_panel"]["spreads"]["ISSUER-A"][0] = 0.013
    else:
        source[change] = "invalid"
    with pytest.raises(ValueError, match=r"identity|calibrat|loading|matching"):
        CreditFactorModel.from_json(json.dumps(payload))


@pytest.mark.parametrize(
    "field", ["source", "inputs", "config", "input_id", "calendar_id", "loadings", "adder_vol_source"]
)
@pytest.mark.parametrize("omit", [False, True])
def test_calibrated_credit_requires_evidence_fields(field: str, omit: bool) -> None:
    canonical = _CREDIT_CASES.parent / "canonical" / "credit_factor_model.json"
    model = json.loads(canonical.read_text())
    if field == "source":
        target = model
    elif field in {"loadings", "adder_vol_source"}:
        target = model["issuer_betas"][0]
    else:
        target = model["source"]["calibrated_v1"]
    if omit:
        del target[field]
    else:
        target[field] = None
    with pytest.raises(ValueError, match="invalid CreditFactorModel JSON"):
        CreditFactorModel.from_json(json.dumps(model))


def test_constant_changes_ewma_vs_sample_and_repair_validation() -> None:
    const_inputs = {
        "history_panel": {
            "observation_cut": "close",
            "dates": ["2024-01-31", "2024-02-29", "2024-03-31"],
            "spreads": {"A": [0.0100, 0.0103, 0.0106], "B": [0.0120, 0.0123, 0.0126]},
        },
        "issuer_tags": {"tags": {"A": {"rating": "IG"}, "B": {"rating": "IG"}}},
        "generic_factor": {
            "observation_cut": "close",
            "spec": {"name": "CDX", "series_id": "cdx"},
            "values": [0.0080, 0.0082, 0.0084],
        },
        "as_of": "2024-03-31",
        "as_of_spreads": {"A": 0.0106, "B": 0.0126},
        "idiosyncratic_overrides": {},
    }

    sample_diag = CreditCalibrator({
        "policy": "globally_off",
        "vol_model": "sample",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        "hierarchy": {"levels": ["rating"]},
        "min_bucket_size_per_level": {"per_level": [1]},
        "covariance_strategy": "diagonal",
        "bucket_weighting": "equal",
    }).calibrate(const_inputs)
    assert sample_diag.covariance.data[0] == 0.0
    assert sample_diag.static_correlation["data"][0][0] is None

    ewma_diag = CreditCalibrator({
        "policy": "globally_off",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
        "hierarchy": {"levels": ["rating"]},
        "min_bucket_size_per_level": {"per_level": [1]},
        "vol_model": {"ewma": {"lambda": 0.94}},
        "covariance_strategy": "diagonal",
        "bucket_weighting": "equal",
    }).calibrate(const_inputs)
    assert ewma_diag.covariance.data[0] == pytest.approx(48.0, abs=1e-12)
    assert ewma_diag.static_correlation["data"][0][0] == 1.0

    with pytest.raises(ValueError, match="Pearson"):
        CreditCalibrator({
            "policy": "globally_off",
            "beta_shrinkage": "none",
            "use_returns_or_levels": "returns",
            "panel_frequency": "monthly",
            "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": 0.25},
            "hierarchy": {"levels": ["rating"]},
            "min_bucket_size_per_level": {"per_level": [1]},
            "vol_model": {"ewma": {"lambda": 0.94}},
            "covariance_strategy": "full_sample_repaired",
            "bucket_weighting": "equal",
        }).calibrate(const_inputs)

    with pytest.raises(ValueError, match="max_distance"):
        CreditCalibrator({
            "policy": "globally_off",
            "hierarchy": {"levels": []},
            "min_bucket_size_per_level": {"per_level": []},
            "vol_model": "sample",
            "covariance_strategy": "full_sample_repaired",
            "beta_shrinkage": "none",
            "use_returns_or_levels": "returns",
            "panel_frequency": "monthly",
            "bucket_weighting": "dts",
            "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": -0.01},
        }).calibrate(const_inputs)

    doc = json.loads(_calibrate().to_json())
    doc["static_correlation"]["data"][0][1] = 0.999
    doc["static_correlation"]["data"][1][0] = 0.999
    with pytest.raises(ValueError, match="static_correlation"):
        CreditFactorModel.from_json(json.dumps(doc))

    doc2 = json.loads(_calibrate().to_json())
    doc2["diagnostics"]["covariance"]["repair_applied"] = True
    doc2["diagnostics"]["covariance"]["repair_distance"] = 0.5
    doc2["diagnostics"]["covariance"]["max_repair_distance"] = 0.25
    with pytest.raises(ValueError, match="max_repair_distance"):
        CreditFactorModel.from_json(json.dumps(doc2))
