"""Liquidity binding behavior."""

import json
import math
import pickle
import sys

import pytest

from finstack_quant.models.liquidity import (
    AlmgrenChrissModel,
    ExecutionTrajectory,
    ImpactEstimate,
    KyleLambdaModel,
    LiquidationHorizon,
    LiquidityProfile,
    LvarBangiaScalar,
    TradeParams,
    amihud_illiquidity,
    days_to_liquidate,
    kyle_volume_proxy,
    liquidity_tier,
    lvar_bangia,
    roll_effective_spread,
)


def test_liquidity_rejects_boolean_controls_and_observations() -> None:
    import numpy as np

    model = AlmgrenChrissModel(0.0, 1.0, 1.0)
    trade = TradeParams(100, 1, 0.03, 10)
    for call in (
        lambda: TradeParams(True, 1, 0.03, 10),
        lambda: TradeParams(100, True, 0.03, 10),
        lambda: TradeParams(100, 1, False, 10),
        lambda: TradeParams(100, 1, 0.03, True),
        lambda: AlmgrenChrissModel(False, 1, 1),
        lambda: AlmgrenChrissModel(0, True, 1),
        lambda: AlmgrenChrissModel(0, 1, True),
        lambda: model.optimal_trajectory(trade, 4, False),
        lambda: KyleLambdaModel(True),
        lambda: lvar_bangia(-1, 100, True),
        lambda: days_to_liquidate(200, 100, np.bool_(True)),
        lambda: liquidity_tier(3, (True, 5, 20, 60)),
        lambda: roll_effective_spread([False, True]),
        lambda: roll_effective_spread(np.array([False, True])),
        lambda: amihud_illiquidity([0.01], [True]),
        lambda: kyle_volume_proxy([0.01], [True], 100),
    ):
        with pytest.raises(TypeError):
            call()


def test_almgren_chriss_model_returns_typed_estimate() -> None:
    """The Python projection exposes the canonical ``ImpactEstimate`` fields."""
    model = AlmgrenChrissModel(0.0, 0.00002, 0.5)
    result = model.estimate_cost(TradeParams(10_000.0, 1.0, 0.02, 100.0))

    assert isinstance(result, ImpactEstimate)
    assert result.to_series().index == [
        "permanent_impact",
        "temporary_impact",
        "total_cost",
        "cost_bp",
        "execution_risk",
    ]
    assert result.to_pandas().shape == (1, 5)
    assert result.to_arrow().num_rows == 1
    # Uniform one-day liquidation, square-root temporary impact, USD 1m trade.
    assert result.permanent_impact == 0.0
    assert result.temporary_impact == pytest.approx(20.0, abs=1e-12)
    assert result.total_cost == pytest.approx(20.0, abs=1e-12)
    assert result.cost_bp == pytest.approx(0.2, abs=1e-12)
    assert result.execution_risk == pytest.approx(11547.005383792515, abs=1e-10)


def test_lvar_bangia_returns_typed_scalar() -> None:
    """``lvar_bangia`` returns the typed Rust result with pandas exits."""
    result = lvar_bangia(-100.0, 1_000_000.0, 0.01)

    with pytest.raises(TypeError):
        lvar_bangia(-100.0, 0.02, 0.01, 0.99, 500.0)
    assert isinstance(result, LvarBangiaScalar)
    # Bangia half-spread charge at 1% stressed spread on USD 1m.
    assert result.var == -100.0
    assert result.spread_cost == 5000.0
    assert result.lvar == -5100.0
    assert result.lvar_ratio == 51.0
    assert result.to_pandas().columns.tolist() == ["var", "spread_cost", "lvar", "lvar_ratio"]


@pytest.mark.parametrize("zero", [0.0, -0.0])
def test_lvar_zero_ratio_survives_all_exits(zero: float) -> None:
    result = lvar_bangia(zero, 100.0, 0.02)
    assert result.lvar_ratio is None
    assert result.lvar == -1.0
    assert json.loads(result.to_json())["lvar_ratio"] is None
    assert result.to_series()["lvar_ratio"] is None
    assert result.to_arrow().to_dict()["lvar_ratio"] == [None]
    assert result.to_pandas()["lvar_ratio"].isna().all()


def test_tiny_nonzero_var_has_a_checked_ratio() -> None:
    tiny = lvar_bangia(-1e-16, 1.0, 2e-16)
    assert tiny.lvar_ratio == 2.0
    assert tiny.to_series()["lvar_ratio"] == 2.0
    with pytest.raises(RuntimeError):
        lvar_bangia(-5e-324, 100.0, 0.02)


def test_liquidity_cancelling_scales_preserve_finite_results() -> None:
    maximum = sys.float_info.max
    assert kyle_volume_proxy([maximum], [3.0], 3.0) == maximum
    trade = TradeParams(5.0, 3.0, 1.0, 3.5953862697246315e307)
    assert KyleLambdaModel(0.0).estimate_cost(trade).execution_risk == maximum
    linear = AlmgrenChrissModel(0.0, maximum, 1.0)
    assert linear.estimate_cost(TradeParams(23.0, 529.0, 0.0, maximum)).total_cost == maximum


def test_kyle_volume_proxy_uses_reference_price() -> None:
    """Kyle lambda is calibrated in price space with ``(returns, volumes)`` order."""
    assert kyle_volume_proxy([0.01, -0.02], [100.0, 200.0], 50.0) == pytest.approx(0.005)
    with pytest.raises(ValueError, match="reference price"):
        kyle_volume_proxy([0.01], [100.0], 0.0)


def test_liquidity_tier_accepts_custom_thresholds() -> None:
    # Same cases as finstack-quant-wasm/tests/facade/models_liquidity.test.mjs:
    # the Rust `liquidity_tier` owns the thresholds rule for both hosts.
    assert liquidity_tier(3.0, (1.0, 5.0, 20.0, 60.0)) == "tier2"
    assert liquidity_tier(3.0, (0.5, 2.0, 10.0, 30.0)) == "tier3"
    assert liquidity_tier(12.0, (1.0, 2.0, 3.0, 4.0)) == "tier5"
    with pytest.raises(ValueError, match="greater than the prior threshold"):
        liquidity_tier(3.0, (5.0, 2.0, 10.0, 30.0))
    for bad in ((-1.0, 0.0, 1.0, 2.0), (0.0, 1.0, 2.0, 3.0), (1.0, float("nan"), 2.0, 3.0)):
        with pytest.raises(ValueError, match="must be finite and positive"):
            liquidity_tier(3.0, bad)


def test_impact_models_round_trip_and_trade() -> None:
    profile = LiquidityProfile(
        instrument_id="ACME",
        bid=99.95,
        ask=100.05,
        avg_daily_volume=1_000_000.0,
        observation_days=20,
        spread_volatility={"kind": "absolute", "value": 0.02},
    )
    assert profile.spread == pytest.approx(0.1)
    assert profile.mid == 100.0
    assert profile.relative_spread_volatility == 0.0002
    assert LiquidityProfile.from_json(profile.to_json()) == profile

    params = TradeParams(10_000.0, 2.0, 0.02, 100.0)
    assert params.reference_price == 100.0

    kyle = KyleLambdaModel(kyle_volume_proxy([0.01], [10_000.0], 100.0))
    assert kyle.lambda_ == pytest.approx(0.0001)
    assert kyle.estimate_cost(params).total_cost == pytest.approx(5000.0)
    trajectory = kyle.uniform_trajectory(params, 4)
    frame = trajectory.to_pandas()
    assert frame.columns.tolist() == ["t", "holdings", "trade"]
    assert len(frame) == 5
    assert trajectory.remaining[-1] == 0.0

    model = AlmgrenChrissModel(1e-7, 0.002, math.nextafter(1.0, 0.0))
    assert model.estimate_cost(params).total_cost > 0.0
    assert AlmgrenChrissModel.from_json(model.to_json()) == model
    with pytest.raises(ValueError, match="delta = 1"):
        model.optimal_trajectory(params, 4, 1e-6)


def test_liquidity_moved_without_portfolio_aliases() -> None:
    """Liquidity APIs exist only under the models-owned namespace."""
    from finstack_quant import portfolio

    assert not hasattr(portfolio, "AlmgrenChrissModel")
    assert not hasattr(portfolio, "kyle_volume_proxy")


def test_profile_capacity_roll_and_unavailable_results() -> None:
    tiny = days_to_liquidate(5e-324, 5e-324, 0.5)
    assert (tiny.kind, tiny.days) == ("finite", 2.0)
    blocked = days_to_liquidate(1.0, 0.0, 1.0)
    assert (blocked.kind, blocked.days) == ("no_capacity", None)
    assert json.loads(blocked.to_json()) == {"kind": "no_capacity"}
    assert roll_effective_spread([0.0, 1e-200]) == 1e-200
    assert roll_effective_spread([0.0, 0.0]) is None
    with pytest.raises(ValueError, match="participation_rate"):
        days_to_liquidate(0.0, 0.0, 2.0)
    with pytest.raises(ValueError, match="returns"):
        roll_effective_spread([-1.0])
    result = KyleLambdaModel(2.0).estimate_cost(TradeParams(0.0, 1.0, 0.0, 50.0))
    assert result.cost_bp is None
    assert json.loads(result.to_json())["cost_bp"] is None
    assert result.to_arrow().to_dict()["cost_bp"] == [None]
    assert result.to_series()["cost_bp"] is None


def test_computed_liquidity_outputs_cannot_be_restored_independently() -> None:
    model = KyleLambdaModel(0.01)
    trade = TradeParams(10.0, 1.0, 0.02, 50.0)
    results = (
        model.estimate_cost(trade),
        model.uniform_trajectory(trade, 2),
        lvar_bangia(-1.0, 10.0, 0.01),
        days_to_liquidate(1_000.0, 10_000.0, 0.1),
    )
    classes = (ImpactEstimate, ExecutionTrajectory, LvarBangiaScalar, LiquidationHorizon)
    for result, cls in zip(results, classes, strict=True):
        assert type(result) is cls
        assert not hasattr(cls, "from_json")
        with pytest.raises(TypeError, match="cannot pickle"):
            pickle.dumps(result)


@pytest.mark.parametrize("bad", [math.nan, math.inf, -math.inf])
def test_nonfinite_trade_inputs_fail_at_authoring_and_restoration(bad: float) -> None:
    fields = {"quantity": 1.0, "horizon_days": 1.0, "daily_volatility": 0.0, "reference_price": 100.0}
    for name in fields:
        invalid = fields | {name: bad}
        with pytest.raises(ValueError, match=name):
            TradeParams(**invalid)
        # Reject both a nonstandard numeric token and the null emitted by some encoders.
        for value in (bad, None):
            with pytest.raises(ValueError, match="invalid TradeParams JSON"):
                TradeParams.from_json(json.dumps(fields | {name: value}))

    with pytest.raises(ValueError, match="returns"):
        roll_effective_spread([0.0, bad])
    with pytest.raises(ValueError, match="return"):
        amihud_illiquidity([bad], [100.0])
    with pytest.raises(ValueError, match="volume"):
        kyle_volume_proxy([0.01], [bad], 100.0)


def test_trade_round_trips_keep_explicit_price_and_execution_costs() -> None:
    trade = TradeParams(-1000.0, 4.0, 0.02, 50.0)
    restored = pickle.loads(pickle.dumps(trade))  # noqa: S301
    model = AlmgrenChrissModel(0.001, 0.02, 1.0)
    estimate = model.estimate_cost(trade)
    for copy in (restored, TradeParams.from_json(trade.to_json())):
        assert copy.to_json() == trade.to_json()
        assert copy.reference_price == 50.0
        assert model.estimate_cost(copy) == estimate


def test_trade_and_execution_admission() -> None:
    trade = TradeParams(-1000.0, 4.0, 0.02, 50.0)
    for bad in ({"reference_price": None}, {"reference_price": -1}, {"profile": {}}):
        with pytest.raises(ValueError, match="invalid TradeParams JSON"):
            TradeParams.from_json(json.dumps(json.loads(trade.to_json()) | bad))
    kyle = KyleLambdaModel(2.0)
    ac = AlmgrenChrissModel(0.001, 0.02, 1.0)
    assert ac.optimal_trajectory(trade, 2, 0.005).expected_cost == pytest.approx(6119.328971)
    assert kyle.estimate_cost(TradeParams(1e154, 1.0, 0.0, 1e155)).total_cost == 1e308
    for n in (2**64 - 1, 2**32 - 1, 100_000_000):
        with pytest.raises((ValueError, OverflowError)):
            kyle.uniform_trajectory(trade, n)
        with pytest.raises((ValueError, OverflowError)):
            ac.optimal_trajectory(trade, n, 0.0)
    with pytest.raises(TypeError):
        kyle.uniform_trajectory(trade, True)
    with pytest.raises(RuntimeError):
        ac.optimal_trajectory(TradeParams(1.0, 5e-324, 0.0, 1.0), 2, 0.0)
