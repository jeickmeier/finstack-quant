"""Tests for Merton structural credit Python bindings."""

from __future__ import annotations

import datetime

import pytest

from finstack_quant.models.credit import (
    AssetDynamics,
    MertonBarrierType,
    MertonModel,
)


def test_from_equity_recovers_known_values() -> None:
    known = MertonModel(100.0, 0.20, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    # Independent NormalDist terminal call value and asset-to-equity elasticity.
    equity, equity_vol = 24.58883544392775, 0.755332561220793
    assert known.implied_equity(1.0) == pytest.approx((equity, equity_vol), abs=1e-12)
    calibrated = MertonModel.from_equity(
        equity, equity_vol, 80.0, 0.05, 0.0, 1.0, {"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11}
    )[0]
    assert abs(calibrated.asset_value - 100.0) < 0.5
    assert abs(calibrated.asset_vol - 0.20) < 0.05


def test_implied_equity_rejects_non_positive_horizon() -> None:
    model = MertonModel(100.0, 0.20, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    with pytest.raises(ValueError, match="horizon must be > 0"):
        model.implied_equity(0.0)


def test_first_passage_equity_at_default_is_unavailable() -> None:
    model = MertonModel(
        100.0,
        0.20,
        100.0,
        0.0,
        barrier_type=MertonBarrierType.first_passage(0.0),
        payout_rate=0.0,
        dynamics=AssetDynamics.geometric_brownian(),
    )
    assert model.default_probability(1.0) == 1.0
    with pytest.raises(ValueError, match="terminal default barrier"):
        model.implied_equity(1.0)


def test_from_equity_rejects_invalid_inputs() -> None:
    with pytest.raises(ValueError, match="must be positive"):
        MertonModel.from_equity(
            0.0, 0.30, 80.0, 0.05, 0.0, 1.0, {"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11}
        )
    with pytest.raises(ValueError, match="must be non-negative"):
        MertonModel.from_equity(
            25.0, -0.30, 80.0, 0.05, 0.0, 1.0, {"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11}
        )


def test_from_cds_proxy_spread_and_from_target_pd_smoke() -> None:
    from_cds, residual = MertonModel.from_cds_proxy_spread({
        "quote_bp": 200.0,
        "quote_tolerance_bp": 1e-08,
        "debt_barrier": 80.0,
        "asset_value": 100.0,
        "recovery": 0.4,
        "risk_free_rate": 0.05,
        "payout_rate": 0.0,
        "maturity": 5.0,
        "intervals": 20,
        "bracket": [0.15, 0.4],
        "vol_tolerance": 1e-13,
        "max_iterations": 100,
    })
    assert abs(residual) <= 1e-8
    assert from_cds.asset_value == 100.0
    # NormalDist terminal survival, quarterly ACT/360 premium and mid-period
    # defaults. Offline bisection with a 200 bp target, allowing solver error.
    assert from_cds.asset_vol == pytest.approx(0.16891286205864264, abs=1e-6)
    assert from_cds.default_probability(5.0) == pytest.approx(0.14369962619984153, abs=1e-6)
    assert from_cds.cds_proxy_spread(5.0, 0.40, 20, "terminal_proxy") == pytest.approx(0.02, abs=1e-6)

    from_pd = MertonModel.from_target_pd(
        100.0, 0.25, 0.05, 0.0, 0.05, 1.0, {"measure": "risk_neutral", "log_tail_tolerance": 1e-11}
    )[0]
    assert abs(from_pd.default_probability(1.0) - 0.05) < 1e-4


def test_from_target_pd_payout_rate_lowers_the_calibrated_barrier() -> None:
    no_payout = MertonModel.from_target_pd(
        100.0, 0.25, 0.05, 0.0, 0.05, 1.0, {"measure": "risk_neutral", "log_tail_tolerance": 1e-11}
    )[0]
    with_payout = MertonModel.from_target_pd(
        100.0, 0.25, 0.05, 0.03, 0.05, 1.0, {"measure": "risk_neutral", "log_tail_tolerance": 1e-11}
    )[0]
    assert no_payout.debt_barrier == pytest.approx(67.53910606625176, abs=1e-5)
    assert with_payout.debt_barrier == pytest.approx(65.54302382185297, abs=1e-5)
    assert with_payout.default_probability(1.0) == pytest.approx(0.05, abs=1e-4)


def test_physical_measure_default_probability_is_below_the_risk_neutral_one() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    assert model.distance_to_default_with_drift(0.05, 1.0) == pytest.approx(0.9675742052568389, abs=1e-12)
    assert model.distance_to_default(1.0) == pytest.approx(0.9675742052568389, abs=1e-12)
    assert model.default_probability_with_drift(0.12, 1.0) == pytest.approx(0.10609351484881084, abs=1e-12)
    assert model.default_probability(1.0) == pytest.approx(0.16662853244597006, abs=1e-12)


def test_kmv_default_point_is_short_term_plus_half_long_term_debt() -> None:
    assert MertonModel.kmv_default_point(40.0, 60.0) == pytest.approx(70.0)
    with pytest.raises(ValueError, match="short_term_debt must be finite and >= 0"):
        MertonModel.kmv_default_point(-1.0, 60.0)


def test_debt_spread_is_below_the_exogenous_recovery_spread() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    # QuantLib terminal put versus an exogenous 40% recovery on default.
    assert model.debt_spread(1.0) == pytest.approx(0.02005386268796095, abs=1e-12)
    assert model.implied_spread(1.0, 0.40) == pytest.approx(0.10533509316718281, abs=1e-12)


def test_zero_coupon_spreads_retain_near_par_loss() -> None:
    model = MertonModel(
        7.538324933661922, 0.2, 1.0, 0.0, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    )
    # Credit record 04; independent 95-digit Decimal put and PD references.
    assert model.debt_spread(1.0) == pytest.approx(1.466402797233999e-25, abs=1e-37)
    assert model.implied_spread(1.0, 0.4) == pytest.approx(4.571911814496338e-24, abs=2e-36)


def test_cds_proxy_spread_exceeds_the_zero_coupon_implied_spread() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    assert model.cds_proxy_spread(5.0, 0.40, 20, "terminal_proxy") == pytest.approx(0.04600256428865312, abs=1e-12)
    assert model.implied_spread(5.0, 0.40) == pytest.approx(0.03756480008763062, abs=1e-12)


def test_constructor_supports_first_passage() -> None:
    model = MertonModel(
        100.0,
        0.25,
        80.0,
        0.05,
        0.0,
        MertonBarrierType.first_passage(0.0),
        AssetDynamics.geometric_brownian(),
    )
    assert isinstance(model.barrier_type, MertonBarrierType)
    assert isinstance(model.dynamics, AssetDynamics)
    terminal = MertonModel(
        100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    )
    assert model.default_probability(1.0) >= terminal.default_probability(1.0)


def test_to_hazard_curve_returns_hazard_curve() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    curve, _ = model.to_hazard_curve(
        "ACME-HZD",
        datetime.date(2024, 1, 15),
        [1.0, 3.0, 5.0],
        0.40,
        "act_365f",
        {"survival_basis": "terminal_proxy"},
    )
    assert curve.id == "ACME-HZD"


def test_to_hazard_curve_accepts_a_day_count_override() -> None:
    model = MertonModel(100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    base_date = datetime.date(2024, 1, 15)
    curve, _ = model.to_hazard_curve(
        "ACME", base_date, [1.0, 5.0], 0.40, "act_360", {"survival_basis": "terminal_proxy"}
    )
    # Five-year Gaussian terminal distribution at 80% debt and 25% asset vol.
    assert model.default_probability(5.0) == pytest.approx(0.28539907351272154, abs=1e-12)
    assert curve.sp(5.0) == pytest.approx(0.7146009264872785, abs=1e-12)
    with pytest.raises(ValueError, match="unknown day-count convention"):
        model.to_hazard_curve(
            "ACME", base_date, [1.0, 5.0], 0.40, "not_a_day_count", {"survival_basis": "terminal_proxy"}
        )


def test_simulate_paths_deterministic_with_seed() -> None:
    model = MertonModel(100.0, 0.20, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    a = model.simulate_paths(10, 60, 5.0, 42, 0, antithetic=False)
    b = model.simulate_paths(10, 60, 5.0, 42, 0, antithetic=False)
    assert a.num_paths == 10
    assert a.num_steps == 60
    assert a.path(0) == b.path(0)
    assert a.get(0, 0) == pytest.approx(100.0)


def test_credit_grades_and_accessors() -> None:
    cg = MertonModel.credit_grades(50.0, 0.30, 40.0, 0.05, 0.10, 0.40)
    assert cg.asset_value > 0.0
    assert cg.debt_barrier > 0.0
    assert 0.0 <= cg.default_probability(1.0) <= 1.0


def test_credit_grades_origin_mass_prices_maturity_recovery_but_not_unconditional_cds() -> None:
    grades = MertonModel.credit_grades(25.0, 0.50, 80.0, 0.04, 0.30, 0.40)
    # Credit record 04 inputs; 65-digit Decimal Gaussian and maturity payoff
    # references, with an absolute tolerance for binary64 rounding.
    assert grades.default_probabilities([0.0, 1e-320]).to_list() == pytest.approx(
        [0.03615177491919228, 0.03615177491919228], abs=1e-15
    )
    assert grades.implied_spread(1.0, 0.60) == pytest.approx(0.04083060683242615, abs=1e-15)
    with pytest.raises(ValueError, match="origin default mass"):
        grades.cds_proxy_spread(1.0, 0.60, 4, "unconditional")
    with pytest.raises(ValueError, match="origin default mass"):
        grades.to_hazard_curve(
            "CG", datetime.date(2026, 3, 1), [1.0], 0.60, "act_365f", {"survival_basis": "unconditional"}
        )
    curve, origin = grades.to_hazard_curve(
        "CG", datetime.date(2026, 3, 1), [1.0], 0.60, "act_365f", {"survival_basis": "alive_conditional"}
    )
    # CREDIT-04 independent Finger worksheet, ten places.
    assert origin == pytest.approx(0.0361517749, abs=5.1e-11)
    assert curve.sp(1.0) == pytest.approx(0.9337355272, abs=5.1e-11)
    with pytest.raises(ValueError, match="finite and non-negative"):
        grades.default_probability(-1.0)


def test_calibration_reports_and_physical_measure() -> None:
    # CREDIT-04 reference case. The pricing probability uses the retained rate.
    model, diagnostics = MertonModel.from_target_pd(
        100.0,
        0.25,
        0.04,
        0.01,
        0.05,
        1.0,
        {"measure": {"physical": {"asset_drift": 0.08}}, "log_tail_tolerance": 1e-11},
    )
    assert diagnostics["measure"] == {"physical": {"asset_drift": 0.08}}
    assert diagnostics["log_tail_error"] == pytest.approx(0.0, abs=1e-11)
    assert model.risk_free_rate == 0.04
    assert abs(model.debt_barrier - 68.90348651299924) < 1e-10
    assert abs(model.default_probability(1.0) - 0.06879130125194344) < 1e-12
    assert abs(model.default_probability_with_drift(0.08, 1.0) - 0.05) < 1e-12
    with pytest.raises(RuntimeError, match="exhausted 3 iterations"):
        MertonModel.from_equity(
            50.0,
            0.4,
            50.0,
            0.03,
            0.0,
            1.0,
            {"max_iterations": 3, "value_rel_tol": 1e-10, "vol_rel_tol": 1e-10},
        )
