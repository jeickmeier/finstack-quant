"""Host-level checks for canonical models audit fixes.

Offline pricing and smile benchmarks use QuantLib 1.43 Black and Bachelier
formulas and Hagan SABR volatility for the inputs in each test.
"""

import copy
import math
import pickle

import pytest

from finstack_quant.models import (
    OptionContractParams,
    bachelier_price,
    black76_price,
    bs_cos_price,
    bs_price,
    implied_vol,
    merton_jump_cos_price,
    satisfies_feller,
    vg_cos_price,
)
from finstack_quant.models.monte_carlo import simulate_paths
from finstack_quant.models.volatility import (
    SabrCalibrator,
    SabrParameters,
    SabrSmile,
    convert_atm_volatility,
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
    expected = 17.165366248114854
    assert bs_price(market) == pytest.approx(expected, abs=1e-12)
    assert bs_cos_price(market, {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8}) == pytest.approx(
        expected, abs=1e-12
    )
    market_with_vol = contract.with_volatility(0.2)
    assert bs_price(market_with_vol) == pytest.approx(18.752522889021705, abs=1e-12)
    assert bs_cos_price(
        market_with_vol, {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8}
    ) == pytest.approx(18.752522889021705, abs=1e-8)


@pytest.mark.parametrize("strike", [101.0, 102.0])
def test_one_day_merton_refuses_unresolved_window(strike: float) -> None:
    contract = OptionContractParams(
        spot=100.0,
        strike=strike,
        rate=0.0,
        dividend_yield=0.0,
        time_to_expiry=0.0027397260273972603,
        option_type="call",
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
    smile = SabrSmile(SabrParameters(0.2, 1.0, 0.0, 0.0), 100.0, 1.0, "lognormal")
    result = smile.validate_no_arbitrage([99.0, 100.0, 120.0], 0.0)
    assert result.status == "passed"
    assert result.violations == []
    with pytest.raises(ValueError, match="ascending"):
        smile.validate_no_arbitrage([100.0, 99.0, 120.0], 0.0)


def test_sabr_repair_enforces_maximum_spread_payoff() -> None:
    smile = SabrSmile(SabrParameters(0.10, 1.0, 1.0, -0.25), 100.0, 10.0, "lognormal")
    strikes = [80.0, 85.0, 90.0]
    assert smile.validate_no_arbitrage(strikes, 1e-8).status == "failed"
    with pytest.raises(ValueError, match="max_abs_reduction"):
        smile.repair_arbitrage(strikes, 1e-8, 0.01, IV_CONTROLS)["vols"]
    vols = smile.repair_arbitrage(strikes, 1e-8, 10.0, IV_CONTROLS)["vols"]
    # The convex envelope is the chord from the zero-strike call at 100
    # to the 90 call. QuantLib independently inverts those target premiums.
    assert vols == pytest.approx([0.24053546764223668, 0.22503764268308313, 0.20957318800105243], abs=1e-10)
    calls = [black76_price(100.0, strike, vol, 10.0, True) for strike, vol in zip(strikes, vols, strict=True)]
    assert calls == pytest.approx([37.74612668967422, 33.85525960777886, 29.964392525883493], abs=1e-8)


IV_CONTROLS = {"max_vol": 5.0, "vol_tol": 1e-14, "max_iterations": 150, "price_abs_tol": 0.0, "price_rel_tol": 1e-9}


# MODB-019: a normal-model price inverts to its normal vol, including the
# negative forward/strike case the lognormal solvers reject.
@pytest.mark.parametrize(
    ("forward", "strike", "normal_vol", "is_call", "price"),
    [
        (0.03, 0.025, 0.005, True, 0.005416577352938429),
        (-0.002, -0.001, 0.006, True, 0.0019268221292225432),
        (-0.002, -0.001, 0.006, False, 0.002926822129222543),
    ],
)
def test_implied_vol_inverts_bachelier_price(
    forward: float, strike: float, normal_vol: float, is_call: bool, price: float
) -> None:
    assert bachelier_price(forward, strike, normal_vol, 1.0, is_call) == pytest.approx(price, abs=1e-14)
    assert implied_vol(
        {"kind": "bachelier", "forward": forward, "strike": strike, "expiry": 1.0, "is_call": is_call},
        price,
        IV_CONTROLS,
    ) == pytest.approx(normal_vol, abs=1e-12)


def test_implied_vol_matches_undiscounted_black76() -> None:
    price = 7.888845756294358
    assert black76_price(100.0, 105.0, 0.25, 1.0, True) == pytest.approx(price, abs=1e-12)
    assert implied_vol(
        {"kind": "black76", "forward": 100.0, "strike": 105.0, "expiry": 1.0, "is_call": True}, price, IV_CONTROLS
    ) == pytest.approx(0.25, abs=1e-12)
    with pytest.raises(ValueError, match="positive"):
        implied_vol(
            {"kind": "black76", "forward": -0.002, "strike": -0.001, "expiry": 1.0, "is_call": True}, 0.001, IV_CONTROLS
        )


# MODB-020: the SABR typed surface binds the Rust members.
def test_sabr_parameters_round_trip_compare_and_pickle() -> None:
    strikes = [0.02, 0.025, 0.03, 0.035, 0.04]
    # Independent Decimal exact-CEV and Hagan midpoint quotes.
    vols = [0.3495613778561226, 0.31515073536450144, 0.291710449002737, 0.2766567847931954, 0.26789450895587147]
    smile = SabrSmile(SabrParameters(0.05, 0.5, 0.4, -0.2), 0.03, 1.0, "lognormal")
    assert smile.generate_smile(strikes) == pytest.approx(vols, abs=1e-13)
    fitted = (
        SabrCalibrator({
            "residual_tolerance": 1e-12,
            "step_tolerance": 1e-12,
            "max_iterations": 2000,
            "nu_bounds": [0.001, 2.0],
            "rho_bounds": [-0.99, 0.99],
        })
        .calibrate({
            "forward": 0.03,
            "strikes": strikes,
            "market_vols": vols,
            "time_to_expiry": 1.0,
            "beta": 0.5,
            "convention": "lognormal",
            "shift": None,
            "mode": "free",
            "max_abs_quote_error": 1e-4,
        })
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
    assert SabrParameters(0.2, 1.0, 0.3, -0.2).beta == 1.0
    assert SabrParameters(0.2, 0.5, 0.3, -0.2).beta == 0.5
    assert SabrParameters(0.01, 0.0, 0.3, -0.2).beta == 0.0
    assert SabrParameters(0.2, 1.0, 0.3, -0.2).beta == 1.0
    shifted = SabrParameters(0.01, 0.0, 0.3, -0.2, 0.02)
    assert (shifted.beta, shifted.shift) == (0.0, 0.02)
    assert SabrParameters(0.2, 1.0, 0.3, -0.2, 0.02).shift == 0.02
    negative_shift = SabrParameters(0.2, 1.0, 0.3, -0.2, -0.01)
    assert negative_shift.shift == -0.01
    with pytest.raises(ValueError, match="displacement"):
        negative_shift.implied_vol(0.02, 0.03, 1.0, {"shifted_lognormal": {"shift": 0.01}})


def test_sabr_smile_delta_strike_and_arbitrage_methods() -> None:
    smile = SabrSmile(SabrParameters(0.2, 1.0, 0.3, -0.2), 100.0, 1.0, "lognormal")
    call_strike = smile.strike_from_atm_delta(0.25, True, 1e-10)
    put_strike = smile.strike_from_atm_delta(0.25, False, 1e-10)
    assert put_strike < 100.0 < call_strike
    with pytest.raises(ValueError, match="between zero and one"):
        smile.strike_from_atm_delta(1.0, True, 1e-10)
    strikes = [80.0, 90.0, 100.0, 110.0, 120.0]
    assert smile.validate_no_arbitrage(strikes, 0.0).status == "passed"
    with pytest.raises(ValueError, match="strictly ascending"):
        smile.validate_no_arbitrage([120.0, 100.0, 80.0], 0.0)
    assert smile.repair_arbitrage(strikes, 0.0, 10, IV_CONTROLS)["vols"] == smile.generate_smile(strikes)


def test_sabr_calibrator_rejects_unresolved_intervals() -> None:
    with pytest.raises(ValueError, match="open interval"):
        SabrCalibrator({
            "residual_tolerance": 1e-12,
            "step_tolerance": 1e-12,
            "max_iterations": 2000,
            "nu_bounds": [2.0, 2.0],
            "rho_bounds": [-0.99, 0.99],
        })


def test_sabr_smile_dataframe_log_moneyness_is_shift_aware() -> None:
    """MODB-006: ``log_moneyness`` is ``ln((K+s)/(F+s))``, computed in Rust."""
    shifted = SabrParameters(alpha=0.01, beta=0.5, nu=0.3, rho=-0.2, shift=0.02)
    frame = SabrSmile(shifted, -0.001, 1.0, {"shifted_lognormal": {"shift": 0.02}}).to_pandas(
        strikes=[-0.005, 0.0, 0.005]
    )
    expected = [-0.2363887780642304, 0.05129329438755048, 0.27443684570176036]
    assert list(frame["log_moneyness"]) == pytest.approx(expected, abs=1e-14)
    positive = SabrSmile(shifted, 0.01, 1.0, {"shifted_lognormal": {"shift": 0.02}}).to_pandas(
        strikes=[0.005, 0.01, 0.02]
    )
    expected = [-0.1823215567939546, 0.0, 0.287682072451781]
    assert list(positive["log_moneyness"]) == pytest.approx(expected, abs=1e-14)


def test_normal_sabr_uses_signed_offsets_and_checks_delta_strikes() -> None:
    smile = SabrSmile(SabrParameters(alpha=0.01, beta=0.0, nu=0.3, rho=-0.1), -0.001, 1.0, "normal")
    values = [-0.001, 0.001]
    assert smile.to_arrow(values).column_names() == ["strike", "vol", "strike_offset"]
    assert list(smile.to_pandas(values)["strike_offset"]) == pytest.approx([0.0, 0.002])
    assert smile.strike_from_atm_delta(0.99, True, 1e-10) < 0
    positive = SabrSmile(SabrParameters(alpha=0.5, beta=1.0, nu=0.0, rho=0.0), 0.01, 1.0, "normal")
    with pytest.raises(ValueError, match="backbone"):
        positive.strike_from_atm_delta(0.99, True, 1e-10)


@pytest.mark.parametrize("backend", ["polars", "pyarrow"])
def test_normal_sabr_optional_tables_preserve_signed_offsets(backend: str) -> None:
    pytest.importorskip(backend)
    smile = SabrSmile(SabrParameters(0.01, 0.0, 0.3, -0.1), -0.001, 1.0, "normal")
    strikes = [-0.002, 0.001]
    if backend == "polars":
        offsets = list(smile.to_polars(strikes)["strike_offset"])
    else:
        offsets = smile.to_pyarrow(strikes)["strike_offset"].to_pylist()
    assert offsets == pytest.approx([-0.001, 0.002])


def test_atm_conversion_does_not_merge_close_shifts() -> None:
    source = {"shifted_lognormal": {"shift": 1e-13}}
    target = {"shifted_lognormal": {"shift": 2e-13}}
    converted = convert_atm_volatility(0.2, source, target, 0.0, 1.0, 1e-12, 1e-9)
    assert 0.099 < converted < 0.101
    assert convert_atm_volatility(0.0, source, target, 0.0, 1.0, 1e-12, 1e-9) == 0.0
    with pytest.raises(ValueError, match="expiry"):
        convert_atm_volatility(0.2, source, source, 0.0, math.inf, 1e-12, 1e-9)


def test_feller_uses_exact_products_across_the_binary64_range() -> None:
    assert satisfies_feller(0.5, 0.25, 0.5)
    assert satisfies_feller(1.0, 0.0, 0.0)
    assert not satisfies_feller(1e200, 2.5e199, 1e200)
    assert not satisfies_feller(1e-200, 2.5e-201, 1e-200)
    with pytest.raises(ValueError, match="kappa"):
        satisfies_feller(0.0, 0.25, 0.5)


def test_vg_forward_moment_checked_before_the_expiry_payoff() -> None:
    contract = OptionContractParams(
        spot=100.0, strike=99.0, rate=0.0, dividend_yield=0.0, time_to_expiry=0.0, option_type="call"
    )
    config = {"initial_terms": 32, "initial_l": 10.0, "price_abs_tol": 1e-8}
    # MODELS-ANALYTIC-11, D(1) is exactly 2^-54 or zero.
    assert vg_cos_price(contract, 1.0, 0.49999999999999994, 1.0, config) == 1.0
    with pytest.raises(ValueError, match="forward moment"):
        vg_cos_price(contract, 1.0, 0.5, 1.0, config)


def test_unshifted_cir_plus_plus_projects_signed_rates() -> None:
    # Fixed point and signed shift example from MC-08.
    request = {
        "process": {
            "type": "cir_plus_plus",
            "params": {"kappa": 1.0, "theta": 0.03125, "sigma": 0.0},
            "shift_curve": [-0.0625, 0.125],
            "shift_times": [0.0, 1.0],
        },
        "scheme": "qe",
        "initial_state": [0.03125],
        "time_grid": {"type": "times", "times": [0.0, 0.5, 1.0]},
        "num_paths": 1,
        "seed": "42",
        "antithetic": False,
        "use_parallel": False,
    }
    assert simulate_paths(request).values == [-0.03125, -0.03125, 0.15625]
    with pytest.raises(ValueError, match=r"non-negative|nonnegative"):
        simulate_paths({**request, "initial_state": [-0.03125]})
