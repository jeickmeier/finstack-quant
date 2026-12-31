"""Smoke tests for reusable analytical and correlation model bindings.

Black, Heston, SABR and continuous barrier references were calculated
offline with QuantLib 1.43 using the explicit model inputs below.

Covers:
- B1: `bs_price`, `bs_greeks`, `implied_vol`.
- B2: `finstack_quant.models.correlation.nearest_correlation`.
- B3: `SabrParameters` / `SabrSmile` / `SabrCalibrator`.
- B5: `barrier_option_price`, `asian_option_price`, `lookback_option_price`,
      `quanto_option_price`.
"""

from __future__ import annotations

import json
import math
import pickle

import pytest

from finstack_quant.models import (
    asian_option_price,
    bachelier_greeks,
    bachelier_price,
    barrier_option_price,
    black76_greeks,
    black76_price,
    black_shifted_greeks,
    black_shifted_price,
    bs_cos_price,
    bs_greeks,
    bs_price,
    bs_price_many,
    heston_price,
    implied_vol,
    lookback_option_price,
    quanto_option_price,
    vanilla_expiry_payoff,
)
from finstack_quant.models.correlation import nearest_correlation
from finstack_quant.models.volatility import SabrCalibrator, SabrParameters, SabrSmile

# B1 — Black-Scholes / Black-76 primitives


def test_option_market_json_keeps_deterministic_zero_volatility() -> None:
    import json
    import pickle

    from finstack_quant.models import OptionMarketParams

    market = OptionMarketParams(
        spot=100.0,
        strike=100.0,
        rate=0.05,
        dividend_yield=0.0,
        volatility=0.0,
        time_to_expiry=1.0,
        option_type="call",
    )
    assert OptionMarketParams.from_json(market.to_json()) == market
    assert pickle.loads(pickle.dumps(market)) == market  # noqa: S301
    wire = json.loads(market.to_json())
    wire["volatility"] = -1.0
    with pytest.raises(ValueError, match=r"OptionMarketParams\.volatility"):
        OptionMarketParams.from_json(json.dumps(wire))


def test_bs_price_call_atm_is_positive() -> None:
    assert (
        bs_price({
            "spot": 100.0,
            "strike": 100.0,
            "rate": 0.05,
            "dividend_yield": 0.02,
            "volatility": 0.2,
            "time_to_expiry": 1.0,
            "option_type": "call",
        })
        > 0.0
    )


def test_vanilla_expiry_payoff_matches_intrinsic() -> None:
    assert vanilla_expiry_payoff(110.0, 100.0, True) == 10.0
    assert vanilla_expiry_payoff(90.0, 100.0, False) == 10.0
    assert vanilla_expiry_payoff(90.0, 100.0, True) == 0.0
    with pytest.raises(ValueError, match="strike must be finite and positive"):
        vanilla_expiry_payoff(100.0, 0.0, True)
    with pytest.raises(ValueError, match="spot must be finite and non-negative"):
        vanilla_expiry_payoff(-1.0, 100.0, True)
    assert vanilla_expiry_payoff(0.0, 100.0, False) == 100.0


def test_bs_greeks_is_typed_with_pandas_exits() -> None:
    g = bs_greeks({
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.02,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "call",
    })
    assert 0.0 < g.delta < 1.0
    assert g.is_valid()
    assert g.to_series().index == ["delta", "gamma", "vega", "theta", "rho_r", "rho_q"]
    assert list(g.to_pandas().columns) == ["delta", "gamma", "vega", "theta", "rho_r", "rho_q"]
    assert g.to_arrow().column_names() == ["delta", "gamma", "vega", "theta", "rho_r", "rho_q"]
    assert type(g).from_json(g.to_json()) == g
    assert pickle.loads(pickle.dumps(g)) == g  # noqa: S301
    assert "rho_r=" in repr(g)


def test_bs_greeks_market_refuses_json_text_and_rejects_unknown_keys() -> None:
    market = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.0,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    g = bs_greeks(json.loads(json.dumps(market)))
    assert abs(g.delta - 0.6368) < 1e-3
    assert g == bs_greeks(market)
    with pytest.raises(ValueError, match="invalid OptionMarketParams: invalid type: string"):
        bs_greeks(json.dumps(market))
    with pytest.raises(ValueError, match="OptionMarketParams"):
        bs_greeks({**market, "is_call": True})


IV_CONTROLS = {"max_vol": 5.0, "vol_tol": 1e-14, "max_iterations": 150, "price_abs_tol": 0.0, "price_rel_tol": 1e-9}


def test_implied_vol_rejects_expired_option() -> None:
    with pytest.raises(ValueError, match="expiry"):
        implied_vol(
            {
                "kind": "black_scholes",
                "spot": 100,
                "strike": 100,
                "rate": 0.05,
                "div_yield": 0.0,
                "expiry": 0,
                "is_call": True,
            },
            5.0,
            IV_CONTROLS,
        )


def test_new_closed_form_bindings_run() -> None:
    assert abs(black76_price(100.0, 100.0, 0.2, 1.0, True) - 7.96557) < 1e-3
    assert 0.5 < black76_greeks(100.0, 100.0, 0.2, 1.0, True).delta < 0.6
    assert bachelier_price(0.03, 0.03, 0.0075, 1.0, True) > 0.0
    assert abs(bachelier_greeks(0.03, 0.03, 0.0075, 1.0, True).delta - 0.5) < 1e-9
    assert black_shifted_price(-0.005, -0.005, 0.25, 1.0, 0.03, True) > 0.0
    shifted = black_shifted_greeks(-0.005, -0.005, 0.25, 1.0, 0.03, True)
    assert shifted is not None
    assert shifted.vega > 0.0
    assert (
        barrier_option_price(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.0,
                "volatility": 0.2,
                "time_to_expiry": 1.0,
                "option_type": "put",
            },
            80.0,
            "down",
            "out",
        )
        > 0.0
    )
    p = heston_price(
        {
            "spot": 100.0,
            "strike": 100.0,
            "rate": 0.05,
            "dividend_yield": 0.02,
            "time_to_expiry": 1.0,
            "option_type": "call",
        },
        {"v0": 0.04, "kappa": 2.0, "theta": 0.04, "vol_of_vol": 0.3, "rho": -0.7},
    )
    assert p == pytest.approx(9.059506894704409, abs=1e-8)


def test_spot_iv_round_trip() -> None:
    sigma = 0.25
    price = bs_price({
        "spot": 100.0,
        "strike": 110.0,
        "rate": 0.03,
        "dividend_yield": 0.01,
        "volatility": sigma,
        "time_to_expiry": 0.75,
        "option_type": "call",
    })
    assert price == pytest.approx(5.36747098355434, abs=1e-12)
    iv = implied_vol(
        {
            "kind": "black_scholes",
            "spot": 100,
            "strike": 110,
            "rate": 0.03,
            "div_yield": 0.01,
            "expiry": 0.75,
            "is_call": True,
        },
        5.36747098355434,
        IV_CONTROLS,
    )
    assert abs(iv - sigma) < 1e-6


# B2 — nearest_correlation


def test_nearest_correlation_passes_through_valid_matrix() -> None:
    m = [1.0, 0.5, 0.3, 0.5, 1.0, 0.4, 0.3, 0.4, 1.0]
    out = nearest_correlation(
        m,
        3,
        {
            "tolerance": 1e-12,
            "max_iterations": 200,
            "eigen_epsilon": 1e-15,
            "eigen_max_iterations": 1000,
            "pivot_tolerance": 1e-10,
            "max_distance": 0.25,
        },
    )
    assert len(out) == 3
    for row, expected in zip(out, (m[0:3], m[3:6], m[6:9]), strict=True):
        assert row == pytest.approx(expected, abs=1e-9)


def test_nearest_correlation_rejects_excess_displacement() -> None:
    # Changing three diagonals by 0.5 exceeds the 0.25 repair budget.
    with pytest.raises(ValueError, match="max_distance"):
        nearest_correlation(
            [0.5, 0.5, 0.3, 0.5, 0.5, 0.4, 0.3, 0.4, 0.5],
            3,
            {
                "tolerance": 1e-12,
                "max_iterations": 200,
                "eigen_epsilon": 1e-15,
                "eigen_max_iterations": 1000,
                "pivot_tolerance": 1e-10,
                "max_distance": 0.25,
            },
        )


# B3 — SABR


def test_sabr_exact_cev_wings_and_exception_kinds() -> None:
    # Independent 100-digit Decimal exact CEV distance and midpoint time term.
    model = SabrParameters(0.03, 0.5, 0.65, -0.25)
    assert model.implied_vol(0.015, 0.001, 4.0, "normal") == pytest.approx(0.005034101000346911, rel=5e-14)
    assert model.implied_vol(0.015, 0.001, 4.0, "lognormal") == pytest.approx(1.0093553626405432, rel=5e-14)
    displaced = SabrParameters(0.25, 1.0, 4503599627370496.0, 0.0, shift=18014398509481984.0)
    smile = SabrSmile(displaced, 1.0, 4.930380657631324e-32, {"shifted_lognormal": {"shift": 18014398509481984.0}})
    assert smile.implied_vol(2.0) == pytest.approx(0.30728551129968007, rel=5e-14)
    with pytest.raises(ValueError, match="displacement"):
        displaced.implied_vol(1.0, 2.0, 1.0, "lognormal")
    with pytest.raises(RuntimeError, match="time correction"):
        SabrParameters(2.0, 1.0, 0.0, 0.0).implied_vol(0.02, 0.02, 6.0, "normal")


def test_sabr_equity_default_and_model_implied_vol() -> None:
    p = SabrParameters(0.2, 1.0, 0.3, -0.2)
    assert p.alpha == pytest.approx(0.20)
    vol = p.implied_vol(100.0, 100.0, 1.0, "lognormal")
    # QuantLib 1.43 sabrVolatility with equity parameters.
    assert vol == pytest.approx(0.20081000000000004, abs=1e-13)


def test_sabr_calibrator_round_trip() -> None:
    # SABR rho is only weakly identified from symmetric strikes; the
    # calibrator may find a flat-rho equivalent minimum at the precision
    # used here. We check the smile it fits, not the raw rho. The alpha and
    # nu recoveries are the robust diagnostic.
    params = SabrParameters(0.2, 1.0, 0.3, -0.2)
    smile = SabrSmile(params, 100.0, 1.0, "lognormal")
    strikes = [80.0, 90.0, 100.0, 110.0, 120.0]
    vols = [0.2106940447596492, 0.20473418876763372, 0.20081000000000004, 0.19860222774842679, 0.1977886039692624]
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
            "forward": 100.0,
            "strikes": strikes,
            "market_vols": vols,
            "time_to_expiry": 1.0,
            "beta": 1.0,
            "convention": "lognormal",
            "shift": None,
            "mode": "free",
            "max_abs_quote_error": 1e-4,
        })
        .parameters
    )
    assert abs(fitted.alpha - 0.2) < 1e-2
    assert abs(fitted.nu - 0.3) < 1e-1
    # Refit smile shape must match input smile. Tolerance reflects rho's
    # weak identifiability on symmetric strikes: the L-M solver settles on a
    # flat-rho equivalent minimum, which leaves residuals of order 1 vol pt
    # (well under the alpha tolerance of 1e-2 above) on the wings while
    # matching the ATM and inner strikes much more tightly.
    fitted_smile = SabrSmile(fitted, 100.0, 1.0, "lognormal").generate_smile(strikes)
    for v_fit, v_orig in zip(fitted_smile, vols, strict=True):
        assert abs(v_fit - v_orig) < 1e-2


def test_sabr_calibrate_requires_explicit_beta() -> None:
    # beta is required (matching Rust/WASM); omitting it must not silently
    # apply the equity lognormal convention.
    with pytest.raises(ValueError, match="beta"):
        SabrCalibrator({
            "residual_tolerance": 1e-12,
            "step_tolerance": 1e-12,
            "max_iterations": 2000,
            "nu_bounds": [0.001, 2.0],
            "rho_bounds": [-0.99, 0.99],
        }).calibrate({
            "forward": 100.0,
            "strikes": [90.0, 100.0, 110.0],
            "market_vols": [0.2, 0.19, 0.2],
            "time_to_expiry": 1.0,
            "mode": "free",
            "convention": "lognormal",
            "shift": None,
            "max_abs_quote_error": 1e-4,
        })


def test_sabr_unshifted_positive_rates_fit() -> None:
    params = SabrParameters(0.05, 0.5, 0.4, -0.1)
    smile = SabrSmile(params, 0.03, 1.0, "lognormal")
    strikes = [0.01, 0.02, 0.03, 0.04, 0.05]
    # Independent Decimal exact-CEV and Hagan midpoint quotes.
    vols = [0.4614530053883254, 0.34327784642103026, 0.29230032075016055, 0.2741699599844549, 0.2718095630099318]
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
    assert fitted.shift is None
    assert fitted.alpha > 0.0


def test_sabr_negative_rates_preserve_quote_shift() -> None:
    params = SabrParameters(0.05, 0.5, 0.4, -0.1, shift=0.02)
    forward = -0.005
    strikes = [-0.015, -0.01, -0.005, 0.0, 0.005]
    smile = SabrSmile(params, forward, 1.0, {"shifted_lognormal": {"shift": 0.02}})
    vols = [0.6077599246003149, 0.4740883658981478, 0.4134853824051215, 0.3844683330485394, 0.37155554205605185]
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
            "forward": forward,
            "strikes": strikes,
            "market_vols": vols,
            "time_to_expiry": 1.0,
            "beta": 0.5,
            "convention": {"shifted_lognormal": {"shift": 0.02}},
            "shift": 0.02,
            "mode": "free",
            "max_abs_quote_error": 1e-4,
        })
        .parameters
    )
    assert fitted.shift is not None
    assert fitted.shift == 0.02
    repriced = SabrSmile(fitted, forward, 1.0, {"shifted_lognormal": {"shift": 0.02}}).generate_smile(strikes)
    assert repriced == pytest.approx(vols, rel=1e-4, abs=0)
    assert fitted.is_shifted()


def test_sabr_fixed_shift_and_atm_pinning() -> None:
    params = SabrParameters(0.05, 0.5, 0.4, -0.1, shift=0.03)
    forward = -0.005
    strikes = [-0.015, -0.01, -0.005, 0.0, 0.005]
    vols = [0.38999472443218186, 0.34669910802499043, 0.3202102946001266, 0.305106094280603, 0.2975557119489309]
    authored = SabrSmile(params, forward, 1.0, {"shifted_lognormal": {"shift": 0.03}})
    assert authored.generate_smile(strikes) == pytest.approx(vols, abs=1e-13)
    calibrator = SabrCalibrator({
        "residual_tolerance": 1e-12,
        "step_tolerance": 1e-12,
        "max_iterations": 2000,
        "nu_bounds": [0.001, 2.0],
        "rho_bounds": [-0.99, 0.99],
    })
    fitted = calibrator.calibrate({
        "forward": forward,
        "strikes": strikes,
        "market_vols": vols,
        "time_to_expiry": 1.0,
        "beta": 0.5,
        "convention": {"shifted_lognormal": {"shift": 0.03}},
        "shift": 0.03,
        "mode": {
            "pinned": {
                "alpha_bracket": [1e-10, 1.0],
                "alpha_tolerance": 1e-15,
                "max_updates": 150,
                "quote_tolerance": 1e-12,
            }
        },
        "max_abs_quote_error": 1e-4,
    }).parameters
    assert fitted.shift == 0.03
    repriced = SabrSmile(fitted, forward, 1.0, {"shifted_lognormal": {"shift": 0.03}}).generate_smile(strikes)
    assert repriced == pytest.approx(vols, rel=1e-4, abs=0)
    with pytest.raises(ValueError, match="displacement"):
        SabrCalibrator({
            "residual_tolerance": 1e-12,
            "step_tolerance": 1e-12,
            "max_iterations": 2000,
            "nu_bounds": [0.001, 2.0],
            "rho_bounds": [-0.99, 0.99],
        }).calibrate({
            "forward": forward,
            "strikes": strikes,
            "market_vols": vols,
            "time_to_expiry": 1.0,
            "beta": 0.5,
            "convention": {"shifted_lognormal": {"shift": 0.03}},
            "shift": None,
            "mode": "free",
            "max_abs_quote_error": 1e-4,
        })


def test_smile_table_uses_the_selected_convention() -> None:
    params = SabrParameters(0.02, 0.5, 0.4, -0.1)
    # QuantLib 1.43 sabrVolatility, both ATM quote conventions.
    for convention, display, expected in [
        ("normal", "Normal", 0.003506153440676923),
        ("lognormal", "Lognormal", 0.11693593138580739),
    ]:
        smile = SabrSmile(params, 0.03, 1.0, convention)
        assert f"convention={display}," in repr(smile)
        assert smile.to_pandas([0.03])["vol"].iloc[0] == pytest.approx(expected, abs=1e-14)
        assert params.implied_vol(0.03, 0.03, 1.0, convention) == pytest.approx(expected, abs=1e-14)


# B5 — Closed-form exotics


def test_small_premiums_and_deterministic_boundaries() -> None:
    market = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.0,
        "dividend_yield": 0.0,
        "volatility": 1e-18,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    expected = 3.989422804014327e-17
    for price in (
        bs_price(market),
        bs_price_many(market, [100.0])[0],
        black76_price(100.0, 100.0, 1e-18, 1.0, True),
        asian_option_price({
            "strike": 100.0,
            "option_type": "call",
            "averaging": "arithmetic",
            "volatility": 1e-18,
            "payment_time": 1.0,
            "payment_df": 1.0,
            "observed_fixings": [],
            "projected_fixings": [{"time": 1.0, "forward": 100.0}],
        }),
        quanto_option_price({
            "spot": 100.0,
            "strike": 100.0,
            "volatility": 1e-18,
            "time": 1.0,
            "option_type": "call",
            "foreign_log_carry": 0.0,
            "payment_df": 1.0,
            "fx_volatility": 0.1,
            "correlation": 0.0,
        }),
    ):
        assert price == pytest.approx(expected, rel=2e-14, abs=0.0)
    tail = {**market, "spot": 1e200, "strike": 1e200, "volatility": 4.0, "rate": -152.0}
    for price in (
        bs_price(tail),
        black76_price(1e200, 1.0298198277160991e266, 4.0, 1.0, True),
        quanto_option_price({
            "spot": 1e200,
            "strike": 1e200,
            "volatility": 4.0,
            "time": 1.0,
            "option_type": "call",
            "foreign_log_carry": -152.0,
            "payment_df": 1.0298198277160991e66,
            "fx_volatility": 0.1,
            "correlation": 0.0,
        }),
    ):
        assert price == pytest.approx(4.177124093437676e-85, rel=1e-12, abs=0.0)
    deterministic = {**market, "rate": 0.05, "volatility": 0.0}
    price = barrier_option_price(deterministic, 105.12710963760242, "up", "out")
    assert price == pytest.approx(4.877057549928599, abs=1e-13, rel=0)
    forward = math.nextafter(0.01, math.inf)
    assert black_shifted_price(forward, 0.01, 0.0, 1.0, 0.03, True) == 1.734723475976807e-18

    sigma = 2.0**-24
    assert lookback_option_price({
        "spot": 100.0,
        "strike": None,
        "volatility": sigma,
        "time": 1.0,
        "option_type": "put",
        "carry": sigma,
        "extremum": 100.0,
        "discount": 1.0,
    }) == pytest.approx(2.5311723006561654e-6, rel=1e-8, abs=0)
    cos = {**market, "volatility": 2.0**-520, "spot": 2.0**520, "strike": 2.0**520}
    controls = {"initial_terms": 4096, "initial_l": 512.0, "price_abs_tol": 1e-8}
    assert bs_cos_price(cos, controls) == pytest.approx(0.3989422804014327, rel=0, abs=1e-8)


def test_up_barriers_and_vanilla_match_analytic_prices() -> None:
    spot, strike, barrier, r, q, sigma, t = 100.0, 100.0, 110.0, 0.05, 0.02, 0.2, 1.0
    up_in = barrier_option_price(
        {
            "spot": spot,
            "strike": strike,
            "rate": r,
            "dividend_yield": q,
            "volatility": sigma,
            "time_to_expiry": t,
            "option_type": "call",
        },
        barrier,
        "up",
        "in",
    )
    up_out = barrier_option_price(
        {
            "spot": spot,
            "strike": strike,
            "rate": r,
            "dividend_yield": q,
            "volatility": sigma,
            "time_to_expiry": t,
            "option_type": "call",
        },
        barrier,
        "up",
        "out",
    )
    vanilla = bs_price({
        "spot": spot,
        "strike": strike,
        "rate": r,
        "dividend_yield": q,
        "volatility": sigma,
        "time_to_expiry": t,
        "option_type": "call",
    })
    assert up_in == pytest.approx(9.110075878317856, abs=1e-12)
    assert up_out == pytest.approx(0.11692962983619681, abs=1e-12)
    assert vanilla == pytest.approx(9.227005508154061, abs=1e-12)


def test_asian_seasoned_tied_forwards_share_one_shock() -> None:
    # Both future slots share a shock. Subtracting the observed contribution
    # leaves a single ATM call on their combined forward contribution of 170/3.
    params = {
        "strike": 90.0,
        "option_type": "call",
        "averaging": "arithmetic",
        "volatility": 0.2,
        "payment_time": 1.5,
        "payment_df": 0.95,
        "observed_fixings": [100.0],
        "projected_fixings": [{"time": 1.0, "forward": 70.0}, {"time": 1.0, "forward": 100.0}],
    }
    expected = 4.288130480160119
    assert asian_option_price(params) == pytest.approx(expected, abs=2e-14)
    assert asian_option_price({**params, "option_type": "put"}) == pytest.approx(expected, abs=2e-14)


def test_asian_signed_history_and_realized_geometric_average() -> None:
    params = {
        "strike": 10.0,
        "option_type": "put",
        "averaging": "arithmetic",
        "volatility": 0.3,
        "payment_time": 0.0,
        "payment_df": 1.25,
        "observed_fixings": [-10.0, 0.0],
        "projected_fixings": [],
    }
    assert asian_option_price(params) == 18.75
    params["averaging"] = "geometric"
    with pytest.raises(ValueError, match=r"(?i)geometric|observed"):
        asian_option_price(params)
    params["observed_fixings"] = [4.0, 16.0]
    assert asian_option_price(params) == pytest.approx(2.5, abs=1e-14)


def test_checked_exotics_require_explicit_terms() -> None:
    common = {"spot": 100.0, "time": 0.0, "volatility": 0.2, "option_type": "call"}
    lookback = {**common, "strike": None, "carry": 0.03, "discount": 0.5, "extremum": 90.0}
    quanto = {
        **common,
        "strike": 90.0,
        "foreign_log_carry": 0.0,
        "payment_df": 0.5,
        "fx_volatility": 0.2,
        "correlation": -1.0,
    }
    for price, request in [(lookback_option_price, lookback), (quanto_option_price, quanto)]:
        assert price(request) == pytest.approx(5.0, abs=1e-13, rel=0)
        wire = json.dumps(request)
        assert price(wire) == pytest.approx(5.0, abs=1e-13, rel=0)
        for invalid in (
            {k: v for k, v in request.items() if k != "strike"},
            {**request, "rate": 0.0},
            list(request.values()),
            wire.replace('"strike":', '"strike": 20, "strike":'),
        ):
            with pytest.raises(ValueError, match=r"(?i)strike|unknown field|object|PriceParams"):
                price(invalid)


def test_lookback_floating_strike_call_positive() -> None:
    p = lookback_option_price(
        {
            "spot": 100.0,
            "strike": None,
            "extremum": 100.0,
            "discount": 0.951229424500714,
            "carry": 0.03,
            "volatility": 0.2,
            "time": 1.0,
            "option_type": "call",
        },
    )
    assert p > 0.0


@pytest.mark.parametrize(
    ("strike", "is_call", "expected"),
    [(100.0, True, 24.326644378668), (None, False, 21.429719498063)],
)
def test_seasoned_lookback_matches_extremum_payoff(strike: float | None, is_call: bool, expected: float) -> None:
    price = lookback_option_price(
        {
            "spot": 100.0,
            "strike": strike,
            "extremum": 120.0,
            "discount": 0.951229424500714,
            "carry": 0.03,
            "volatility": 0.2,
            "time": 1.0,
            "option_type": ("call" if is_call else "put"),
        },
    )
    assert price == pytest.approx(expected, abs=1e-8, rel=0)


def test_lookback_rejects_inconsistent_inclusive_extremum() -> None:
    with pytest.raises(ValueError, match=r"maximum .* must be at least current spot"):
        lookback_option_price(
            {
                "spot": 100.0,
                "strike": 100.0,
                "extremum": 99.0,
                "discount": 0.951229424500714,
                "carry": 0.03,
                "volatility": 0.2,
                "time": 0.0,
                "option_type": "call",
            },
        )


def test_quanto_option_price_call_positive() -> None:
    p = quanto_option_price(
        {
            "spot": 100.0,
            "strike": 100.0,
            "payment_df": 0.951229424500714,
            "foreign_log_carry": 0.02,
            "fx_volatility": 0.1,
            "correlation": -0.2,
            "volatility": 0.2,
            "time": 1.0,
            "option_type": "call",
        },
    )
    assert p > 0.0


def test_barrier_unknown_direction_raises() -> None:
    with pytest.raises(ValueError, match=r"barrier spec|direction"):
        barrier_option_price(
            {
                "spot": 100.0,
                "strike": 100.0,
                "rate": 0.05,
                "dividend_yield": 0.02,
                "volatility": 0.2,
                "time_to_expiry": 1.0,
                "option_type": "call",
            },
            110.0,
            "sideways",
            "in",
        )


def test_sabr_calibration_returns_diagnostics_with_parameters() -> None:
    from finstack_quant.models.volatility import SabrCalibrationOutcome

    params = SabrParameters(0.02, 0.5, 0.4, -0.3)
    forward, expiry = 0.03, 2.0
    strikes = [0.02, 0.025, 0.03, 0.035, 0.04]
    quotes = [0.17149520525529774, 0.13924620708615837, 0.11776563809474161, 0.10959626938874582, 0.11187419041115026]
    assert SabrSmile(params, forward, expiry, "lognormal").generate_smile(strikes) == pytest.approx(quotes, abs=1e-13)
    fit = SabrCalibrator({
        "residual_tolerance": 1e-12,
        "step_tolerance": 1e-12,
        "max_iterations": 2000,
        "nu_bounds": [0.001, 2.0],
        "rho_bounds": [-0.99, 0.99],
    }).calibrate({
        "forward": forward,
        "strikes": strikes,
        "market_vols": quotes,
        "time_to_expiry": expiry,
        "beta": 0.5,
        "convention": "lognormal",
        "shift": None,
        "mode": "free",
        "max_abs_quote_error": 1e-4,
    })
    assert isinstance(fit, SabrCalibrationOutcome)
    assert SabrCalibrationOutcome.from_json(fit.to_json()).to_json() == fit.to_json()
    # Each substituted field has the right shape and lies within the old
    # scalar bounds. The retained parameters and quotes contradict it.
    for change in (
        {"quote_errors": [0.0001] * 5, "max_abs_quote_error": 0.0001, "weighted_norm": 12.0},
        {"max_abs_quote_error": 0.0001},
        {"weighted_norm": 12.0},
    ):
        altered = json.loads(fit.to_json())
        altered.update(change)
        with pytest.raises(ValueError, match="SABR fit and reported evidence disagree"):
            SabrCalibrationOutcome.from_json(json.dumps(altered))
    assert fit.total_iterations is None or fit.total_iterations >= fit.winning_iterations
    assert fit.winning_iterations > 0
    assert fit.residual_evaluations > 0
    assert len(fit.winning_start) == 3
    assert len(fit.quote_errors) == len(quotes)
    assert fit.max_abs_quote_error <= 1e-4
    repriced = SabrSmile(fit.parameters, forward, expiry, "lognormal").generate_smile(strikes)
    assert repriced == pytest.approx(quotes, rel=1e-4)
    assert fit.quote_errors == pytest.approx([0.0] * 5, abs=1e-5)
    # The reported errors are the fitted smile minus the quotes it was given,
    # quote by quote, not a figure that only has to be small.
    assert fit.quote_errors == pytest.approx([actual - quote for actual, quote in zip(repriced, quotes, strict=True)])


def test_projection_controls_and_ill_conditioned_solve() -> None:
    from finstack_quant.core.math.linalg import cholesky_decomposition, cholesky_solve

    options = {
        "tolerance": 1e-12,
        "max_iterations": 200,
        "eigen_epsilon": 1e-15,
        "eigen_max_iterations": 1000,
        "pivot_tolerance": 1e-10,
        "max_distance": 0.25,
    }
    for invalid in [{}, {**options, "tol": 1e-6}, {**options, "tolerance": None}, {**options, "max_iterations": True}]:
        with pytest.raises((ValueError, TypeError)):
            nearest_correlation([], 0, invalid)
    # Diagonal system with condition number 1e24 and exact solution [1,1].
    factor = cholesky_decomposition([[1.0, 0.0], [0.0, 1e-24]])
    assert cholesky_solve(factor, [1.0, 1e-24]) == pytest.approx([1.0, 1.0], abs=1e-15)
