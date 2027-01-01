"""Production audit calculations through the rebuilt canonical Python API.

``goldens/python/test_host_valuations.py`` holds the audit cases with independent values.
"""

from __future__ import annotations

from datetime import date
import json
import math
from pathlib import Path

import pytest

from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import price_instrument

_USD_SERIES = {
    "series_id": "US-CPI-U",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "USD",
    "selection": "first",
}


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


def test_american_put_iv_rejects_non_european_exercise() -> None:
    path = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_equity.json"
    f = json.loads(path.read_text())
    spec = f["instrument"]["instrument"]["spec"]
    spec.update(strike=50, option_type="put", exercise_style="american")
    spec["instrument_pricing_overrides"] = {
        "market_quotes": {"implied_volatility": 0.2},
        "model_config": {"tree_steps": 201},
    }
    market = MarketContext.from_json(json.dumps(f["market"]))
    pv = price_instrument(f["instrument"], market, f["as_of"], "tree", []).value.amount
    # QuantLib 1.43 BinomialVanillaEngine("lr", 201) on these inputs.
    # The USD tolerance covers floating-point differences in the rollback.
    premium = 0.000506481399202174
    assert pv == pytest.approx(premium, abs=1e-12)
    # A distinct starting surface makes a solver that simply echoes sigma fail.
    f["market"]["surfaces"][0]["vols_row_major"] = [0.31] * 9
    market = MarketContext.from_json(json.dumps(f["market"]))
    spec["instrument_pricing_overrides"]["market_quotes"] = {"quoted_premium": premium}
    spec["metric_pricing_overrides"] = {
        "iv_controls": {
            "max_vol": 5.0,
            "vol_tol": 1e-12,
            "price_abs_tol": 1e-8,
            "price_rel_tol": 1e-10,
            "max_iterations": 100,
        }
    }
    with pytest.raises(ValueError, match="equity implied_vol requires a live European Black-Scholes option"):
        price_instrument(f["instrument"], market, f["as_of"], "tree", ["implied_vol"])


def test_bermudan_exercise_after_dividend_uses_ex_dividend_spot() -> None:
    f = _flat_carry_equity()
    spec = f["instrument"]["instrument"]["spec"]
    spec.update(
        option_type="call",
        strike=99,
        exercise_style="bermudan",
        exercise_dates=["2025-07-02"],
        discrete_dividends=[
            {
                "event_id": "div-1",
                "ex_date": "2025-07-01",
                "pay_date": "2025-07-01",
                "amount": {"amount": "3.0", "currency": "USD"},
            }
        ],
    )
    controls = {"tree_steps": 201, "tree_node_budget": 67_161}
    spec["instrument_pricing_overrides"] = {"model_config": controls}
    market = MarketContext.from_json(json.dumps(f["market"]))
    assert price_instrument(f["instrument"], market, f["as_of"], "tree", []).value.amount == pytest.approx(
        6.846724486800689, abs=1e-9
    )
    controls["tree_node_budget"] = 67_160
    with pytest.raises(RuntimeError, match=r"requires 365 steps.+exceeding 67160 node evaluations"):
        price_instrument(f["instrument"], market, f["as_of"], "tree", [])


def test_one_day_rough_heston_premium_requires_resolved_tail() -> None:
    f = _flat_carry_equity()
    spec = f["instrument"]["instrument"]["spec"]
    spec.update(exercise_style="european", option_type="call", expiry="2025-01-02")
    spec["instrument_pricing_overrides"] = {
        "model_config": {"rough_heston_fourier": {"price_abs_tol": 1e-4, "price_rel_tol": 1e-3}}
    }
    f["market"]["stochastic_vol_models"] = [
        {
            "underlying": spec["underlying_ticker"],
            "base_date": f["as_of"],
            "day_count": "act_365f",
            "parameters": {
                "type": "rough_heston",
                "v0": 0.01,
                "kappa": 2.0,
                "theta": 0.01,
                "vol_of_vol": 1e-8,
                "rho": 0.0,
                "hurst": 0.1,
            },
        }
    ]
    market = MarketContext.from_json(json.dumps(f["market"]))
    premium = price_instrument(f["instrument"], market, f["as_of"], "rough_heston_fourier", []).value.amount
    # Black-Scholes limit at 10% volatility with the configured absolute tail budget.
    assert premium == pytest.approx(0.2088157, abs=1e-4)


@pytest.mark.parametrize(("kind", "model"), [("swaption", "normal"), ("cap_floor", "normal")])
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
    spec["loss_recognition"] = "at_liquidation"
    spec["loss_allocation"] = "par_preserving"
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


def test_structured_credit_predefaulted_collateral_pays_recovery_once() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    fixture["instrument"]["instrument"]["spec"]["loss_recognition"] = "at_liquidation"
    fixture["instrument"]["instrument"]["spec"]["loss_allocation"] = "par_preserving"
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

    def price(requested: list[str] | None = None) -> ValuationResult:
        return price_instrument(
            fixture["instrument"],
            MarketContext.from_json(json.dumps(fixture["market"])),
            fixture["as_of"],
            "black_scholes",
            metrics if requested is None else requested,
        )

    reference = price()
    spec["instrument_pricing_overrides"] = {"market_quotes": {"implied_volatility": 0.2}}
    for remove_surface in [False, True]:
        if remove_surface:
            fixture["market"]["surfaces"] = []
        result = price(["vega", "vanna", "volga"])
        for metric in ["vega", "vanna", "volga"]:
            assert abs(reference.get_metric(metric)) > 1e-8
            assert result.get_metric(metric) == pytest.approx(reference.get_metric(metric), abs=1e-10)
        assert "bucketed_vega_residual" not in result.metrics
        with pytest.raises(ValueError, match="not applicable"):
            price(["bucketed_vega"])


def test_fx_pinned_fixing_precedes_global_quote_in_either_orientation() -> None:
    fx = FxMatrix("USD")
    fx.set_quotes([("USD", "EUR", 0.8)])
    fx.set_quote_on("EUR", "USD", "2025-01-02", "cashflow_date", 1.3)
    assert fx.rate("EUR", "USD", "2025-01-02", "cashflow_date").rate == 1.3
    assert fx.rate("USD", "EUR", "2025-01-02", "cashflow_date").rate == 0.7692307692307692
    fx.set_quotes([("USD", "GBP", 0.8)])
    cross = fx.rate("EUR", "GBP", "2025-01-02", "cashflow_date")
    assert cross.rate == pytest.approx(1.04)
    assert cross.triangulated


def test_normal_sabr_beta_zero_uses_arithmetic_moneyness() -> None:
    from finstack_quant.models.volatility import SabrParameters

    alpha, nu, rho, expiry = 0.008, 0.7, -0.35, 2.0
    params = SabrParameters(alpha, 0.0, nu, rho)
    # Hagan normal beta-zero expansion at a fixed -40 bp arithmetic spread.
    for forward, strike in [(-0.01, -0.006), (-0.002, 0.002), (0.01, 0.014)]:
        assert params.implied_vol(forward, strike, expiry, "normal") == pytest.approx(0.008172664416228156, abs=1e-14)


def test_sabr_fit_rejects_large_quote_error() -> None:
    from finstack_quant.models.volatility import SabrCalibrator

    with pytest.raises(RuntimeError, match="no deterministic SABR start fits every quote"):
        SabrCalibrator({
            "residual_tolerance": 1e-12,
            "step_tolerance": 1e-12,
            "max_iterations": 2000,
            "nu_bounds": [0.001, 2.0],
            "rho_bounds": [-0.99, 0.99],
        }).calibrate({
            "forward": 100.0,
            "strikes": [90.0, 95.0, 100.0, 105.0, 110.0],
            "market_vols": [0.22, 0.20, 0.19, 0.195, 0.21],
            "time_to_expiry": 1.0,
            "beta": 0.5,
            "convention": "lognormal",
            "mode": "free",
            "shift": None,
            "max_abs_quote_error": 1e-4,
        })


def test_clamped_cube_preserves_quote_and_invalid_domain() -> None:

    from finstack_quant.core.market_data import SabrParameterData, VolCube
    from finstack_quant.models.volatility import get_cube_vol, get_cube_vol_clamped

    low = VolCube("LOW", [1.0], [5.0], [SabrParameterData(0.0001, 1.0, 0.3, 0.0)], [0.02])
    # Independent beta-one ATM reference from sabr_smile_reference.sabr_float.
    for lookup in (get_cube_vol, get_cube_vol_clamped):
        assert lookup(low, 1.0, 5.0, 0.02, "black_lognormal") == pytest.approx(0.00010075000000000001, abs=1e-14)
    invalid = VolCube("INVALID", [1.0], [5.0], [SabrParameterData(0.008, 0.5, 0.3, 0.0)], [-0.01])
    with pytest.raises(ValueError, match=r"(?i)positive"):
        get_cube_vol_clamped(invalid, 1.0, 5.0, -0.01, "black_lognormal")


def test_hull_white_requires_a_quote_fit_budget() -> None:
    from finstack_quant.calibration.hull_white import CapFloorCalibrationConfig

    with pytest.raises(TypeError):
        CapFloorCalibrationConfig(fixed_kappa=0.05)


def test_hull_white_quote_budget_controls_fit_and_survives_pickle() -> None:
    import pickle

    from finstack_quant.calibration.hull_white import (
        CapFloorCalibrationConfig,
        CapFloorQuote,
        calibrate_hull_white_to_cap_floors,
    )

    curve = DiscountCurve.flat("HW", date(2025, 1, 1), 0.03, "act_365f")
    strike = 0.030112781778135755  # Simple quarterly forward at 3% continuous.
    quotes = [CapFloorQuote(5.0, strike, vol, True, False, True) for vol in [0.009, 0.010, 0.011]]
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
        _USD_SERIES,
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

    del fixture["instrument"]["instrument"]["spec"]["base_cpi"]
    with pytest.raises(ValueError, match="US-CPI"):
        price_instrument(fixture["instrument"], market, fixture["as_of"], "discounting", [])


def test_convertible_variable_conversion() -> None:
    from finstack_quant.valuations.instruments import ConvertibleBond

    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_convertible.json"
        ).read_text()
    )
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["conversion"]["policy"] = {
        "mandatory_variable": {
            "conversion_date": spec["maturity"],
            "lower_conversion_price": 80.0,
            "upper_conversion_price": 120.0,
        }
    }
    bond = ConvertibleBond.from_json(json.dumps(fixture["instrument"]))
    for spot, expected, premium in [(40.0, 0.5, 1.2), (90.0, 1.0, 0.1), (180.0, 1.5, -0.26666666666666666)]:
        fixture["market"]["prices"]["AAPL"]["unitless"] = spot
        market = MarketContext.from_json(json.dumps(fixture["market"]))
        assert bond.parity(market) == pytest.approx(expected, abs=1e-12)
        assert bond.conversion_premium(market, 1100.0) == pytest.approx(premium, abs=1e-12)


def test_mortgage_pool_duration_and_dv01_have_market_signs() -> None:
    fixture = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_mortgage.json"
        ).read_text()
    )

    market = MarketContext.from_json(json.dumps(fixture["market"]))

    mbs = price_instrument(fixture["mbs"], market, fixture["as_of"], "discounting", ["effective_duration", "dv01"])
    assert mbs.get_metric("effective_duration") > 0
    assert mbs.get_metric("dv01") < 0


def test_credit_index_requires_complete_issuer_coverage() -> None:
    valuations = Path(__file__).resolve().parents[2] / "finstack-quant/valuations"
    f = json.loads((valuations / "tests/fixtures/production_credit_tranche.json").read_text())
    f["market"]["credit_indices"][0]["composition"] = {
        "mode": "named",
        "members": [{"issuer_id": "A", "credit_curve_id": "HZ", "recovery_rate": 0.4, "weight": 0.5}],
    }
    with pytest.raises(ValueError, match="weights must sum"):
        MarketContext.from_json(json.dumps(f["market"]))


def test_bespoke_cds_premium_leg_keeps_its_date_regime() -> None:
    from finstack_quant.valuations.instruments import PremiumLegSpec

    f = json.loads(
        (
            Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_cds_premium.json"
        ).read_text()
    )
    for stub in ("short_front", "long_front"):
        premium = f["instrument"]["instrument"]["spec"]["premium_leg"]
        premium["stub"] = stub
        assert PremiumLegSpec.from_json(json.dumps(premium)).date_regime == "bespoke"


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
    fixture["instrument"]["instrument"]["spec"]["loss_recognition"] = "at_liquidation"
    fixture["instrument"]["instrument"]["spec"]["loss_allocation"] = "par_preserving"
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
    spec["loss_recognition"] = "at_liquidation"
    spec["loss_allocation"] = "par_preserving"
    spec["tranches"]["tranches"][0]["current_balance"]["amount"] = "80000000"
    spec["pool"]["reserve_account"]["amount"] = "20000000"
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "discounting",
        ["abs_ce_level"],
    )
    assert result.get_metric("abs_ce_level") == pytest.approx(33.333333333333336, abs=1e-12)


def test_cds_option_implied_vol_uses_cash_premium_controls_without_a_surface() -> None:
    from finstack_quant.core.currency import Currency
    from finstack_quant.core.money import Money
    from finstack_quant.valuations.instruments import CdsOption

    path = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_cds_option.json"
    fixture = json.loads(path.read_text())
    del fixture["instrument"]["instrument"]["spec"]["instrument_pricing_overrides"]
    option = CdsOption.from_json(json.dumps(fixture["instrument"]))
    market = MarketContext.from_json(json.dumps(fixture["market"]))
    premium = Money(100_000.0, Currency("USD"))
    tolerance = Money(0.01, Currency("USD"))
    iv = option.implied_vol(market, fixture["as_of"], premium, tolerance)
    assert 0.0 < iv < 5.0
    with pytest.raises(ValueError, match="notional currency"):
        option.implied_vol(market, fixture["as_of"], premium, Money(0.01, Currency("EUR")), 0.3)
