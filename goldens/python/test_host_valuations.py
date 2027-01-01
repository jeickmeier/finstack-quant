"""Goldens for prices, metrics and cashflows of single instruments, by contract feature."""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Bond, StructuredCredit, instrument_cashflows, price_instrument

from .fixtures import load

REFERENCE = load("valuations/host_valuation_references.json")
ENGINE = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests"


def _inputs(name: str) -> dict[str, Any]:
    return json.loads((ENGINE / "fixtures" / f"production_{name}.json").read_text(encoding="utf-8"))


def _example(kind: str) -> dict[str, Any]:
    return json.loads((ENGINE / "instruments/json_examples" / f"{kind}.json").read_text(encoding="utf-8"))


def _market(data: dict[str, Any]) -> MarketContext:
    return MarketContext.from_json(json.dumps(data))


def _price(case: dict[str, Any], model: str, metrics: list[str] | None = None) -> ValuationResult:
    return price_instrument(case["instrument"], _market(case["market"]), case["as_of"], model, metrics or [])


def _dated_example(kind: str) -> tuple[dict[str, Any], dict[str, Any]]:
    """Example contract with a zero-rate dollar market from 2 January 2024."""
    market = _inputs("convertible")["market"]
    market["curves"][0]["base"] = "2024-01-02"
    market["prices"]["SPX-SPOT"] = {"unitless": 100.0}
    market["surfaces"] = _inputs("equity")["market"]["surfaces"]
    market["surfaces"][0]["id"] = "SPX-VOL"
    return _example(kind), market


def test_hull_white_unit_redemption_discounts_through_a_seven_day_curve_turn() -> None:
    turn = REFERENCE["curve_turn"]
    dates = turn["dates"]
    trade = _example("callable_range_accrual")
    market = json.loads((ENGINE / "instruments/pricing-market.json").read_text(encoding="utf-8"))
    next(curve for curve in market["curves"] if curve["id"] == "USD-OIS")["knot_points"] = turn["knots"]
    spec = trade["instrument"]["spec"]
    spec["range_accrual"].update(
        start_date="2023-12-28",
        observation_dates=dates,
        payment_date=dates[-1],
        coupon_rate=0,
        notional={"amount": "100", "currency": "USD"},
    )
    spec["call_provision"] = {"call_dates": [dates[-1]], "lockout_end": "2023-12-28", "price_pct_of_par": 100}
    spec["instrument_pricing_overrides"] = {
        "model_config": {
            "mc_paths": 64,
            "mc_seed_scenario": "curve-turn",
            "hw1f_mean_reversion": 0.10,
            "hw1f_sigma": 1e-6,
            "hw1f_training_groups": 8,
        }
    }
    result = price_instrument(trade, _market(market), "2023-12-28", "monte_carlo_hull_white_1f", [])
    assert result.value.amount == pytest.approx(turn["pv"], abs=1e-4)


@pytest.mark.parametrize("end_date", ["2024-04-02", "2025-01-02"])
@pytest.mark.parametrize(("max_price", "min_yield"), [(99.0, 0.0), (100.0, 0.5)])
def test_ineligible_reinvestment_conserves_cash(max_price: float, min_yield: float, end_date: str) -> None:
    case = _inputs("structured_credit")
    spec = case["instrument"]["instrument"]["spec"]
    case["as_of"] = spec["closing_date"] = "2024-01-02"
    spec["first_payment_date"] = "2024-04-02"
    spec["loss_recognition"] = "at_default"
    spec["loss_allocation"] = "par_preserving"
    spec["maturity"] = spec["pool"]["assets"][0]["maturity"] = end_date
    spec["prepayment_spec"] = {"cpr": 0.36, "curve": "constant"}
    spec["default_spec"] = {"cdr": 0.0, "curve": "constant"}
    spec["tranches"]["tranches"][0].update(seniority="equity", coupon={"fixed": {"rate": "0"}}, maturity=end_date)
    spec["pool"]["reinvestment_period"] = {
        "end": end_date,
        "is_active": True,
        **(
            {
                "assumptions": {
                    "spread_bp": 500,
                    "price_pct": 100,
                    "maturity_months": 60,
                    "forward_curve_id": None,
                    "all_in_floor_bp": None,
                }
            }
            if max_price >= 100.0
            else {}
        ),
        "criteria": {"max_price_pct": max_price, "min_yield": min_yield},
    }
    # Without discounting, the price is the sum of the cash.
    for curve in case["market"]["curves"]:
        if curve["type"] == "discount":
            curve["base"] = case["as_of"]
            curve["knot_points"] = [[0.0, 1.0], [20.0, 1.0]]
    expected = REFERENCE["reinvestment"]["pv_by_maturity"][end_date]
    assert _price(case, "discounting").value.amount == pytest.approx(expected, abs=1e-6)


def test_zero_rate_bond_dv01_crosses_into_negative_rates() -> None:
    as_of = dt.date(2025, 1, 2)
    bond = (
        Bond
        .builder()
        .id("ZERO-RATE-RISK")
        .notional(Money(100.0, "USD"))
        .issue_date(as_of)
        .maturity(dt.date(2026, 1, 2))
        .cashflow_spec({
            "fixed": {
                "coupon_type": "cash",
                "rate": "0",
                "schedule": {
                    "frequency": {"count": 6, "unit": "months"},
                    "day_count": "30_360",
                    "business_day_convention": "unadjusted",
                    "calendar_id": "weekends_only",
                    "stub": "none",
                    "grid": "natural",
                    "adjust_accrual_dates": False,
                    "payment_lag_days": 0,
                },
            }
        })
        .discount_curve_id("FLAT")
        .quote_compounding("semi_annual")
        .settlement_convention({"settlement_days": 0})
        .build()
    )
    payload = json.loads(bond.to_json())
    market = MarketContext().insert(DiscountCurve.flat("FLAT", as_of, 0.0, "act_365f"))
    result = price_instrument(payload, market, as_of, metrics=["dv01"])
    assert result.get_metric("dv01") == pytest.approx(REFERENCE["bond"]["dv01"], abs=1e-9)


def test_icma_mid_coupon_duration_and_convexity() -> None:
    case = {**_inputs("icma"), "as_of": "2024-05-31"}
    result = _price(case, "discounting", ["ytm", "duration_mac", "convexity", "z_spread"])
    for metric, tolerance in [("ytm", 1e-10), ("duration_mac", 1e-9), ("convexity", 1e-10)]:
        assert result.get_metric(metric) == pytest.approx(REFERENCE["bond"][metric], abs=tolerance)
    assert result.get_metric("z_spread") > 0.0


def test_hull_white_exercise_inside_a_coupon_period() -> None:
    result = _price(_inputs("hw"), "hull_white_1f")
    assert result.value.amount == pytest.approx(REFERENCE["hull_white"]["pv"], abs=0.01)


def test_inflation_swap_reference_month_and_annual_compounding() -> None:
    result = _price(_inputs("inflation"), "discounting")
    assert result.value.amount == pytest.approx(REFERENCE["inflation"]["pv"], abs=1e-7)


def test_convertible_clean_call_pays_accrued_interest_once() -> None:
    result = _price(_inputs("convertible"), "tree")
    assert result.value.amount == pytest.approx(REFERENCE["convertible"]["exercise_pv"], abs=1e-8)


def test_convertible_cross_gamma_uses_the_effective_volatility_quote() -> None:
    case = _inputs("convertible")
    spec = case["instrument"]["instrument"]["spec"]
    spec["call_put"] = None
    spec["cashflow_spec"]["fixed"]["rate"] = "0"
    spec["conversion"]["ratio"] = 10.0
    prices = case["market"]["prices"]
    prices["AAPL"]["unitless"] = 90.0
    expected = REFERENCE["convertible"]["cross_gamma_spot_vol"]
    for surface_vol, overrides in [(0.4, None), (0.1, {"market_quotes": {"implied_volatility": 0.4}})]:
        prices["AAPL-VOL"]["unitless"] = surface_vol
        if overrides:
            spec["instrument_pricing_overrides"] = overrides
        result = _price(case, "tree", ["cross_gamma_spot_vol"])
        assert result["cross_gamma_spot_vol"] == pytest.approx(expected, abs=1e-8)


def test_mortgage_settlement_seasoned_io_and_financing() -> None:
    case = _inputs("mortgage")
    expected = REFERENCE["mortgage"]

    def price(name: str, metrics: list[str] | None = None) -> ValuationResult:
        return _price({**case, "instrument": case[name]}, "discounting", metrics)

    assert price("tba").value.amount == pytest.approx(expected["tba_pv"], abs=1e-9)
    assert price("cmo").value.amount == pytest.approx(expected["cmo_pv"], abs=1e-9)
    roll = price("roll", ["implied_financing_rate", "roll_specialness"])
    assert roll.get_metric("implied_financing_rate") == pytest.approx(expected["implied_financing_rate"], abs=1e-13)
    assert roll.get_metric("roll_specialness") == pytest.approx(expected["roll_specialness"], abs=1e-9)


def test_tba_delivery_excludes_prior_receivable_and_adjusts_payment_date() -> None:
    case = _inputs("mortgage")
    case["instrument"] = case["tba"]
    case["tba"]["instrument"]["spec"]["assumed_pool"]["issue_date"] = "2025-01-01"
    case["market"]["curves"][0]["knot_points"] = [[0.0, 1.0], [40.0, 0.20189651799465538]]
    # March coupon pays April 27 (April 25 is Saturday). February's payment is the seller's.
    expected = REFERENCE["mortgage"]["tba_delivery_pv"]
    assert _price(case, "discounting").value.amount == pytest.approx(expected, abs=1e-9)


@pytest.mark.parametrize("stub", ["short_front", "long_front"])
def test_bespoke_cds_premium_stub(stub: str) -> None:
    case = _inputs("cds_premium")
    case["instrument"]["instrument"]["spec"]["premium_leg"]["stub"] = stub
    expected = REFERENCE["cds"]["pv_by_stub"][stub]
    assert _price(case, "hazard_rate").value.amount == pytest.approx(expected, abs=1e-10)


def test_callable_loan_outcomes_and_option_adjusted_spread() -> None:
    expected = REFERENCE["term_loan_outcomes"]["measures"]
    result = _price(_inputs("term_loan"), "tree", list(expected))
    assert {key: result[key] for key in expected} == pytest.approx(expected, abs=1e-8, rel=0)


def test_quanto_range_uses_asset_financing_and_the_quoted_volatility() -> None:
    case = _inputs("quanto_range")
    expected = REFERENCE["quanto_range"]
    assert _price(case, "static_replication").value.amount == pytest.approx(expected["pv_20"], abs=0.02)
    case["instrument"]["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "market_quotes": {"implied_volatility": 0.4}
    }
    assert _price(case, "static_replication").value.amount == pytest.approx(expected["pv_40"], abs=0.02)


def test_fixed_ndf_settlement_cash() -> None:
    instrument, market = _dated_example("ndf")
    instrument["instrument"]["spec"]["observed_fixing"] = 7.30
    (row,) = instrument_cashflows(instrument, _market(market), "2025-03-14", "discounting").flows
    assert row["amount"] == pytest.approx(REFERENCE["settlements"]["ndf"], abs=1e-8, rel=0)


def test_variance_settlement_includes_the_first_overnight_gap() -> None:
    instrument, market = _dated_example("variance_swap")
    official = {"source": "official", "version": "final", "basis": "raw"}
    instrument["instrument"]["spec"].update(
        start_date="2025-01-06",
        maturity="2025-01-08",
        settlement_date="2025-01-08",
        payment={"status": "unpaid"},
        publication={"as_of": "2025-01-08", "phase": "released", **official},
        previous_close_date="2025-01-03",
        realized_var_method="yang_zhang",
        open_series_id="bars",
        high_series_id="bars",
        low_series_id="bars",
        close_series_id="bars",
    )
    market["series"] = [
        {
            "id": "bars",
            "authority": official,
            "interpolation": "step",
            "extrapolation": "error",
            "observations": [
                ["2025-01-03", 100.0],
                ["2025-01-06", 110.0],
                ["2025-01-07", 110.0],
                ["2025-01-08", 110.0],
            ],
        }
    ]
    settlement = price_instrument(instrument, _market(market), "2025-01-08", "discounting", [])
    assert settlement.value.amount == pytest.approx(REFERENCE["settlements"]["variance_swap"], abs=1e-7)


def test_clo_collateral_coverage_and_waterfall() -> None:
    case = _inputs("clo")
    expected = REFERENCE["clo"]
    result = _price(case, "discounting", ["wal"])
    assert result.value.amount == pytest.approx(expected["npv"], rel=0, abs=1e-6)
    assert result.get_metric("wal") == pytest.approx(expected["wal"], rel=0, abs=1e-13)

    deal = StructuredCredit.from_json(json.dumps(case["instrument"]))
    market = _market(case["market"])
    run = deal.run_simulation(market, case["as_of"])
    periods = run.diagnostics.periods
    assert [p["pool_factor"] for p in periods] == pytest.approx(expected["pool_factor"], rel=0, abs=1e-14)
    cushions = [p["coverage_tests"][0]["cushion"] for p in periods]
    assert cushions == pytest.approx(expected["oc_cushion"], rel=0, abs=1e-14)
    senior = run.tranches["A"]
    frame = senior.to_pandas()
    assert frame["interest"].tolist() == pytest.approx(expected["senior_interest_by_period"], rel=0, abs=1e-6)
    assert frame["principal"].tolist() == pytest.approx(expected["senior_principal_by_period"], rel=0, abs=1e-6)
    assert senior.total_interest.amount == pytest.approx(expected["senior_interest"], rel=0, abs=1e-6)
    equity = deal.equity_metrics("E", market, case["as_of"], 100.0)
    assert equity.moic == pytest.approx(expected["equity_moic"], abs=1e-14)
    assert [value for _, value in equity.cash_on_cash] == pytest.approx(expected["equity_cash_on_cash"], abs=1e-14)
