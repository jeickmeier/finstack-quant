"""Closed-form and SABR behaviour owned by Rust (WASM-audit slice S15).

The same cases are asserted for WASM in
``finstack-quant-wasm/tests/facade/models_rust_owned.test.mjs``.
"""

from __future__ import annotations

import json
import math
import pickle

import pytest

from finstack_quant.models import (
    BsGreeks,
    ForwardGreeks,
    HestonParams,
    OptionCalculationResult,
    OptionContractParams,
    bachelier_greeks,
    bachelier_price,
    black76_greeks,
    black76_price,
    black_shifted_price,
    black_shifted_vega,
    bs_greeks,
    bs_price,
    heston_price,
    option_calculation,
)
from finstack_quant.models.monte_carlo import price_heston
from finstack_quant.models.volatility import SabrCalibrator, SabrParameters, SabrSmile


@pytest.mark.parametrize("df", [0.0, -0.95])
def test_black76_price_rejects_non_positive_df_like_its_inverse(df: float) -> None:
    with pytest.raises(ValueError, match="Invalid Black-76 df: must be finite and positive"):
        black76_price(100.0, 100.0, df, 0.2, 1.0, True)
    with pytest.raises(ValueError, match="implied vol requires positive forward, strike, df"):
        option_calculation({
            "model": {"kind": "black76", "forward": 100.0, "strike": 100.0, "df": df, "expiry": 1.0, "is_call": True},
            "solve": {"kind": "implied_vol", "price": 7.5},
        })


def test_forward_kernels_reject_out_of_domain_inputs() -> None:
    with pytest.raises(ValueError, match="Invalid Black-76 vol: must be finite and non-negative"):
        black76_price(100.0, 100.0, 0.95, -0.2, 1.0, True)
    with pytest.raises(ValueError, match="Invalid Bachelier normal_vol: must be finite and non-negative"):
        bachelier_price(0.03, 0.03, -0.0075, 1.0, True)
    with pytest.raises(ValueError, match=r"Invalid shifted Black strike \+ shift: must be finite and positive"):
        black_shifted_price(-0.005, -0.02, 0.25, 1.0, 0.01, False)
    with pytest.raises(ValueError, match=r"Invalid shifted Black forward \+ shift: must be finite and positive"):
        black_shifted_vega(-0.02, 0.01, 0.25, 1.0, 0.01)


def test_forward_greeks_is_typed_with_pandas_exits() -> None:
    g = black76_greeks(100.0, 100.0, 0.2, 1.0, False)
    assert isinstance(g, ForwardGreeks)
    assert -0.5 < g.delta < -0.4
    assert g.to_series().index == ["delta", "gamma", "vega"]
    assert list(g.to_pandas().columns) == ["delta", "gamma", "vega"]
    assert g.to_arrow().column_names() == ["delta", "gamma", "vega"]
    assert ForwardGreeks.from_json(g.to_json()) == g
    assert pickle.loads(pickle.dumps(g)) == g  # noqa: S301
    n = bachelier_greeks(0.03, 0.03, 0.0075, 1.0, True)
    assert n.delta == pytest.approx(0.5)
    with pytest.raises(ValueError, match="vega"):
        ForwardGreeks.from_json('{"delta": 1.0, "gamma": 0.0}')


def test_heston_price_dispatches_put_through_rust() -> None:
    market = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.02,
        "time_to_expiry": 1.0,
    }
    dynamics = HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7)
    assert dynamics.satisfies_feller()
    assert HestonParams.from_json(dynamics.to_json()) == dynamics
    call_contract = OptionContractParams(**market, option_type="call")
    call = heston_price(call_contract, dynamics)
    put = heston_price({**market, "option_type": "put"}, HestonParams.from_json(dynamics.to_json()))
    parity = call - put - (100.0 * math.exp(-0.02) - 100.0 * math.exp(-0.05))
    assert abs(parity) < 1e-8
    with pytest.raises(ValueError, match="option_type"):
        heston_price(market, dynamics)
    expired = {**market, "spot": 2.0**54, "strike": 1.0, "time_to_expiry": 0.0, "option_type": "put"}
    assert heston_price(expired, dynamics) == 0.0
    with pytest.raises(RuntimeError, match="cutoff"):
        heston_price({**market, "time_to_expiry": 1e-100, "option_type": "call"}, dynamics)


def test_heston_prices_zero_opening_variance_and_zero_vol_of_vol() -> None:
    contract = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.02,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    dynamics = HestonParams(v0=0.0, kappa=2.0, theta=0.04, vol_of_vol=0.0, rho=-0.7)
    volatility = math.sqrt(0.04 * (1.0 + math.expm1(-2.0) / 2.0))
    expected = bs_price({**contract, "volatility": volatility})
    assert heston_price(contract, dynamics) == pytest.approx(expected, abs=1e-12)
    with pytest.raises(ValueError, match="time_grid"):
        price_heston(contract, dynamics, {"num_paths": 4096})
    grid = {"type": "times", "times": [0.0, 1.0]}
    estimate = price_heston(contract, dynamics, {"num_paths": 4096, "time_grid": grid, "seed": "7"})
    assert abs(estimate.mean.amount - expected) < 5 * estimate.stderr


@pytest.mark.parametrize("vol_of_vol", [1e-5, 1e-100])
def test_one_step_heston_recovers_forward_at_tiny_vol_of_vol(vol_of_vol: float) -> None:
    market = {"spot": 100.0, "strike": 100.0, "rate": 0.0, "dividend_yield": 0.0, "time_to_expiry": 1.0 / 12.0}
    dynamics = HestonParams(v0=0.09, kappa=2.0, theta=0.01, vol_of_vol=vol_of_vol, rho=-0.7)
    grid = {"type": "uniform", "expiry": market["time_to_expiry"], "num_steps": 1}
    call, put = (
        price_heston({**market, "option_type": side}, dynamics, {"num_paths": 8192, "time_grid": grid, "seed": "7"})
        for side in ("call", "put")
    )
    assert abs(call.mean.amount - put.mean.amount) <= 5 * (call.stderr + put.stderr)


def test_sabr_smile_single_strike_and_arbitrage_verdict_come_from_rust() -> None:
    smile = SabrSmile(SabrParameters(0.2, 0.5, 0.3, -0.2), 100.0, 1.0, "black_lognormal")
    strikes = [80.0, 90.0, 100.0, 110.0, 120.0]
    assert [smile.implied_vol(k) for k in strikes] == smile.generate_smile(strikes)
    report = smile.validate_no_arbitrage(strikes, 0.0)
    assert report.status == "passed"
    assert report.violations == []
    assert report.vol_surface_id == "sabr-smile"
    with pytest.raises(TypeError):
        smile.validate_no_arbitrage(strikes)  # type: ignore[call-arg]


@pytest.mark.parametrize("shift", ["auto", "AUTO", True])
def test_sabr_with_shift_rejects_strings_and_booleans(shift: object) -> None:
    with pytest.raises(TypeError, match="shift"):
        SabrCalibrator().with_shift(shift)  # type: ignore[arg-type]


BLACK_SCHOLES = {
    "kind": "black_scholes",
    "spot": 100.0,
    "strike": 105.0,
    "rate": 0.03,
    "div_yield": 0.01,
    "expiry": 0.75,
    "is_call": False,
}


def test_option_calculation_price_solve_matches_the_kernels() -> None:
    result = option_calculation({"model": BLACK_SCHOLES, "solve": {"kind": "price", "vol": 0.25}})
    assert result.price == bs_price({
        "spot": 100.0,
        "strike": 105.0,
        "rate": 0.03,
        "dividend_yield": 0.01,
        "volatility": 0.25,
        "time_to_expiry": 0.75,
        "option_type": "put",
    })
    assert result.implied_vol == 0.25
    assert isinstance(result.greeks, BsGreeks)
    assert result.greeks == bs_greeks({
        "spot": 100.0,
        "strike": 105.0,
        "rate": 0.03,
        "dividend_yield": 0.01,
        "volatility": 0.25,
        "time_to_expiry": 0.75,
        "option_type": "put",
    })


@pytest.mark.parametrize(
    ("model", "vol"),
    [
        (BLACK_SCHOLES, 0.25),
        ({"kind": "black76", "forward": 0.04, "strike": 0.035, "df": 0.97, "expiry": 2.0, "is_call": True}, 0.3),
        ({"kind": "bachelier", "forward": -0.002, "strike": 0.001, "expiry": 1.5, "is_call": True}, 0.006),
    ],
)
def test_option_calculation_implied_vol_inverts_each_model(model: dict[str, object], vol: float) -> None:
    priced = option_calculation({"model": model, "solve": {"kind": "price", "vol": vol}})
    solved = option_calculation({"model": model, "solve": {"kind": "implied_vol", "price": priced.price}})
    assert solved.implied_vol == pytest.approx(vol, abs=1e-7)
    assert solved.price == priced.price
    if model["kind"] != "black_scholes":
        assert isinstance(solved.greeks, ForwardGreeks)


def test_option_calculation_result_round_trips_and_rejects_bad_requests() -> None:
    result = option_calculation({"model": BLACK_SCHOLES, "solve": {"kind": "price", "vol": 0.25}})
    assert OptionCalculationResult.from_json(result.to_json()) == result
    assert pickle.loads(pickle.dumps(result)) == result  # noqa: S301 - trusted in-process round trip
    with pytest.raises(ValueError, match="unknown field"):
        option_calculation({"model": {**BLACK_SCHOLES, "forward": 1.0}, "solve": {"kind": "price", "vol": 0.25}})
    with pytest.raises(ValueError, match="intrinsic"):
        option_calculation({
            "model": {**BLACK_SCHOLES, "spot": 120.0, "is_call": True},
            "solve": {"kind": "implied_vol", "price": 1.0},
        })


def test_zero_volatility_composite_retains_intrinsic_with_explicit_null_greeks() -> None:
    request = {
        "model": {"kind": "black76", "forward": 105.0, "strike": 100.0, "expiry": 1.0, "df": 0.95, "is_call": True},
        "solve": {"kind": "price", "vol": 0.0},
    }
    result = option_calculation(request)
    assert result.price == pytest.approx(4.75)
    assert result.greeks is None
    assert json.loads(result.to_json())["greeks"] is None
