"""Production audit calculations through the rebuilt canonical Python API."""

from __future__ import annotations

from datetime import date, timedelta
import json
import math
from pathlib import Path

import pytest

from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Bond, price_instrument


def _student_t_fixture(name: str) -> dict:
    fixtures = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/credit/tests/fixtures"
    return json.loads((fixtures / name).read_text())


def test_student_t_calibration_propagates_unresolved_tranche_marginals() -> None:
    from finstack_quant.calibration import CalibrationEnvelopeError, calibrate

    with pytest.raises(CalibrationEnvelopeError, match="marginal quadrature unresolved"):
        calibrate(_student_t_fixture("student_t_unresolved_calibration.json"))


def test_student_t_two_name_upfront_matches_bivariate_t_reference() -> None:
    from finstack_quant.calibration import calibrate

    result = json.loads(calibrate(_student_t_fixture("student_t_two_name_calibration.json")).to_json())["result"]
    (fit,) = result["final_market"]["student_t_fits"]
    assert (fit["id"], fit["quote_id"]) == ("TR1-DF", "TR1")
    assert fit["degrees_of_freedom"] == pytest.approx(32, abs=1e-6, rel=0)
    assert result["step_reports"]["T"]["max_residual"] < 1e-10


def _flat_carry_equity() -> dict:
    path = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_equity.json"
    fixture = json.loads(path.read_text())
    fixture["market"]["curves"][0]["knot_points"] = [[0, 1], [1, 1]]
    fixture["market"]["prices"]["DIV"]["unitless"] = 0
    return fixture


def test_american_put_iv_recovers_a_small_premium_without_an_underflowed_trial() -> None:
    path = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_equity.json"
    f = json.loads(path.read_text())
    spec = f["instrument"]["instrument"]["spec"]
    spec.update(strike=50, option_type="put", exercise_style="american")
    spec["instrument_pricing_overrides"] = {
        "market_quotes": {"implied_volatility": 0.2},
        "model_config": {"tree_steps": 201},
    }
    market = MarketContext.from_json(json.dumps(f["market"]))
    pv = price_instrument(f["instrument"], market, f["as_of"], "black76", []).value.amount
    assert 0.0 < pv < 0.001
    spec["instrument_pricing_overrides"]["market_quotes"] = {"quoted_premium": pv}
    result = price_instrument(f["instrument"], market, f["as_of"], "black76", ["implied_vol"])
    assert result.get_metric("implied_vol") == pytest.approx(0.2, abs=1e-8)


def test_bermudan_exercise_after_dividend_uses_ex_dividend_spot() -> None:
    f = _flat_carry_equity()
    spec = f["instrument"]["instrument"]["spec"]
    spec.update(
        option_type="call",
        strike=99,
        exercise_style="bermudan",
        exercise_dates=["2025-07-02"],
        discrete_dividends=[["2025-07-01", 3]],
    )
    controls = {"tree_steps": 201}
    spec["instrument_pricing_overrides"] = {"model_config": controls}
    market = MarketContext.from_json(json.dumps(f["market"]))
    assert price_instrument(f["instrument"], market, f["as_of"], "black76", []).value.amount == pytest.approx(
        6.846724486800689, abs=1e-9
    )
    controls["tree_node_budget"] = 67160
    with pytest.raises(RuntimeError, match="node evaluations"):
        price_instrument(f["instrument"], market, f["as_of"], "black76", [])


def test_one_day_rough_heston_premium_requires_resolved_tail() -> None:
    f = _flat_carry_equity()
    spec = f["instrument"]["instrument"]["spec"]
    spec.update(exercise_style="european", option_type="call", expiry="2025-01-02")
    spec["instrument_pricing_overrides"] = {
        "model_config": {"rough_heston_fourier": {"price_abs_tol": 1e-4, "price_rel_tol": 1e-3}}
    }
    for key, value in {"V0": 0.01, "KAPPA": 2, "THETA": 0.01, "SIGMA_V": 1e-8, "RHO": 0, "HURST": 0.1}.items():
        f["market"]["prices"][f"ROUGH_HESTON_{key}"] = {"unitless": value}
    market = MarketContext.from_json(json.dumps(f["market"]))
    try:
        premium = price_instrument(f["instrument"], market, f["as_of"], "rough_heston_fourier", []).value.amount
    except (ValueError, RuntimeError) as error:
        if not any(label in str(error).lower() for label in ("converg", "frequency tail", "tail enclosure")):
            raise
    else:
        assert premium == pytest.approx(0.2088157, abs=1e-4)


@pytest.mark.parametrize(("kind", "model"), [("swaption", "normal"), ("cap_floor", "black76")])
def test_zero_normal_volatility_preserves_price_and_rejects_live_cash_greeks(kind: str, model: str) -> None:
    base = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/instruments"
    market = MarketContext.from_json((base / "pricing-market.json").read_text())
    trade = json.loads((base / f"json_examples/{kind}.json").read_text())
    spec = trade["instrument"]["spec"]
    spec["vol_model" if kind == "swaption" else "vol_type"] = "normal"
    spec["instrument_pricing_overrides"] = {"market_quotes": {"implied_volatility": 0.0}}

    assert price_instrument(trade, market, "2023-12-28", model, []).value.amount > 0
    for metric in ("delta", "gamma", "vega"):
        with pytest.raises(ValueError, match="quote Greeks are unavailable at zero volatility"):
            price_instrument(trade, market, "2023-12-28", model, [metric])


def _callable_range_case() -> tuple[dict, dict, dict]:
    base = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/instruments"
    trade = json.loads((base / "json_examples/callable_range_accrual.json").read_text())
    market = json.loads((base / "pricing-market.json").read_text())
    controls = {"mc_paths": 32, "mc_seed_scenario": "registry-pr020", "hw1f_mean_reversion": 0.03, "hw1f_sigma": 0.01}
    trade["instrument"]["spec"]["instrument_pricing_overrides"] = {"model_config": controls}
    return trade, market, controls


def test_callable_hull_white_requires_independent_policy_training_groups() -> None:
    trade, market_data, controls = _callable_range_case()
    market = MarketContext.from_json(json.dumps(market_data))
    for groups, expected in [(1, "training.*(two|2)"), (2, "training groups|decision basis")]:
        controls["hw1f_training_groups"] = groups
        with pytest.raises(ValueError, match=expected):
            price_instrument(trade, market, "2023-12-28", "monte_carlo_hull_white_1f", [])
    controls["hw1f_training_groups"] = 64
    result = price_instrument(trade, market, "2023-12-28", "monte_carlo_hull_white_1f", [])
    assert math.isfinite(result.value.amount)


def test_hull_white_unit_redemption_discounts_through_a_seven_day_curve_turn() -> None:
    trade, market_data, controls = _callable_range_case()
    as_of = date(2023, 12, 28)
    dates = [(as_of + timedelta(days=d)).isoformat() for d in (90, 180, 270, 365)]

    def discount(days: int) -> float:
        return math.exp(-(0.03 * days + 0.02 * min(7, max(0, days - 100))) / 365)

    curve = next(curve for curve in market_data["curves"] if curve["id"] == "USD-OIS")
    curve["knot_points"] = [[d / 365, discount(d)] for d in (0, 100, 107, 365)]
    spec = trade["instrument"]["spec"]
    spec["range_accrual"].update(
        start_date=as_of.isoformat(),
        observation_dates=dates,
        payment_date=dates[-1],
        coupon_rate=0,
        notional={"amount": "100", "currency": "USD"},
    )
    spec["call_provision"] = {"call_dates": [dates[-1]], "lockout_end": as_of.isoformat(), "price_pct_of_par": 100}
    controls.update(
        mc_paths=64, mc_seed_scenario="curve-turn", hw1f_mean_reversion=0.10, hw1f_sigma=1e-6, hw1f_training_groups=8
    )
    market = MarketContext.from_json(json.dumps(market_data))
    result = price_instrument(trade, market, as_of, "monte_carlo_hull_white_1f", [])
    assert result.value.amount == pytest.approx(100 * discount(365), abs=1e-4)


def test_structured_credit_constructor_derives_first_payment() -> None:
    from finstack_quant.valuations.instruments import StandardDealParams, StructuredCredit
    from tests.tests_typed_helpers import structured_credit_pool, structured_credit_tranches

    deal = StructuredCredit.new_standard(
        "abs",
        StandardDealParams(
            id="NEW-ABS",
            pool=structured_credit_pool(),
            tranches=structured_credit_tranches(),
            closing_date=date(2026, 9, 9),
            maturity=date(2031, 1, 15),
            discount_curve_id="USD-OIS",
        ),
    )
    assert deal.first_payment_date == date(2026, 10, 9)


def test_structured_credit_rejects_retired_behavior_overrides() -> None:  # schema-rejection-test: behavior_overrides
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["behavior_overrides"] = {"recovery_rate": 0.7, "recovery_lag_months": 9}
    market = MarketContext.from_json(json.dumps(fixture["market"]))
    with pytest.raises(ValueError, match="behavior_overrides"):
        price_instrument(fixture["instrument"], market, fixture["as_of"], "discounting", [])


def test_structured_credit_inactive_reinvestment_matches_no_reinvestment() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["prepayment_spec"] = {"cpr": 0.36, "curve": "constant"}
    spec["default_spec"] = {"cdr": 0.0, "curve": "constant"}
    market = MarketContext.from_json(json.dumps(fixture["market"]))

    def value() -> float:
        return price_instrument(fixture["instrument"], market, fixture["as_of"], "discounting", []).value.amount

    expected = value()
    spec["pool"]["reinvestment_period"] = {
        "end": "2030-01-01",
        "is_active": False,
        "criteria": {"max_price_pct": 100.0, "min_yield": 0.0},
    }
    assert value() == pytest.approx(expected, abs=1e-6)


@pytest.mark.parametrize(("end_date", "period_days"), [("2024-04-02", [91]), ("2025-01-02", [91, 91, 92, 92])])
@pytest.mark.parametrize(("max_price", "min_yield"), [(99.0, 0.0), (100.0, 0.5)])
def test_structured_credit_ineligible_reinvestment_conserves_cash(
    max_price: float, min_yield: float, end_date: str, period_days: list[int]
) -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    fixture["as_of"] = spec["closing_date"] = "2024-01-02"
    spec["first_payment_date"] = "2024-04-02"
    spec["maturity"] = spec["pool"]["assets"][0]["maturity"] = end_date
    spec["prepayment_spec"] = {"cpr": 0.36, "curve": "constant"}
    spec["default_spec"] = {"cdr": 0.0, "curve": "constant"}
    tranche = spec["tranches"]["tranches"][0]
    tranche.update(seniority="equity", coupon={"fixed": {"rate": 0.0}}, maturity=end_date)
    spec["pool"]["reinvestment_period"] = {
        "end": end_date,
        "is_active": True,
        "criteria": {
            "max_price_pct": max_price,
            "min_yield": min_yield,
        },
    }
    # A zero discount curve makes the independent comparison a cash identity.
    for curve in fixture["market"]["curves"]:
        if curve["type"] == "discount":
            curve["base"] = fixture["as_of"]
            curve["knot_points"] = [[0.0, 1.0], [20.0, 1.0]]
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "discounting",
        [],
    )
    q = 0.64**0.25
    expected = 100_000_000.0 * (1.0 + 0.07 * sum(q**i * days / 360.0 for i, days in enumerate(period_days)))
    assert result.value.amount == pytest.approx(expected, abs=1e-6)


def test_structured_credit_predefaulted_collateral_pays_recovery_once() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    asset = fixture["instrument"]["instrument"]["spec"]["pool"]["assets"][0]
    asset.update(
        defaulted=True, default_date=fixture["as_of"], recovery_amount={"amount": "70000000", "currency": "USD"}
    )
    fixture["market"]["curves"][0]["knot_points"] = [[0.0, 1.0], [20.0, 1.0]]
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "discounting",
        [],
    )
    assert result.value.amount == pytest.approx(70_000_000.0, abs=1e-6)


def test_active_volatility_override_separates_scalar_and_node_risk() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_equity.json"
        ).read_text()
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["exercise_style"] = "european"
    spec["strike"] = 120.0
    metrics = ["vega", "vanna", "volga", "bucketed_vega"]

    def price() -> ValuationResult:
        return price_instrument(
            fixture["instrument"],
            MarketContext.from_json(json.dumps(fixture["market"])),
            fixture["as_of"],
            "black76",
            metrics,
        )

    reference = price()
    spec["instrument_pricing_overrides"] = {"market_quotes": {"implied_volatility": 0.2}}
    for remove_surface in [False, True]:
        if remove_surface:
            fixture["market"]["surfaces"] = []
        result = price()
        for metric in ["vega", "vanna", "volga"]:
            assert abs(reference.get_metric(metric)) > 1e-8
            assert result.get_metric(metric) == pytest.approx(reference.get_metric(metric), abs=1e-10)
        assert result.get_metric("bucketed_vega") == 0.0
        assert result.get_metric("bucketed_vega_residual") == result.get_metric("vega")
        assert result.metric_units()["bucketed_vega_residual"] == "currency"


def test_fx_pinned_fixing_precedes_global_quote_in_either_orientation() -> None:
    fx = FxMatrix("USD")
    fx.set_quotes([("USD", "EUR", 0.8)])
    fx.set_quote_on("EUR", "USD", "2025-01-02", "cashflow_date", 1.3)
    assert fx.rate("EUR", "USD", "2025-01-02", "cashflow_date").rate == 1.3
    assert fx.rate("USD", "EUR", "2025-01-02", "cashflow_date").rate == 1 / 1.3
    fx.set_quotes([("USD", "GBP", 0.8)])
    cross = fx.rate("EUR", "GBP", "2025-01-02", "cashflow_date")
    assert cross.rate == pytest.approx(1.3 * 0.8)
    assert cross.triangulated


def test_zero_rate_bond_risk_can_cross_into_negative_rates() -> None:
    import math

    as_of = date(2025, 1, 2)
    bond = Bond.fixed("ZERO-RATE-RISK", Money(100.0, "USD"), 0.0, as_of, date(2026, 1, 2), "none", "FLAT")
    payload = json.loads(bond.to_json())
    payload["instrument"]["spec"]["settlement_days"] = 0
    payload["instrument"]["spec"]["cashflow_spec"]["fixed"]["business_day_convention"] = "unadjusted"
    bond = Bond.from_json(json.dumps(payload))
    market = MarketContext().insert(DiscountCurve.flat("FLAT", as_of, 0.0, "act_365f"))
    result = price_instrument(bond, market, as_of, metrics=["dv01"])
    assert result.get_metric("dv01") == pytest.approx(-100.0 * math.sinh(0.0001), abs=1e-9)


def test_icma_mid_coupon_duration_and_convexity() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_icma.json"
        ).read_text()
    )
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        "2024-05-31",
        "discounting",
        ["ytm", "duration_mac", "convexity", "z_spread"],
    )
    base = 1.0 + result.get_metric("ytm") / 2.0
    # Half of the Feb-29/Aug-31 reference coupon is accrued: dirty price 101.
    first = 2.0 / base**0.5
    last = 102.0 / base**1.5
    assert result.get_metric("duration_mac") == pytest.approx((0.25 * first + 0.75 * last) / 101.0, abs=1e-9)
    assert result.get_metric("convexity") == pytest.approx(
        (0.25 * 0.75 * first + 0.75 * 1.25 * last) / base**2 / 10100.0, abs=1e-10
    )
    assert result.get_metric("z_spread") > 0.0


def test_normal_sabr_beta_zero_uses_arithmetic_moneyness() -> None:
    import math

    from finstack_quant.models.volatility import SabrParameters

    alpha, nu, rho, expiry = 0.008, 0.7, -0.35, 2.0
    params = SabrParameters(alpha, 0.0, nu, rho)
    # Hagan beta=0 normal expansion: z = nu * (F-K) / alpha.
    for forward, strike in [(-0.01, -0.006), (-0.002, 0.002), (0.01, 0.014)]:
        z = nu * (forward - strike) / alpha
        chi = math.log((math.sqrt(1 - 2 * rho * z + z * z) + z - rho) / (1 - rho))
        expected = alpha * z / chi * (1 + (2 - 3 * rho * rho) * nu * nu * expiry / 24)
        assert params.implied_vol(forward, strike, expiry, "normal") == pytest.approx(expected, abs=1e-14)


def test_sabr_fit_rejects_large_quote_error() -> None:
    from finstack_quant.models.volatility import SabrCalibrator

    with pytest.raises(RuntimeError, match="no acceptable"):
        SabrCalibrator().calibrate(
            100.0, [90.0, 95.0, 100.0, 105.0, 110.0], [0.22, 0.20, 0.19, 0.195, 0.21], 1.0, 0.5, "black_lognormal"
        )


def test_clamped_cube_preserves_quote_and_invalid_domain() -> None:

    from finstack_quant.core.market_data import SabrParameterData, VolCube
    from finstack_quant.models.volatility import get_cube_vol, get_cube_vol_clamped

    low = VolCube("LOW", [1.0], [5.0], [SabrParameterData(0.0001, 1.0, 0.3, 0.0)], [0.02])
    assert get_cube_vol_clamped(low, 1.0, 5.0, 0.02, "lognormal") == pytest.approx(
        get_cube_vol(low, 1.0, 5.0, 0.02, "lognormal"), abs=1e-14
    )
    invalid = VolCube("INVALID", [1.0], [5.0], [SabrParameterData(0.008, 0.5, 0.3, 0.0)], [-0.01])
    with pytest.raises(ValueError, match=r"(?i)positive"):
        get_cube_vol_clamped(invalid, 1.0, 5.0, -0.01, "lognormal")


def test_hull_white_requires_a_quote_fit_budget() -> None:
    from finstack_quant.calibration.hull_white import CapFloorCalibrationConfig

    with pytest.raises(TypeError):
        CapFloorCalibrationConfig(fixed_kappa=0.05)


def test_hull_white_partial_coupon_spread_through_json_pricer() -> None:
    import math

    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_hw.json"
        ).read_text()
    )
    as_of = date.fromisoformat(fixture["as_of"])
    expiry = date(2026, 4, 1)
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "hull_white_1f",
        [],
    )
    expected = 0.0
    start = expiry
    for end in [date(2027, 1, 1), date(2028, 1, 1)]:
        tau = (end - start).days / 365
        expected += (math.expm1(0.04 * tau) + (0.01 - 0.02) * tau) * math.exp(-0.04 * (end - as_of).days / 365)
        start = end
    assert result.value.amount == pytest.approx(expected * 10_000_000, abs=0.01)


def test_hull_white_quote_budget_controls_fit_and_survives_pickle() -> None:
    import math
    import pickle

    from finstack_quant.calibration.hull_white import (
        CapFloorCalibrationConfig,
        CapFloorQuote,
        calibrate_hull_white_to_cap_floors,
    )

    curve = DiscountCurve.flat("HW", date(2025, 1, 1), 0.03, "act_365f")
    strike = math.expm1(0.03 * 0.25) / 0.25
    quotes = [CapFloorQuote(5.0, strike, vol, True, True) for vol in [0.009, 0.010, 0.011]]
    results = []
    for budget in [0.0005, 0.0011]:
        config = CapFloorCalibrationConfig(budget, frequency="quarterly", fixed_kappa=0.05)
        config = pickle.loads(pickle.dumps(config))  # noqa: S301 - locally constructed round-trip fixture
        assert config.fit_tolerance == budget
        results.append(calibrate_hull_white_to_cap_floors(curve, quotes, config))
    assert results[0][0].sigma == results[1][0].sigma
    assert not results[0][1].success
    assert results[1][1].success
    assert results[1][1].max_residual == pytest.approx(0.001, abs=1e-8)


def test_inflation_reference_months_compounding_and_registry_contracts() -> None:
    from finstack_quant.core.dates import DayCount
    from finstack_quant.core.market_data import InflationIndex, InflationObservation
    from finstack_quant.valuations.market import ConventionRegistry

    index = InflationIndex(
        "US-CPI",
        [
            InflationObservation("2024-10-01", 300.0, "2024-11-13"),
            InflationObservation("2024-11-01", 303.0, "2024-12-11"),
        ],
        "USD",
        "2025-01-16",
    )
    assert index.qualified_monthly_observation(2024, 10, "2025-01-16") == 300.0
    assert DayCount.ONE_ONE.year_fraction(date(2024, 1, 1), date(2029, 1, 1)) == 1.0
    registry = ConventionRegistry()
    assert registry.require_inflation_swap("USD-CPI").day_count == "one_one"
    assert registry.require_inflation_swap("USD-CPI").interpolation == "linear"
    assert registry.require_inflation_swap("UK-RPI").calendar_id == "gblo"
    assert registry.resolve_cds("JPY", "isda_as").day_count == "act_360"
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_inflation.json"
        ).read_text()
    )

    market = MarketContext.from_json(json.dumps(fixture["market"]))

    def price() -> ValuationResult:
        return price_instrument(fixture["instrument"], market, fixture["as_of"], "discounting", [])

    expected = 1_000_000 * (0.10 - (1.02**5 - 1))
    assert price().value.amount == pytest.approx(expected, abs=1e-7)
    del fixture["instrument"]["instrument"]["spec"]["base_cpi"]
    with pytest.raises(ValueError, match="US-CPI"):
        price()


def test_convertible_clean_exercise_and_variable_conversion() -> None:
    from finstack_quant.valuations.instruments import ConvertibleBond

    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_convertible.json"
        ).read_text()
    )
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "tree",
        [],
    )
    assert result.value.amount == pytest.approx(1000 + 50 * 90 / 365, abs=1e-8)
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["conversion"]["policy"] = {
        "mandatory_variable": {
            "conversion_date": spec["maturity"],
            "lower_conversion_price": 80.0,
            "upper_conversion_price": 120.0,
        }
    }
    bond = ConvertibleBond.from_json(json.dumps(fixture["instrument"]))
    for spot, expected in [(40.0, 0.5), (90.0, 1.0), (180.0, 1.5)]:
        fixture["market"]["prices"]["AAPL"]["unitless"] = spot
        market = MarketContext.from_json(json.dumps(fixture["market"]))
        assert bond.parity(market) == pytest.approx(expected, abs=1e-12)
        assert bond.conversion_premium(market, 1100.0) == pytest.approx(1100 / (1000 * expected) - 1, abs=1e-12)


def test_convertible_cross_gamma_uses_the_effective_volatility_quote() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_convertible.json"
        ).read_text()
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["call_put"] = None
    spec["cashflow_spec"]["fixed"]["rate"] = "0"
    spec["conversion"]["ratio"] = 10.0

    def price(spot: float, vol: float, metrics: list[str]) -> ValuationResult:
        fixture["market"]["prices"]["AAPL"]["unitless"] = spot
        fixture["market"]["prices"]["AAPL-VOL"]["unitless"] = vol
        return price_instrument(
            fixture["instrument"],
            MarketContext.from_json(json.dumps(fixture["market"])),
            fixture["as_of"],
            "tree",
            metrics,
        )

    expected = (
        price(90.9, 0.41, []).value.amount
        - price(90.9, 0.39, []).value.amount
        - price(89.1, 0.41, []).value.amount
        + price(89.1, 0.39, []).value.amount
    ) / 4.0
    assert abs(expected) > 1e-8
    assert price(90.0, 0.4, ["cross_gamma_spot_vol"]).get_metric("cross_gamma_spot_vol") == pytest.approx(
        expected, abs=1e-8
    )
    spec["instrument_pricing_overrides"] = {"market_quotes": {"implied_volatility": 0.4}}
    assert price(90.0, 0.1, ["cross_gamma_spot_vol"]).get_metric("cross_gamma_spot_vol") == pytest.approx(
        expected, abs=1e-8
    )


def test_mortgage_settlement_seasoned_io_and_financing() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_mortgage.json"
        ).read_text()
    )

    market = MarketContext.from_json(json.dumps(fixture["market"]))

    def price(name: str, metrics: list[str]) -> ValuationResult:
        return price_instrument(fixture[name], market, fixture["as_of"], "discounting", metrics)

    # 1000 purchased current face, a full monthly 4% coupon, less ten days' accrued interest.
    assert price("tba", []).value.amount == pytest.approx(1000 * 0.04 * (1 / 12 - 10 / 360), abs=1e-9)
    # Seasoned IO has 60000 reference balance, not the original 100000.
    assert price("cmo", []).value.amount == pytest.approx(60000 * 0.01 / 12, abs=1e-9)
    mbs = price("mbs", ["duration_mod", "dv01"])
    assert mbs.get_metric("duration_mod") > 0
    assert mbs.get_metric("dv01") < 0
    roll = price("roll", ["implied_financing_rate", "roll_specialness"])
    # With a zero-rate discount curve and no repo override, reference financing is zero.
    assert roll.get_metric("roll_specialness") == pytest.approx(
        -roll.get_metric("implied_financing_rate") * 10000, abs=1e-9
    )


def test_tba_delivery_excludes_prior_receivable_and_adjusts_payment_date() -> None:
    import math

    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_mortgage.json"
        ).read_text()
    )
    fixture["tba"]["instrument"]["spec"]["assumed_pool"]["issue_date"] = "2025-01-01"
    fixture["market"]["curves"][0]["knot_points"] = [[0.0, 1.0], [40.0, math.exp(-0.04 * 40)]]
    result = price_instrument(
        fixture["tba"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "discounting",
        [],
    )
    # March coupon pays April 27 (April 25 is Saturday). February's payment is the seller's.
    payment_time = (date(2026, 4, 27) - date(2026, 3, 1)).days / 365
    expected = (1000 + 1000 * 0.04 / 12) * math.exp(-0.04 * payment_time)
    expected -= (1000 + 1000 * 0.04 * 10 / 360) * math.exp(-0.04 * 10 / 365)
    assert result.value.amount == pytest.approx(expected, abs=1e-9)


def test_credit_tranche_loss_and_complete_issuer_coverage() -> None:
    valuations = Path(__file__).resolve().parents[2] / "finstack-quant/valuations"
    f = json.loads((valuations / "tests/fixtures/production_credit_tranche.json").read_text())
    # The SciPy reference pins live with the Rust test that shares them, in the credit crate.
    reference = json.loads((valuations / "credit/tests/fixtures/production_tranche_loss_reference.json").read_text())
    result = price_instrument(
        f["instrument"],
        MarketContext.from_json(json.dumps(f["market"])),
        f["as_of"],
        "hazard_rate",
        ["expected_loss"],
    )
    # Index-sized homogeneous pools use the exact conditional binomial, so the
    # independent SciPy binomial-CDF case for this fixture's pool is the pin.
    case = next(
        c for c in reference["cases"] if (c["n"], c["pd"], c["correlation"], c["cap"]) == (125, 0.01, 0.3, 0.03)
    )
    assert result.get_metric("expected_loss") == pytest.approx(1e6 * case["expected_loss"], abs=2e-4)
    f["market"]["credit_indices"][0]["num_constituents"] = 2
    f["market"]["credit_indices"][0]["issuer_credit_curve_ids"] = {"A": "HZ"}
    with pytest.raises(ValueError, match=r"complete coverage|num_constituents"):
        MarketContext.from_json(json.dumps(f["market"]))


def test_bespoke_cds_frequency_and_stub_price_the_configured_payments() -> None:
    import math

    from finstack_quant.valuations.instruments import PremiumLegSpec

    f = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_cds_premium.json"
        ).read_text()
    )
    market = MarketContext.from_json(json.dumps(f["market"]))
    for stub, dates in [
        ("short_front", [date(2025, 4, 1), date(2025, 10, 1), date(2026, 4, 1)]),
        ("long_front", [date(2025, 10, 1), date(2026, 4, 1)]),
    ]:
        premium = f["instrument"]["instrument"]["spec"]["premium_leg"]
        premium["stub"] = stub
        assert PremiumLegSpec.from_json(json.dumps(premium)).date_regime == "bespoke"
        value = price_instrument(f["instrument"], market, f["as_of"], "hazard_rate", []).value.amount
        previous = date(2025, 1, 1)
        expected = 0.0
        for payment in dates:
            expected -= (
                10.0 * (payment - previous).days / 360 * math.exp(-0.03 * (payment - date(2025, 1, 1)).days / 365)
            )
            previous = payment
        assert value == pytest.approx(expected, abs=1e-10)


def test_cds_option_exercise_payment_cannot_precede_expiry() -> None:
    f = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_cds_option.json"
        ).read_text()
    )
    f["instrument"]["instrument"]["spec"]["exercise_settlement_date"] = "2025-12-31"
    market = MarketContext.from_json(json.dumps(f["market"]))
    with pytest.raises((ValueError, RuntimeError), match=r"exercise_settlement_date.*expiry"):
        price_instrument(f["instrument"], market, f["as_of"], "cds_spread_quadrature", [])


def test_structured_credit_representative_collateral_preserves_pv() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    pool = fixture["instrument"]["instrument"]["spec"]["pool"]
    market = MarketContext.from_json(json.dumps(fixture["market"]))

    def value() -> float:
        return price_instrument(fixture["instrument"], market, fixture["as_of"], "discounting", []).value.amount

    expected = value()
    asset = pool["assets"].pop()
    pool["rep_lines"] = [
        {
            "id": "REP",
            "asset_type": asset["asset_type"],
            "balance": asset["balance"],
            "rate": asset["rate"],
            "spread_bp": asset["spread_bp"],
            "forward_curve_id": asset["forward_curve_id"],
            "maturity": asset["maturity"],
            "seasoning_months": 0,
            "day_count": asset["day_count"],
            "cpr": None,
            "cdr": None,
            "recovery_rate": None,
        }
    ]
    assert value() == pytest.approx(expected, abs=1e-6)
    pool["assets"].append(asset)
    with pytest.raises(ValueError, match="exactly one of assets, representative lines or instruments"):
        value()


def test_structured_credit_enhancement_includes_current_collateral_and_reserve() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["tranches"]["tranches"][0]["current_balance"]["amount"] = "80000000"
    spec["pool"]["reserve_account"]["amount"] = "20000000"
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "discounting",
        ["abs_ce_level"],
    )
    assert result.get_metric("abs_ce_level") == pytest.approx(100.0 / 3.0, abs=1e-12)
