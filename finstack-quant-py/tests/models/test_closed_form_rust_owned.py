"""Closed-form and SABR behaviour owned by Rust (WASM-audit slice S15).

The same cases are asserted for WASM in
``finstack-quant-wasm/tests/facade/models_rust_owned.test.mjs``.
"""

from __future__ import annotations

from datetime import date
import json
import math
import pickle

import pytest

from finstack_quant.models import (
    BsGreeks,
    DeltaHedgeLedger,
    DeltaHedgeRow,
    ForwardGreeks,
    HestonParams,
    OptionCalculationResult,
    OptionContractParams,
    OptionMarketParams,
    asian_option_price,
    bachelier_greeks,
    bachelier_price,
    black76_greeks,
    black76_price,
    black_shifted_greeks,
    black_shifted_price,
    bs_greeks,
    bs_price,
    delta_hedge,
    heston_price,
    implied_vol,
    option_calculation,
)
from finstack_quant.models.monte_carlo import price_heston
from finstack_quant.models.volatility import SabrCalibrator, SabrParameters, SabrSmile

IV_CONTROLS = {"max_vol": 5.0, "vol_tol": 1e-14, "max_iterations": 150, "price_abs_tol": 0.0, "price_rel_tol": 1e-9}


def test_forward_cancellation() -> None:
    market = {
        "spot": 100.0,
        "strike": 110.0,
        "rate": 0.09531017980432487,
        "dividend_yield": 0.0,
        "time_to_expiry": 1.0,
        "volatility": 1e-18,
        "option_type": "call",
    }
    assert bs_price(market) == pytest.approx(5.427313463753996e-16, rel=1e-12, abs=0.0)
    assert bs_greeks(market).delta == pytest.approx(0.9999999713956966, abs=1e-14)


def test_asian_requires_a_complete_checked_schedule() -> None:
    params = {
        "strike": 100.0,
        "option_type": "call",
        "averaging": "arithmetic",
        "volatility": 0.0,
        "payment_time": 1.5,
        "payment_df": 0.9,
        "observed_fixings": [],
        "projected_fixings": [{"time": 1.0, "forward": 120.0}],
    }
    assert asian_option_price(params) == pytest.approx(18.0)
    wire = json.dumps(params)
    assert asian_option_price(wire) == pytest.approx(18.0)
    for malformed in (
        wire.replace('"strike":', '"strike": 50, "strike":'),
        wire.replace('"forward":', '"forward": 50, "forward":'),
        list(params.values()),
        json.dumps(list(params.values())),
    ):
        with pytest.raises(ValueError, match="invalid AsianPriceParams"):
            asian_option_price(malformed)
    for field in params:
        with pytest.raises(ValueError, match=field):
            asian_option_price({k: v for k, v in params.items() if k != field})
    for invalid in (
        {"num_fixings": 1},
        {"option_type": "Call"},
        {"averaging": "Arithmetic"},
        {"volatility": True},
        {"payment_time": 0.5},
        {"payment_df": 0},
        {"observed_fixings": [False]},
        {"observed_fixings": [math.nan]},
        {"projected_fixings": []},
        {"projected_fixings": [[1.0, 120.0]]},
        {"projected_fixings": [{"time": 0.0, "forward": 100}]},
        {"projected_fixings": [{"time": 1, "forward": 100}, {"time": 0.5, "forward": 100}]},
        {"projected_fixings": [{"time": 1, "forward": math.inf}]},
        {"projected_fixings": [{"time": True, "forward": 100}]},
        {"projected_fixings": [{"time": 1, "forward": 100, "extra": 0}]},
        {"projected_fixings": [{"time": 1}]},
    ):
        request = {**params, **invalid}
        for value in (request, json.dumps(request)):
            with pytest.raises(ValueError, match=r"invalid AsianPriceParams|Validation error"):
                asian_option_price(value)
    with pytest.raises(RuntimeError, match=r"(?i)Asian|price|represent"):
        asian_option_price({
            **params,
            "payment_df": 2.0,
            "observed_fixings": [1e308],
            "projected_fixings": [],
        })


def test_inversion_includes_the_repriced_upper_endpoint() -> None:
    model = {"kind": "black76", "forward": 100.0, "strike": 108.0, "expiry": 1.0, "is_call": True}
    # Undiscounted QuantLib BlackCalculator call premium at the upper bound.
    price = 4.887684583857811
    assert black76_price(100.0, 108.0, 0.2, 1.0, True) == pytest.approx(price, abs=1e-12)
    assert implied_vol(model, price, {**IV_CONTROLS, "max_vol": 0.2}) == pytest.approx(0.2, abs=1e-12)


def test_inversion_requires_controls_and_rejects_discounted_black_wire() -> None:
    model = {"kind": "black76", "forward": 100.0, "strike": 100.0, "expiry": 1.0, "is_call": True}
    with pytest.raises(ValueError, match="unknown field"):
        option_calculation({"model": {**model, "df": 0.95}, "solve": {"kind": "price", "vol": 0.2}})
    with pytest.raises(ValueError, match="controls"):
        option_calculation({"model": model, "solve": {"kind": "implied_vol", "price": 7.5}})
    with pytest.raises(ValueError, match="max_iterations"):
        implied_vol(model, 7.5, {**IV_CONTROLS, "max_iterations": 0})


def test_inverse_preserves_small_premiums_and_checks_the_exclusive_bound() -> None:
    model = {"kind": "bachelier", "forward": 100.0, "strike": 108.0, "expiry": 1.0, "is_call": True}
    price = 7.550262411946499e-17
    assert implied_vol(model, price, IV_CONTROLS) == pytest.approx(1.0, abs=1e-8)
    for level in (0.0, 1e16):
        atm = {**model, "forward": level, "strike": level}
        assert implied_vol(atm, 1.0, IV_CONTROLS) == pytest.approx(2.5066282746310002, abs=1e-9)
    with pytest.raises(ValueError, match="upper bound"):
        implied_vol({**model, "kind": "black76", "forward": 1.0, "strike": 1e-20}, 1.0, IV_CONTROLS)


def test_forward_kernels_reject_out_of_domain_inputs() -> None:
    with pytest.raises(ValueError, match="Invalid Black-76 vol: must be finite and non-negative"):
        black76_price(100.0, 100.0, -0.2, 1.0, True)
    with pytest.raises(ValueError, match="Invalid Bachelier normal_vol: must be finite and non-negative"):
        bachelier_price(0.03, 0.03, -0.0075, 1.0, True)
    with pytest.raises(ValueError, match=r"Invalid shifted Black strike \+ shift: must be finite and positive"):
        black_shifted_price(-0.005, -0.02, 0.25, 1.0, 0.01, False)
    with pytest.raises(ValueError, match=r"Invalid shifted Black forward \+ shift: must be finite and positive"):
        black_shifted_greeks(-0.02, 0.01, 0.25, 1.0, 0.01, True)


def test_forward_greeks_is_typed_with_pandas_exits() -> None:
    g = black76_greeks(100.0, 100.0, 0.2, 1.0, False)
    assert isinstance(g, ForwardGreeks)
    assert g.delta == pytest.approx(-0.460172162722971, abs=1e-12)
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
    # QuantLib 1.43 AnalyticHestonEngine with 192-point integration.
    assert call == pytest.approx(9.059506894704409, abs=1e-8)
    assert put == pytest.approx(6.162582014100266, abs=1e-8)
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
    # QuantLib Black price with the integrated deterministic variance.
    expected = 7.36275944022195
    assert heston_price(contract, dynamics) == pytest.approx(expected, abs=1e-12)
    with pytest.raises(ValueError, match="time_grid"):
        price_heston(
            contract,
            dynamics,
            {"num_paths": 4096, "seed": "7", "currency": "USD", "antithetic": False, "use_parallel": False},
        )
    grid = {"type": "times", "times": [0.0, 1.0]}
    settings = {
        "num_paths": 4096,
        "time_grid": grid,
        "seed": "7",
        "currency": "USD",
        "antithetic": False,
        "use_parallel": False,
    }
    estimate = price_heston(contract, dynamics, settings).estimate
    # Five standard errors from the truncated lognormal moments at 4096 paths.
    assert estimate.mean.amount == pytest.approx(expected, abs=0.8104668695792685)
    observed = price_heston(contract, dynamics, {**settings, "capture": {"mode": "sample", "count": 3, "seed": "6"}})
    assert observed.estimate.to_json() == estimate.to_json()
    states = observed.capture.paths.to_numpy()
    assert states.shape == (3, 2, 2)
    assert (states[:, 0, 0] == 100.0).all()
    assert (states[:, 0, 1] == 0.0).all()
    assert observed.capture.paths.mask().all()


@pytest.mark.parametrize("vol_of_vol", [1e-5, 1e-100])
def test_one_step_heston_recovers_forward_at_tiny_vol_of_vol(vol_of_vol: float) -> None:
    market = {"spot": 100.0, "strike": 100.0, "rate": 0.0, "dividend_yield": 0.0, "time_to_expiry": 0.08333333333333333}
    dynamics = HestonParams(v0=0.09, kappa=2.0, theta=0.01, vol_of_vol=vol_of_vol, rho=-0.7)
    grid = {"type": "uniform", "expiry": market["time_to_expiry"], "num_steps": 1}
    call, put = (
        price_heston(
            {**market, "option_type": side},
            dynamics,
            {
                "num_paths": 8192,
                "time_grid": grid,
                "seed": "7",
                "currency": "USD",
                "antithetic": False,
                "use_parallel": False,
            },
        ).estimate
        for side in ("call", "put")
    )
    # QuantLib Black limit at the one-month integrated variance, zero carry.
    # Five standard errors from truncated lognormal moments at 8192 paths.
    assert call.mean.amount == pytest.approx(3.3306335722820513, abs=0.28291956605606383)
    assert put.mean.amount == pytest.approx(3.3306335722820513, abs=0.25656367623800297)


def test_sabr_smile_single_strike_and_arbitrage_verdict_come_from_rust() -> None:
    smile = SabrSmile(SabrParameters(0.2, 0.5, 0.3, -0.2), 100.0, 1.0, "lognormal")
    strikes = [80.0, 90.0, 100.0, 110.0, 120.0]
    # Independent Decimal exact-CEV and Hagan midpoint quotes, Black convention.
    expected = [
        0.03861786331105466,
        0.028023864660766815,
        0.020138083333333334,
        0.02257592210561366,
        0.028563920145348875,
    ]
    assert [smile.implied_vol(k) for k in strikes] == pytest.approx(expected, abs=1e-12)
    assert smile.generate_smile(strikes) == pytest.approx(expected, abs=1e-12)
    report = smile.validate_no_arbitrage(strikes, 0.0)
    assert report.status == "passed"
    assert report.violations == []
    assert report.vol_surface_id == "sabr-smile"
    with pytest.raises(TypeError):
        smile.validate_no_arbitrage(strikes)  # type: ignore[call-arg]


@pytest.mark.parametrize("shift", ["auto", "AUTO", True])
def test_sabr_with_shift_rejects_strings_and_booleans(shift: object) -> None:
    with pytest.raises(ValueError, match="request"):
        SabrCalibrator({
            "residual_tolerance": 1e-12,
            "step_tolerance": 1e-12,
            "max_iterations": 2000,
            "nu_bounds": [0.001, 2.0],
            "rho_bounds": [-0.99, 0.99],
        }).calibrate({
            "forward": 0.03,
            "strikes": [0.01, 0.02, 0.03],
            "market_vols": [0.2, 0.19, 0.18],
            "time_to_expiry": 1.0,
            "beta": 0.5,
            "convention": "lognormal",
            "shift": shift,
            "mode": "free",
            "max_abs_quote_error": 1e-4,
        })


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
    market = {
        "spot": 100.0,
        "strike": 105.0,
        "rate": 0.03,
        "dividend_yield": 0.01,
        "volatility": 0.25,
        "time_to_expiry": 0.75,
        "option_type": "put",
    }
    # QuantLib 1.43 BlackCalculator, annual theta and per-unit vega and rhos.
    assert result.price == pytest.approx(10.51401990593468, abs=1e-12)
    assert bs_price(market) == pytest.approx(10.51401990593468, abs=1e-12)
    assert result.vol == 0.25
    assert isinstance(result.greeks, BsGreeks)
    for g in (result.greeks, bs_greeks(market)):
        assert g.delta == pytest.approx(-0.5151904646486103, abs=1e-12)
        assert g.gamma == pytest.approx(0.018267777743512306, abs=1e-12)
        assert g.vega == pytest.approx(34.25208326908557600, abs=1e-12)
        assert g.theta == pytest.approx(-4.362879018372336865, abs=1e-12)
        assert g.rho_r == pytest.approx(-46.52479977809677600, abs=1e-12)
        assert g.rho_q == pytest.approx(38.6392848486457700, abs=1e-12)


# QuantLib BlackCalculator for spot, undiscounted blackFormula and
# bachelierBlackFormula for forward premiums, prepared outside the tests.
@pytest.mark.parametrize(
    ("model", "vol", "premium"),
    [
        (BLACK_SCHOLES, 0.25, 10.51401990593468),
        (
            {
                "kind": "shifted_black",
                "forward": -0.005,
                "strike": 0.001,
                "shift": 0.03,
                "expiry": 2.0,
                "is_call": True,
            },
            0.3,
            0.0022842609505130465,
        ),
        (
            {"kind": "black76", "forward": 0.04, "strike": 0.035, "expiry": 2.0, "is_call": True},
            0.3,
            0.009104148002134983,
        ),
        (
            {"kind": "bachelier", "forward": -0.002, "strike": 0.001, "expiry": 1.5, "is_call": True},
            0.006,
            0.00167257897483642,
        ),
    ],
)
def test_option_calculation_implied_vol_inverts_each_model(
    model: dict[str, object], vol: float, premium: float
) -> None:
    priced = option_calculation({"model": model, "solve": {"kind": "price", "vol": vol}})
    solved = option_calculation({
        "model": model,
        "solve": {"kind": "implied_vol", "price": premium, "controls": IV_CONTROLS},
    })
    assert solved.vol == pytest.approx(vol, abs=1e-7)
    assert priced.price == pytest.approx(premium, rel=1e-12)
    assert solved.price == pytest.approx(premium, rel=1e-9)
    assert implied_vol(model, premium, IV_CONTROLS) == pytest.approx(vol, abs=1e-7)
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
            "solve": {"kind": "implied_vol", "price": 1.0, "controls": IV_CONTROLS},
        })


def test_zero_volatility_composite_retains_intrinsic_with_explicit_null_greeks() -> None:
    request = {
        "model": {"kind": "black76", "forward": 105.0, "strike": 100.0, "expiry": 1.0, "is_call": True},
        "solve": {"kind": "price", "vol": 0.0},
    }
    result = option_calculation(request)
    assert result.price == pytest.approx(5.0)
    assert result.greeks is None
    wire = json.loads(result.to_json())
    assert wire == {"price": 5.0, "vol": 0.0, "greeks": None}
    for corrupt in [{"price": -1.0}, {"vol": -1.0}, {"implied_vol": 0.0}]:
        with pytest.raises(ValueError, match=r"price|volatility|unknown field"):
            OptionCalculationResult.from_json(json.dumps({**wire, **corrupt}))


def test_delta_hedge_ledger_follows_a_short_call() -> None:
    call = OptionMarketParams(
        spot=100.0,
        strike=100.0,
        rate=0.05,
        dividend_yield=0.02,
        volatility=0.2,
        time_to_expiry=1.0,
        option_type="call",
    )
    ledger = delta_hedge(call, -1.0, date(2025, 1, 15), [("2025-01-22", 103.0)])
    assert ledger.quantity == -1.0
    opening, close = ledger.rows
    assert (opening.date, close.date) == (date(2025, 1, 15), date(2025, 1, 22))
    # Textbook Black-Scholes at 40 digits (mpmath), as in the Rust test: the
    # call is worth 9.2270 with delta 0.58685, then 10.9716 with 358 days left.
    expected = {
        "spot": 103.0,
        "option_value": 10.971618689151678,
        "delta": 0.641542014671016,
        "shares": 0.641542014671016,
        "cash": -55.115509508829176,
        "interest": -0.04742558407359678,
        "dividends": 0.02318463980072136,
        "pnl": -0.008300686866213917,
        "gamma_theta_pnl": -0.011915172237569897,
        "cumulative_pnl": -0.008300686866213917,
    }
    for name, value in expected.items():
        assert getattr(close, name) == pytest.approx(value, abs=1e-11), name
    assert opening.cash == pytest.approx(-49.45810910532235, abs=1e-11)

    frame = ledger.to_pandas()
    assert list(frame.columns) == ["date", *expected]
    assert frame["cash"].tolist() == [opening.cash, close.cash]
    assert DeltaHedgeLedger.from_json(ledger.to_json()) == ledger
    assert pickle.loads(pickle.dumps(ledger)) == ledger  # noqa: S301 - local round trip
    assert DeltaHedgeRow.from_json(close.to_json()) == close


@pytest.mark.parametrize(
    ("closes", "message"),
    [
        ([], "closing level"),
        ([("2025-01-15", 100.0)], "increase"),
        ([("2025-01-17", 100.0), ("2025-01-16", 100.0)], "increase"),
        ([("2025-01-16", 0.0)], "spot"),
        ([("2026-01-16", 100.0)], "past the option's expiry"),
    ],
)
def test_delta_hedge_rejects_unusable_closes(closes: list[tuple[str, float]], message: str) -> None:
    call = {
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.02,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "call",
    }
    with pytest.raises(ValueError, match=message):
        delta_hedge(call, -1.0, "2025-01-15", closes)
