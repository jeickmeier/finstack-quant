"""Downstream valuation coverage for Merton Monte Carlo bond pricing."""

from __future__ import annotations

import datetime
from decimal import Decimal
import json
from pathlib import Path
import pickle

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel, ToggleExerciseModel
from finstack_quant.valuations.instruments import (
    BarrierCrossing,
    Bond,
    MertonMcConfig,
    MertonMcResult,
    PikMode,
    PikSchedule,
    price_instrument,
)


def test_pik_inputs_validate_before_pricing_and_restoration() -> None:
    for invalid in (-0.01, float("inf"), float("nan")):
        with pytest.raises(ValueError, match="PIK rates"):
            PikMode.toggle(0.1, invalid)
    with pytest.raises(ValueError, match=r"cash_fraction|fraction|PIK"):
        PikMode.split(Decimal("1.5"))
    with pytest.raises(TypeError):
        PikMode.toggle(False, 0.1)
    with pytest.raises(ValueError, match=r"explicit knot at time 0\.0"):
        PikSchedule.stepped([(1.0, PikMode.pik()), (0.5, PikMode.cash())])
    with pytest.raises(ValueError, match="query time"):
        PikSchedule.uniform(PikMode.cash()).mode_at(float("nan"))
    config = json.loads(
        MertonMcConfig(
            MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()),
            0.4,
            12,
        ).to_json()
    )
    for invalid_schedule in (
        {"uniform": {"toggle": {"cash_rate": -0.1, "pik_rate": 0.1}}},
        {"uniform": {"split": {"cash_fraction": "1.5"}}},
        {"stepped": [[1.0, "pik"], [0.5, "cash"]]},
    ):
        with pytest.raises(ValueError, match="PIK"):
            PikSchedule.from_json(json.dumps(invalid_schedule))
        config["pik_schedule"] = invalid_schedule
        with pytest.raises(ValueError, match="PIK"):
            MertonMcConfig.from_json(json.dumps(config))


def test_merton_mc_config_requires_explicit_recovery() -> None:
    merton = MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    with pytest.raises(TypeError):
        MertonMcConfig(merton)  # type: ignore[call-arg]


@pytest.mark.parametrize("recovery", [0.0, 1.0])
def test_merton_mc_config_accepts_recovery_boundaries(recovery: float) -> None:
    merton = MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    MertonMcConfig(merton, recovery, 12)


def test_merton_mc_config_json_validates_recovery() -> None:
    merton = MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    wire = json.loads(MertonMcConfig(merton, 0.4, 12).to_json())
    wire["recovery_rate"] = 1.5
    with pytest.raises(ValueError, match="recovery_rate"):
        MertonMcConfig.from_json(json.dumps(wire))


def test_merton_mc_bond_price_smoke() -> None:
    merton = MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    config = (
        MertonMcConfig(merton, 0.40, 12)
        .pik_schedule(PikSchedule.uniform(PikMode.pik()))
        .barrier_crossing(BarrierCrossing.DISCRETE)
        .effective_spread_bracket(-0.10, 1.00)
    )
    # The shared input contract declares 64 antithetic groups. Use only the
    # bond input from the parity fixture, and the pinned two-state PVs.
    root = Path(__file__).parents[2]
    inputs = json.loads((root / "finstack-quant-wasm/tests/facade/valuations_parity.json").read_text())
    bond = Bond.from_json(inputs["merton"]["bond"])
    expected = json.loads((root / "finstack-quant/valuations/tests/fixtures/random_path_pins.json").read_text())[
        "merton"
    ]
    result = bond.price_merton_mc(config, 0.04, datetime.date(2024, 1, 15))
    assert result.num_paths == 64
    assert result.clean_price_pct is None
    assert result.dirty_price_pct == pytest.approx(expected["clean_price_pct"], abs=1e-12)  # Issue date
    assert result.expected_shortfall_95 == pytest.approx(expected["expected_shortfall_95"], abs=1e-14)
    assert result.path_statistics.default_rate == expected["default_rate"]
    assert result.path_statistics.defaulted_paths == 16
    assert result.path_statistics.surviving_paths == 112
    assert result.path_statistics.pik_event_count > 0
    assert result.path_statistics.eligible_coupon_event_count >= result.path_statistics.pik_event_count
    assert result.standard_error == pytest.approx(expected["standard_error"], abs=1e-11)
    assert result.effective_spread_bp == pytest.approx(expected["effective_spread_bp"], abs=1e-9)
    assert result.expected_loss == pytest.approx(expected["expected_loss"], abs=1e-14)
    assert result.path_pv_dispersion_fraction == pytest.approx(expected["path_pv_dispersion_fraction"], abs=1e-14)
    assert result.capture is None
    observed = bond.price_merton_mc(config, 0.04, datetime.date(2024, 1, 15), capture={"mode": "all", "payoffs": True})
    assert observed.clean_price_pct == result.clean_price_pct
    assert observed.path_statistics.to_json() == result.path_statistics.to_json()
    paths = observed.capture.paths
    assert paths.is_complete()
    assert observed.num_simulated_paths == result.num_simulated_paths == paths.num_paths_total
    assert observed.to_pandas().num_simulated_paths.iloc[0] == paths.num_paths_total
    assert [factor["name"] for factor in paths.factors] == ["asset_value", "debt", "barrier"]
    outcomes = paths.outcomes_table().to_pandas()
    assert outcomes.path_id.tolist() == list(range(128))
    assert outcomes.loc[outcomes.default_time.notna(), "path_id"].tolist() == expected["default_path_ids"]
    assert outcomes.loc[outcomes.default_time.notna(), "pv"].tolist() == pytest.approx(
        [expected["recovery_pv"]] * 16, abs=1e-11
    )
    assert outcomes.loc[outcomes.default_time.isna(), "pv"].tolist() == pytest.approx(
        [expected["survival_pv"]] * 112, abs=1e-11
    )
    assert paths.path(0)["payoffs"][-1] == paths.path(0)["pv"]
    assert paths.cashflows_table().to_pandas().payment_date.notna().all()
    for value in (result, result.path_statistics, observed):
        restored = pickle.loads(pickle.dumps(value))  # noqa: S301
        assert type(restored) is type(value)
        assert restored.to_json() == value.to_json()


def test_merton_mc_toggle_benchmark_diagnostics() -> None:
    as_of = datetime.date(2025, 1, 15)
    toggle = (
        MertonMcConfig(
            MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()),
            0.4,
            12,
        )
        .pik_schedule(PikSchedule.uniform(PikMode.toggle(0.08, 0.10)))
        .toggle_model(ToggleExerciseModel.threshold("leverage", 0.8, "above"))
    )
    bond = _merton_bond_with_config(toggle, as_of)
    result = bond.price_merton_mc(toggle, 0.04, as_of)
    assert result.expected_loss is result.expected_shortfall_95 is result.effective_spread_bp is None
    wire = json.loads(result.to_json())
    assert wire["expected_shortfall_95"] is None
    assert MertonMcResult.from_json(result.to_json()).expected_shortfall_95 is None
    with pytest.raises(ValueError, match="unexpected_loss"):
        MertonMcResult.from_json(json.dumps({**wire, "unexpected_loss": 0.0}))
    with pytest.raises(ValueError, match="benchmark"):
        toggle.benchmark_pik_schedule(PikSchedule.uniform(PikMode.toggle(0.08, 0.10)))
    malformed = json.loads(toggle.to_json())
    malformed["benchmark_pik_schedule"] = {"uniform": {"toggle": {"cash_rate": 0.08, "pik_rate": 0.10}}}
    with pytest.raises(ValueError, match="benchmark"):
        MertonMcConfig.from_json(json.dumps(malformed))
    elected = toggle.benchmark_pik_schedule(PikSchedule.uniform(PikMode.cash()))
    priced = bond.price_merton_mc(MertonMcConfig.from_json(elected.to_json()), 0.04, as_of)
    assert priced.dirty_price_pct == result.dirty_price_pct
    assert priced.path_pv_dispersion_fraction == result.path_pv_dispersion_fraction
    assert priced.expected_shortfall_95 is not None


def _merton_bond_with_config(config: MertonMcConfig, as_of: datetime.date) -> Bond:
    """A 5-year 8% bond carrying ``config`` as its ``merton_mc`` model configuration."""
    spec = {
        "fixed": {
            "coupon_type": "cash",
            "rate": "0.08",
            "schedule": {
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "following",
                "calendar_id": "weekends_only",
                "stub": "short_front",
                "grid": "natural",
                "payment_lag_days": 0,
                "adjust_accrual_dates": False,
            },
        }
    }
    bond = (
        Bond
        .builder()
        .id("PIK-1")
        .notional(Money(100.0, Currency("USD")))
        .issue_date(as_of)
        .maturity(datetime.date(2030, 1, 15))
        .cashflow_spec(spec)
        .quote_compounding("semi_annual")
        .settlement_convention({"settlement_days": 0, "settlement_calendar_id": "weekends_only"})
        .instrument_pricing_overrides({
            "model_config": {
                "mc_paths": 5000,
                "mc_antithetic": True,
                "mc_seed_scenario": "base",
            }
        })
        .discount_curve_id("USD-OIS")
        .build()
    )
    envelope = json.loads(bond.to_json())
    bond_spec = envelope["instrument"]["spec"]
    bond_spec["merton_mc_config"] = json.loads(config.to_json())
    return Bond.from_json(json.dumps(envelope))


def test_merton_mc_calibration_spec_is_typed_and_round_trips() -> None:
    """VALB-004: the calibration spec is a typed class with explicit solver controls."""
    from finstack_quant.valuations.instruments import MertonMcCalibrationSpec

    spec = MertonMcCalibrationSpec(
        {"z_spread": 0.03}, "asset_vol", low_paths=500, max_iterations=40, tolerance_pv=0.05, bracket=(0.05, 1.0)
    )
    assert spec.target == {"z_spread": 0.03}
    assert spec.parameter == "asset_vol"
    assert (spec.low_paths, spec.max_iterations, spec.tolerance_pv) == (500, 40, 0.05)
    assert spec.bracket == (0.05, 1.0)
    assert spec.seed is None
    assert json.loads(MertonMcCalibrationSpec.from_json(spec.to_json()).to_json()) == json.loads(spec.to_json())
    with pytest.raises(ValueError, match="calibration parameter"):
        MertonMcCalibrationSpec({"z_spread": 0.03}, "leverage", low_paths=500, max_iterations=40, tolerance_pv=0.05)


def test_merton_mc_config_typed_calibration_drives_registry_pricer() -> None:
    """VALB-004: ``MertonMcConfig.calibration`` replaces bond-JSON surgery."""
    from finstack_quant.core.market_data import DiscountCurve, MarketContext
    from finstack_quant.valuations.instruments import MertonMcCalibrationSpec

    as_of = datetime.date(2025, 1, 15)
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            as_of,
            [(0.0, 1.0), (1.0, 0.96), (2.0, 0.92), (5.0, 0.80), (10.0, 0.65)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    base = MertonMcConfig(
        MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()),
        0.40,
        12,
    )
    spec = MertonMcCalibrationSpec(
        {"z_spread": 0.03}, "asset_vol", low_paths=500, max_iterations=40, tolerance_pv=0.05, bracket=(0.05, 1.0)
    )
    calibrated = base.calibration(spec).calibration_validation_tolerance_pv(0.5)
    assert json.loads(calibrated.to_json())["calibration"] == json.loads(spec.to_json())
    assert json.loads(base.to_json())["calibration"] is None
    assert "calibration={<" in repr(calibrated)
    assert "calibration=None" in repr(base)

    plain = price_instrument(_merton_bond_with_config(base, as_of), market, as_of, model="merton_mc")
    solved = price_instrument(_merton_bond_with_config(calibrated, as_of), market, as_of, model="merton_mc")
    measures = json.loads(solved.to_json())["measures"]
    assert measures["calibration_iterations"] > 0
    assert measures["calibrated_asset_vol"] != pytest.approx(0.25)
    assert solved.value.amount != pytest.approx(plain.value.amount)


def test_merton_mc_config_typed_cashflow_dfs_moves_price() -> None:
    """VALB-004: ``MertonMcConfig.cashflow_dfs`` reaches the engine's discounting."""
    as_of = datetime.date(2025, 1, 15)
    base = MertonMcConfig(
        MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()),
        0.40,
        12,
    )
    steep = base.cashflow_dfs([(0.0, 1.0), (1.0, 0.90), (5.0, 0.60)])
    assert json.loads(steep.to_json())["cashflow_dfs"] == [[0.0, 1.0], [1.0, 0.90], [5.0, 0.60]]
    bond = _merton_bond_with_config(base, as_of)
    flat_price = bond.price_merton_mc(base, 0.04, as_of).clean_price_pct
    steep_price = bond.price_merton_mc(steep, 0.04, as_of).clean_price_pct
    # Terminal Merton default probability 0.16064115188229. Discount the ten
    # semiannual USD 4 coupons on Federal Reserve dates, with 40% recovery
    # replacing the last coupon and principal on default. Five standard errors
    # from the independent two-state distribution of 5,000 antithetic pairs.
    assert flat_price == pytest.approx(109.3389788442, abs=0.866)
    assert steep_price == pytest.approx(84.2908777273, abs=0.634)
