"""Host-level checks for canonical models audit fixes."""

import copy
import math
import pickle
import statistics

import pytest

from finstack_quant.models import (
    OptionContractParams,
    bachelier_price,
    black76_price,
    bs_cos_price,
    bs_price,
    merton_jump_cos_price,
    vg_cos_price,
)
from finstack_quant.models.volatility import (
    SabrCalibrator,
    SabrParameters,
    SabrSmile,
    check_local_vol_density_grid,
    check_surface_grid,
    implied_vol_bachelier,
    implied_vol_black,
)


@pytest.mark.parametrize("spot", [math.nan, math.inf, -100.0, 0.0])
def test_checked_black_scholes_raises_for_invalid_spot(spot: float) -> None:
    with pytest.raises(ValueError, match="spot" if math.isfinite(spot) else "finite"):
        bs_price({
            "spot": spot,
            "strike": 100.0,
            "rate": 0.05,
            "dividend_yield": 0.0,
            "volatility": 0.2,
            "time_to_expiry": 1.0,
            "option_type": "call",
        })


def test_cos_and_closed_form_share_the_checked_option_contract() -> None:
    contract = OptionContractParams(
        spot=100.0,
        strike=85.0,
        rate=0.05,
        dividend_yield=0.02,
        time_to_expiry=1.0,
        option_type="call",
    )
    market = contract.with_volatility(0.0)
    assert market.contract() == contract
    expected = 100.0 * math.exp(-0.02) - 85.0 * math.exp(-0.05)
    assert bs_price(market) == pytest.approx(expected, abs=1e-12)
    assert bs_cos_price(market, {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8}) == pytest.approx(
        expected, abs=1e-12
    )
    market_with_vol = contract.with_volatility(0.2)
    assert bs_cos_price(
        market_with_vol, {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8}
    ) == pytest.approx(bs_price(market_with_vol), abs=1e-8)


@pytest.mark.parametrize("strike", [101.0, 102.0])
def test_one_day_merton_refuses_unresolved_window(strike: float) -> None:
    contract = OptionContractParams(
        spot=100.0, strike=strike, rate=0.0, dividend_yield=0.0, time_to_expiry=1.0 / 365.0, option_type="call"
    )
    with pytest.raises(RuntimeError, match="window"):
        merton_jump_cos_price(
            contract, 0.1, -0.2, 0.2, 1.0, {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8}
        )


def test_cos_rejects_zero_terms() -> None:
    with pytest.raises(ValueError, match="initial_terms"):
        bs_cos_price(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "time_to_expiry": 1.0,
                "option_type": "call",
                "volatility": 0.2,
            },
            {"initial_terms": 0, "initial_l": 10.0, "price_abs_tol": 1e-8},
        )


@pytest.mark.parametrize("invalid", [math.nan, math.inf, -100.0, 0.0])
@pytest.mark.parametrize("is_call", [True, False])
def test_cos_invalid_prices_raise_value_error(invalid: float, is_call: bool) -> None:
    # A non-finite float has no JSON form, so the `market` object itself is rejected.
    finite = math.isfinite(invalid)
    with pytest.raises(ValueError, match="spot" if finite else "invalid OptionMarketParams"):
        bs_cos_price(
            {
                "spot": invalid,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "time_to_expiry": 1.0,
                "option_type": "call" if is_call else "put",
                "volatility": 0.2,
            },
            {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8},
        )
    with pytest.raises(ValueError, match="strike" if finite else "invalid OptionMarketParams"):
        bs_cos_price(
            {
                "spot": 100.0,
                "strike": invalid,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "time_to_expiry": 1.0,
                "option_type": "call" if is_call else "put",
                "volatility": 0.2,
            },
            {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8},
        )


def test_cos_rejects_invalid_process_parameters() -> None:
    with pytest.raises(ValueError, match="sigma"):
        vg_cos_price(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            -0.2,
            -0.1,
            0.2,
            {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8},
        )
    with pytest.raises(ValueError, match="lambda"):
        merton_jump_cos_price(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            0.2,
            -0.1,
            0.1,
            -0.1,
            {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8},
        )


def test_sabr_diagnostics_accept_uneven_strike_spacing() -> None:
    smile = SabrSmile(SabrParameters(0.2, 1.0, 0.0, 0.0), 100.0, 1.0, "black_lognormal")
    result = smile.validate_no_arbitrage([99.0, 100.0, 120.0], 0.0)
    assert result.status == "passed"
    assert result.violations == []
    with pytest.raises(ValueError, match="ascending"):
        smile.validate_no_arbitrage([100.0, 99.0, 120.0], 0.0)


def test_sabr_repair_enforces_maximum_spread_payoff() -> None:
    smile = SabrSmile(SabrParameters(0.10, 1.0, 1.0, -0.25), 100.0, 10.0, "black_lognormal")
    strikes = [80.0, 85.0, 90.0]
    assert smile.validate_no_arbitrage(strikes, 1e-8).status == "failed"
    with pytest.raises(ValueError, match="max_abs_reduction"):
        smile.repair_arbitrage(strikes, 1e-8, 0.01)
    vols = smile.repair_arbitrage(strikes, 1e-8, 10.0)
    normal = statistics.NormalDist()
    calls = []
    for strike, vol in zip(strikes, vols, strict=True):
        w = vol * math.sqrt(10.0)
        d1 = math.log(100.0 / strike) / w + w / 2
        calls.append(100.0 * normal.cdf(d1) - strike * normal.cdf(d1 - w))
    assert 0 <= calls[0] - calls[1] <= 5.0 + 1e-8


@pytest.mark.parametrize("forward", [0.0, -100.0, math.nan, math.inf])
def test_arbitrage_check_rejects_invalid_forwards(forward: float) -> None:
    with pytest.raises(ValueError, match="forward"):
        check_surface_grid([1.0, 2.0], [90.0, 100.0, 110.0], [[0.3] * 3, [0.1] * 3], [forward])


def test_density_check_requires_one_forward_per_expiry() -> None:
    with pytest.raises(ValueError, match="entries"):
        check_local_vol_density_grid([1.0, 2.0], [90.0, 100.0, 110.0], [[0.2] * 3] * 2, [100.0])
    assert (
        check_local_vol_density_grid(
            [1.0, 2.0],
            [90.0, 100.0, 110.0],
            [[0.2] * 3] * 2,
            [100.0, 100.0],
        )
        == []
    )


# MODB-019: a normal-model price inverts to its normal vol, including the
# negative forward/strike case the lognormal solvers reject.
@pytest.mark.parametrize(
    ("forward", "strike", "normal_vol", "is_call"),
    [(0.03, 0.025, 0.005, True), (-0.002, -0.001, 0.006, True), (-0.002, -0.001, 0.006, False)],
)
def test_implied_vol_bachelier_inverts_bachelier_price(
    forward: float, strike: float, normal_vol: float, is_call: bool
) -> None:
    price = bachelier_price(forward, strike, normal_vol, 1.0, is_call)
    assert implied_vol_bachelier(price, forward, strike, 1.0, is_call) == pytest.approx(normal_vol, abs=1e-12)


def test_implied_vol_black_matches_undiscounted_black76() -> None:
    price = black76_price(100.0, 105.0, 1.0, 0.25, 1.0, True)
    assert implied_vol_black(price, 100.0, 105.0, 1.0, True) == pytest.approx(0.25, abs=1e-12)
    with pytest.raises(ValueError, match="positive"):
        implied_vol_black(0.001, -0.002, -0.001, 1.0, True)


# MODB-020: the SABR typed surface binds the Rust members.
def test_sabr_parameters_round_trip_compare_and_pickle() -> None:
    strikes = [0.02, 0.025, 0.03, 0.035, 0.04]
    vols = SabrSmile(SabrParameters(0.05, 0.5, 0.4, -0.2), 0.03, 1.0, "black_lognormal").generate_smile(strikes)
    fitted = (
        SabrCalibrator()
        .calibrate(forward=0.03, strikes=strikes, market_vols=vols, t=1.0, beta=0.5, quote_type="black_lognormal")
        .parameters
    )
    assert SabrParameters.from_json(fitted.to_json()) == fitted
    assert pickle.loads(pickle.dumps(fitted)) == fitted  # noqa: S301 - round-trips our own bytes
    assert copy.deepcopy(fitted) == fitted
    params, same_params = SabrParameters(0.2, 1.0, 0.3, -0.3), SabrParameters(0.2, 1.0, 0.3, -0.3)
    assert params == same_params
    assert params != SabrParameters(0.2, 1.0, 0.3, -0.3, shift=0.01)
    with pytest.raises(ValueError, match="positive"):
        SabrParameters.from_json('{"alpha": -0.2, "beta": 1.0, "nu": 0.3, "rho": -0.3}')


def test_sabr_parameter_factories_fix_beta_and_shift() -> None:
    assert SabrParameters.lognormal(0.2, 0.3, -0.2).beta == 1.0
    assert SabrParameters.rates_standard(0.2, 0.3, -0.2).beta == 0.5
    assert SabrParameters.normal(0.01, 0.3, -0.2).beta == 0.0
    assert SabrParameters.lognormal(0.2, 0.3, -0.2).beta == 1.0
    shifted = SabrParameters.shifted_normal(0.01, 0.3, -0.2, 0.02)
    assert (shifted.beta, shifted.shift) == (0.0, 0.02)
    assert SabrParameters.shifted_lognormal(0.2, 0.3, -0.2, 0.02).shift == 0.02
    negative_shift = SabrParameters.shifted_lognormal(0.2, 0.3, -0.2, -0.01)
    assert negative_shift.shift == -0.01
    assert not negative_shift.supports_negative_rates()


def test_sabr_smile_delta_strike_and_arbitrage_methods() -> None:
    smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
    call_strike = smile.strike_from_delta(0.25, True)
    put_strike = smile.strike_from_delta(0.25, False)
    assert put_strike < 100.0 < call_strike
    with pytest.raises(ValueError, match="between zero and one"):
        smile.strike_from_delta(1.0, True)
    strikes = [80.0, 90.0, 100.0, 110.0, 120.0]
    assert smile.validate_no_arbitrage(strikes, 0.0).status == "passed"
    with pytest.raises(ValueError, match="strictly ascending"):
        smile.validate_no_arbitrage([120.0, 100.0, 80.0], 0.0)
    assert smile.repair_arbitrage(strikes, 0.0, 10) == smile.generate_smile(strikes)


def test_sabr_calibrator_getters_read_back_settings() -> None:
    default = SabrCalibrator()
    assert (default.shift, default.atm_pinning) == (None, False)
    cal = default.with_tolerance(1e-8).with_max_iterations(77).with_shift(0.01).with_atm_pinning(True)
    assert (cal.tolerance, cal.max_iterations, cal.shift, cal.atm_pinning) == (1e-8, 77, 0.01, True)
    assert default.with_shift("auto").shift == "auto"


def test_sabr_smile_dataframe_log_moneyness_is_shift_aware() -> None:
    """MODB-006: ``log_moneyness`` is ``ln((K+s)/(F+s))``, computed in Rust."""
    shifted = SabrParameters(alpha=0.01, beta=0.5, nu=0.3, rho=-0.2, shift=0.02)
    frame = SabrSmile(shifted, -0.001, 1.0, "shifted_black_lognormal").to_pandas(strikes=[-0.005, 0.0, 0.005])
    expected = [math.log((k + 0.02) / (-0.001 + 0.02)) for k in (-0.005, 0.0, 0.005)]
    assert list(frame["log_moneyness"]) == pytest.approx(expected, abs=1e-14)
    positive = SabrSmile(shifted, 0.01, 1.0, "shifted_black_lognormal").to_pandas(strikes=[0.005, 0.01, 0.02])
    expected = [math.log((k + 0.02) / 0.03) for k in (0.005, 0.01, 0.02)]
    assert list(positive["log_moneyness"]) == pytest.approx(expected, abs=1e-14)
