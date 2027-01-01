"""JSON pricing tests for valuation registry routes."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import (
    instrument_cashflows,
    list_standard_metrics_grouped,
    metrics_for_instrument,
    price_instrument,
    tranche_breakeven_cdr,
    tranche_discount_margin,
    tranche_metrics,
    tranche_oas,
    tranche_scenario_table,
    validate_instrument_json,
)


def _money(amount: str) -> dict[str, str]:
    return {"amount": amount, "currency": "USD"}


def _instrument_json(instrument: dict[str, object]) -> dict:
    return {"schema": "finstack_quant.instrument/1", "instrument": instrument}


def _tranche(
    tranche_id: str,
    attachment: float,
    detachment: float,
    seniority: str,
    balance: str,
    rate: str,
) -> dict[str, object]:
    return {
        "id": tranche_id,
        "attach_pct": attachment,
        "detach_pct": detachment,
        "seniority": seniority,
        "rating": None,
        "original_balance": _money(balance),
        "current_balance": _money(balance),
        "coupon": {"fixed": {"rate": rate}},
        "oc_trigger": None,
        "ic_trigger": None,
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "deferred_interest": _money("0"),
        "pik_enabled": False,
        "maturity": "2026-01-01",
        "attributes": {},
    }


def _structured_credit_json() -> dict:
    pool = {
        "id": "POOL",
        "deal_type": "abs",
        "currency": "USD",
        "assets": [
            {
                "id": "A1",
                "asset_type": {"type": "high_yield_bond"},
                "balance": _money("1000000"),
                "rate": 0.06,
                "spread_bp": None,
                "forward_curve_id": None,
                "maturity": "2026-01-01",
                "rating": None,
                "industry": None,
                "obligor_id": None,
                "defaulted": False,
                "recovery_amount": None,
                "purchase_price": None,
                "acquisition_date": None,
                "day_count": "30_360",
                "smm_override": None,
                "mdr_override": None,
            }
        ],
        "cumulative_defaults": _money("0"),
        "cumulative_recoveries": _money("0"),
        "cumulative_prepayments": _money("0"),
        "cumulative_scheduled_amortization": _money("0"),
        "reinvestment_period": None,
        "collection_account": _money("0"),
        "reserve_account": _money("0"),
        "excess_spread_account": _money("0"),
        "rep_lines": None,
    }
    spec = {
        "id": "ABS-STOCH-PV",
        "deal_type": "abs",
        "loss_recognition": "at_liquidation",
        "loss_allocation": "par_preserving",
        "pool": pool,
        "tranches": {
            "tranches": [
                _tranche("SR", 0.0, 80.0, "senior", "800000", "0.05"),
                _tranche("EQ", 80.0, 100.0, "equity", "200000", "0"),
            ],
        },
        "closing_date": "2024-01-01",
        "quote_compounding": {"periodic": 2},
        "first_payment_date": "2025-02-01",
        "maturity": "2026-01-01",
        "frequency": {"count": 1, "unit": "months"},
        "calendar_id": "nyse",
        "discount_curve_id": "USD-OIS",
        "attributes": {},
        "prepayment_spec": {"cpr": 0.0, "curve": "constant"},
        "default_spec": {"cdr": 0.0, "curve": "constant"},
        "recovery_spec": {"curve": "constant", "rate": 0.4, "lag_months": 0},
        "stochastic_prepay_spec": {"model": "deterministic", "cpr": 0.0, "curve": "constant"},
        "stochastic_default_spec": {"model": "deterministic", "cdr": 0.0, "curve": "constant"},
        "stochastic_seed": 42,
        "instrument_pricing_overrides": {
            "model_config": {
                "mc_paths": 2,
                "mc_antithetic": True,
            },
        },
        "market_conditions": {
            "refi_rate": 0.04,
        },
    }
    return _instrument_json({"type": "structured_credit", "spec": spec})


def _market(include_discount: bool = True) -> MarketContext:
    curves: list[dict[str, object]] = []
    if include_discount:
        curves.append({
            "type": "discount",
            "id": "USD-OIS",
            "base": "2024-01-01",
            "day_count": "act_360",
            "knot_points": [[0.0, 1.0], [5.0, 0.90]],
            "interp_style": "monotone_convex",
            "extrapolation": "extend",
        })
    text = json.dumps({
        "schema_version": 1,
        "curves": curves,
        "fx": None,
        "surfaces": [],
        "prices": {"SOFR-RATE": {"unitless": 0.03}},
        "series": [],
        "inflation_indices": [],
        "dividends": [],
        "credit_indices": [],
        "fx_delta_vol_surfaces": [],
        "vol_cubes": [],
        "hierarchy": None,
    })
    return MarketContext.from_json(text)


def _tarn_market() -> MarketContext:
    text = json.dumps({
        "schema_version": 1,
        "curves": [
            {
                "type": "discount",
                "id": "USD-OIS",
                "base": "2025-01-01",
                "day_count": "act_365f",
                "knot_points": [[0.0, 1.0], [6.0, 0.8869204367171575]],
                "interp_style": "linear",
                "extrapolation": "extend",
            },
            {
                "type": "forward",
                "id": "USD-SOFR-6M",
                "base": "2025-01-01",
                "day_count": "act_365f",
                "index_tenor": {"count": 6, "unit": "months"},
                "knot_points": [[0.0, 1.0], [6.0, 0.835270211411272]],
                "interp_style": "log_linear",
                "extrapolation": "extend",
            },
        ],
        "fx": None,
        "surfaces": [],
        "prices": {"SOFR-RATE": {"unitless": 0.03}},
        "series": [],
        "inflation_indices": [],
        "dividends": [],
        "credit_indices": [],
        "fx_delta_vol_surfaces": [],
        "vol_cubes": [],
        "hierarchy": None,
    })
    return MarketContext.from_json(text)


def _flat_black_surface_json(surface_id: str, vol: float) -> dict[str, object]:
    return {
        "id": surface_id,
        "expiries": [0.25, 1.0, 5.0],
        "secondary_values": [0.01, 0.10],
        "secondary_axis": "strike",
        "quote_type": "black_lognormal",
        "interpolation_mode": "vol",
        "vols_row_major": [vol] * 6,
    }


def _cms_spread_market() -> MarketContext:
    text = json.dumps({
        "schema_version": 1,
        "curves": [
            {
                "type": "discount",
                "id": "USD-OIS",
                "base": "2025-01-01",
                "day_count": "act_365f",
                "knot_points": [[0.0, 1.0], [30.0, 0.3499377491111553]],
                "interp_style": "linear",
                "extrapolation": "extend",
            },
            {
                "type": "forward",
                "id": "USD-SOFR-3M",
                "base": "2025-01-01",
                "day_count": "act_365f",
                "index_tenor": {"count": 3, "unit": "months"},
                # Piecewise-flat forwards of 2.75%, 3.75% and 5% between the knots.
                "knot_points": [
                    [0.0, 1.0],
                    [2.0, 0.9464851479534838],
                    [10.0, 0.7011734432085724],
                    [30.0, 0.2579472944518257],
                ],
                "interp_style": "log_linear",
                "extrapolation": "extend",
            },
        ],
        "fx": None,
        "surfaces": [
            _flat_black_surface_json("USD-SWAPTION-VOL-10Y", 0.25),
            _flat_black_surface_json("USD-SWAPTION-VOL-2Y", 0.20),
        ],
        "prices": {},
        "series": [],
        "inflation_indices": [],
        "dividends": [],
        "credit_indices": [],
        "fx_delta_vol_surfaces": [],
        "vol_cubes": [],
        "hierarchy": None,
    })
    return MarketContext.from_json(text)


def _tarn_json() -> dict:
    return _instrument_json({
        "type": "tarn",
        "spec": {
            "id": "TARN-PY-E2E",
            "position": "long",
            "fixed_rate": "0.06",
            "coupon_floor": "0",
            "target_coupon": "1",
            "notional": {"amount": "1000000", "currency": "USD"},
            "start_date": "2025-01-01",
            "payment_dates": [
                "2025-07-01",
                "2026-01-01",
                "2026-07-01",
            ],
            "index_tenor": {"count": 6, "unit": "months"},
            "forward_curve_id": "USD-SOFR-6M",
            "discount_curve_id": "USD-OIS",
            "day_count": "act_365f",
            "instrument_pricing_overrides": {
                "model_config": {
                    "hw1f_mean_reversion": 0.05,
                    "hw1f_sigma": 0.01,
                    "mc_paths": 10_000,
                    "mc_antithetic": True,
                    "mc_seed_scenario": "base",
                },
            },
            "attributes": {},
        },
    })


def _snowball_json() -> dict:
    return _instrument_json({
        "type": "snowball",
        "spec": {
            "id": "SNOWBALL-PY-E2E",
            "position": "long",
            "variant": {"kind": "snowball", "initial_coupon": "0.03"},
            "fixed_rate": "0.05",
            "coupon_floor": "0",
            "coupon_cap": None,
            "notional": {"amount": "1000000", "currency": "USD"},
            "start_date": "2025-01-01",
            "payment_dates": [
                "2025-07-01",
                "2026-01-01",
                "2026-07-01",
            ],
            "forward_curve_id": "USD-SOFR-6M",
            "index_tenor": {"count": 6, "unit": "months"},
            "discount_curve_id": "USD-OIS",
            "day_count": "act_365f",
            "instrument_pricing_overrides": {
                "model_config": {
                    "hw1f_mean_reversion": 0.05,
                    "hw1f_sigma": 0.01,
                    "mc_paths": 10_000,
                    "mc_antithetic": True,
                    "mc_seed_scenario": "base",
                },
            },
            "attributes": {},
        },
    })


def _inverse_floater_json() -> dict:
    return _instrument_json({
        "type": "snowball",
        "spec": {
            "id": "INV-FLOATER-PY-E2E",
            "position": "long",
            "variant": {"kind": "inverse_floater", "gearing": "1.5"},
            "fixed_rate": "0.08",
            "coupon_floor": "0",
            "coupon_cap": "0.10",
            "notional": {"amount": "500000", "currency": "USD"},
            "start_date": "2025-01-01",
            "payment_dates": [
                "2025-07-01",
                "2026-01-01",
                "2026-07-01",
            ],
            "forward_curve_id": "USD-SOFR-6M",
            "index_tenor": {"count": 6, "unit": "months"},
            "discount_curve_id": "USD-OIS",
            "day_count": "act_365f",
            "attributes": {},
        },
    })


def _callable_range_accrual_json() -> dict:
    return _instrument_json({
        "type": "callable_range_accrual",
        "spec": {
            "id": "CALLABLE-RA-PY-E2E",
            "position": "long",
            "range_accrual": {
                "underlying_ticker": "SOFR",
                "observation_dates": [
                    "2025-07-01",
                    "2026-01-01",
                    "2026-07-01",
                ],
                "lower_bound": 0.01,
                "upper_bound": 0.04,
                "bounds_type": "absolute",
                "coupon_rate": 0.06,
                "notional": {"amount": "1000000", "currency": "USD"},
                "day_count": "act_365f",
                "discount_curve_id": "USD-OIS",
                "start_date": "2025-01-01",
                "index_id": "USD-SOFR",
                "forward_curve_id": "USD-OIS",
                "index_tenor": {"count": 6, "unit": "months"},
                "spot_id": "SOFR-RATE",
                "vol_surface_id": "SOFR-VOL",
                "div_yield_id": None,
                "quanto": None,
                "payment_date": None,
                "past_observations_in_range": None,
                "total_past_observations": None,
            },
            "call_provision": {
                "call_dates": ["2025-07-01"],
                "price_pct_of_par": 100.0,
            },
            "instrument_pricing_overrides": {
                "model_config": {
                    "hw1f_mean_reversion": 0.05,
                    "hw1f_sigma": 0.01,
                    "mc_paths": 10_000,
                    "mc_antithetic": True,
                    "mc_seed_scenario": "base",
                    "hw1f_training_groups": 10_000,
                },
            },
            "attributes": {},
        },
    })


def _bermudan_swaption_json() -> dict:
    return _instrument_json({
        "type": "bermudan_swaption",
        "spec": {
            "id": "BERM-10NC2-USD",
            "option_type": "call",
            "notional": {"amount": "10000000", "currency": "USD"},
            "settlement": "physical",
            "vol_surface_id": "USD-SWPNVOL",
            "underlying_fixed_leg": {
                "rate": "0.03",
                "start": "2027-01-17",
                "end": "2037-01-17",
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "modified_following",
                "stub": "none",
                "end_of_month": False,
                "payment_lag_days": 0,
                "calendar_id": None,
                "discount_curve_id": "USD-OIS",
            },
            "underlying_float_leg": {
                "spread_bp": "0",
                "start": "2027-01-17",
                "end": "2037-01-17",
                "frequency": {"count": 3, "unit": "months"},
                "day_count": "act_360",
                "business_day_convention": "modified_following",
                "stub": "none",
                "end_of_month": False,
                "payment_lag_days": 0,
                "reset_lag_days": 0,
                "calendar_id": None,
                "fixing_calendar_id": None,
                "discount_curve_id": "USD-OIS",
                "index_id": "USD-OIS",
                "forward_curve_id": "USD-OIS",
                "compounding": "simple",
            },
            "exercise_schedule": {
                "exercise_dates": ["2029-01-17", "2030-01-17"],
                "lockout_end": None,
            },
            "attributes": {},
        },
    })


def _cms_spread_option_json() -> dict:
    return _instrument_json({
        "type": "cms_spread_option",
        "spec": {
            "id": "CMS-SPREAD-PY-E2E",
            "long_cms_tenor": {"count": 10, "unit": "years"},
            "short_cms_tenor": {"count": 2, "unit": "years"},
            "strike": "0.005",
            "option_type": "call",
            "notional": {"amount": "10000000", "currency": "USD"},
            "expiry": "2026-01-01",
            "payment_date": "2026-01-05",
            "long_vol_surface_id": "USD-SWAPTION-VOL-10Y",
            "short_vol_surface_id": "USD-SWAPTION-VOL-2Y",
            "discount_curve_id": "USD-OIS",
            "forward_curve_id": "USD-SOFR-3M",
            "index_id": "USD-SOFR-OIS",
            "correlation": 0.5,
            "day_count": "act_365f",
            "attributes": {},
        },
    })


def test_bermudan_swaption_json_validates() -> None:
    canonical = json.loads(validate_instrument_json(_bermudan_swaption_json()))
    assert canonical["instrument"]["type"] == "bermudan_swaption"


@pytest.mark.parametrize(
    "overrides",
    [
        {"unknown_override": 1},
        {"instrument": {"rate_bump_bp": 3.0}},
        {"metrics": {"quoted_clean_price_pct": 99.0}},
        {"scenario": {"mc_paths": 10}},
    ],
)
def test_validate_instrument_json_rejects_invalid_override_ownership(
    overrides: dict[str, object],
) -> None:
    instrument = _structured_credit_json()
    instrument["instrument"]["spec"]["pricing_overrides"] = overrides  # schema-rejection-test: pricing_overrides

    with pytest.raises(ValueError, match="unknown field"):
        validate_instrument_json(json.dumps(instrument))


def test_validate_instrument_json_accepts_focused_nested_overrides() -> None:
    instrument = _structured_credit_json()
    spec = instrument["instrument"]["spec"]
    spec["instrument_pricing_overrides"] = {"model_config": {"mc_paths": 2}}
    spec["metric_pricing_overrides"] = {"bump_config": {"rate_bump_bp": 3.0}}
    spec["scenario_pricing_overrides"] = {"scenario_price_shock_decimal": -0.05}

    canonical = json.loads(validate_instrument_json(json.dumps(instrument)))
    canonical_spec = canonical["instrument"]["spec"]
    assert canonical_spec["instrument_pricing_overrides"]["model_config"]["mc_paths"] == 2
    assert canonical_spec["metric_pricing_overrides"]["bump_config"]["rate_bump_bp"] == 3.0
    assert canonical_spec["scenario_pricing_overrides"]["scenario_price_shock_decimal"] == -0.05


def test_tarn_json_prices_with_hull_white_mc() -> None:
    result = price_instrument(
        _tarn_json(),
        _tarn_market(),
        "2025-01-01",
        "monte_carlo_hull_white_1f",
    )

    assert result.price > 0
    assert result.get_metric("mc_num_paths") == 10_000
    assert result.get_metric("mc_num_simulated_paths") == 20_000


def test_snowball_json_prices_with_hull_white_mc() -> None:
    result = price_instrument(
        _snowball_json(),
        _tarn_market(),
        "2025-01-01",
        "monte_carlo_hull_white_1f",
    )

    assert result.price > 0
    assert result.get_metric("mc_num_paths") == 10_000
    assert result.get_metric("mc_num_simulated_paths") == 20_000


def test_inverse_floater_json_prices_with_discounting() -> None:
    result = price_instrument(
        _inverse_floater_json(),
        _tarn_market(),
        "2025-01-01",
        "discounting",
    )

    # Offline ACT/365F inverse coupons for 181/184/181 days. The 3%
    # continuous forwards are converted to simple rates for each payment,
    # with USD 500k principal returned in the last period and linear OIS DFs.
    assert result.price == pytest.approx(511_341.57949518587, abs=1e-8)


def test_callable_range_accrual_json_prices_with_hull_white_mc() -> None:
    result = price_instrument(
        _callable_range_accrual_json(),
        _tarn_market(),
        "2025-01-01",
        "monte_carlo_hull_white_1f",
    )

    assert result.price > 0
    assert result.get_metric("mc_num_paths") == 10_000
    assert result.get_metric("mc_num_simulated_paths") == 20_000


def test_cms_spread_option_json_prices_with_cms_spread_lognormal() -> None:
    result = price_instrument(
        _cms_spread_option_json(),
        _cms_spread_market(),
        "2025-01-01",
        "cms_spread_lognormal",
    )

    assert result.price > 0
    assert result.get_metric("cms_spread_forward") > 0


def test_structured_credit_stochastic_json_details_include_all_tranches() -> None:
    result = price_instrument(
        _structured_credit_json(),
        _market(),
        "2024-01-01",
        "structured_credit_stochastic",
    )

    # `details` is model-specific payload with no typed accessor, so this
    # assertion still reads the wire envelope via ``to_json``.
    details = json.loads(result.to_json())["details"]
    assert details["type"] == "structured_credit_stochastic"
    assert len(details["data"]["tranche_results"]) == 2
    assert {row["tranche_id"] for row in details["data"]["tranche_results"]} == {"SR", "EQ"}


@pytest.mark.parametrize("antithetic", [False, True])
def test_structured_credit_stochastic_rejects_one_independent_estimator(antithetic: bool) -> None:
    instrument = _structured_credit_json()
    instrument["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {"mc_paths": 1, "mc_antithetic": antithetic}
    }
    market = _market()
    with pytest.raises(ValueError, match="at least 2 independent estimators"):
        price_instrument(
            instrument,
            market,
            "2024-01-01",
            "structured_credit_stochastic",
        )


def test_structured_credit_stochastic_json_missing_market_data_raises() -> None:
    # Missing market data preserves its lookup error, mapped to Python KeyError.
    market = _market(include_discount=False)
    with pytest.raises(KeyError, match="USD-OIS"):
        price_instrument(
            _structured_credit_json(),
            market,
            "2024-01-01",
            "structured_credit_stochastic",
        )


def test_python_pricing_routes_validate_instrument_before_other_inputs() -> None:
    payload = _structured_credit_json()
    payload["instrument"]["spec"]["cleanup_call_decimal"] = -0.5
    invalid = payload
    # An empty market: a route that reached for market data first would raise KeyError.
    market = MarketContext()

    calls = [
        lambda: price_instrument(invalid, market, "not-a-date", "not-a-model"),
        lambda: price_instrument(
            invalid,
            market,
            "not-a-date",
            model="not-a-model",
            metrics=["not-a-metric"],
        ),
        lambda: instrument_cashflows(invalid, market, "not-a-date", "not-a-model").to_json(),
        lambda: tranche_discount_margin(invalid, "missing", market, "not-a-date", float("nan")),
        lambda: tranche_breakeven_cdr(invalid, "missing", market, "not-a-date", {}),
        lambda: tranche_oas(invalid, "missing", market, "not-a-date", float("nan"), "not-json"),
        lambda: tranche_metrics(invalid, "missing", market, "not-a-date", float("nan")),
        lambda: tranche_scenario_table(invalid, "missing", market, "not-a-date", "not-json"),
    ]

    for call in calls:
        with pytest.raises(ValueError, match="cleanup_call_decimal"):
            call()


def test_structured_credit_waterfall_rules_prices_through_json() -> None:
    # `waterfall_rules` is an additive serde-default field on the deal; the
    # rebuilt binding must accept and price a deal that configures it (here an
    # available-funds cap on the senior). Before the field existed the
    # deny-unknown-fields deserialization rejected this payload.
    payload = _structured_credit_json()
    payload["instrument"]["spec"]["waterfall_rules"] = {"afc": {"capped_tranches": ["SR"]}}
    result = price_instrument(
        payload,
        _market(),
        "2024-01-01",
        "structured_credit_stochastic",
    )
    assert result.price > 0


# --- Requested-metric contract -------------------------------------------
#
# A metric named in `metrics` either appears in the result or raises; it is
# never silently absent. `MetricNotApplicable` is a validation-class core error,
# so `core_to_py` maps it to `ValueError`, matching the documented contract in
# the `price_instrument` docstring and `.pyi` stub.

_VALUATIONS_TESTS = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests"
_TERM_LOAN = "term_loan"
_FX_FORWARD = "fx_forward"


def _priced(instrument_type: str, metrics: list[str]) -> ValuationResult:
    if instrument_type == _TERM_LOAN:
        pin = json.loads((_VALUATIONS_TESTS / "data/pins/term_loan/term_loan_b_5y_floating.json").read_text())
        market = calibrate(pin["market"]["envelope"]).market
        return price_instrument(
            pin["instrument"], market, pin["metadata"]["valuation_date"], model=pin["model"], metrics=metrics
        )
    inputs = json.loads((_VALUATIONS_TESTS / "fixtures/fx_forward_inputs.json").read_text())
    market = MarketContext.from_json(json.dumps(inputs["market"]))
    return price_instrument(
        inputs["instrument"], market, inputs["valuation_date"], model=inputs["model"], metrics=metrics
    )


@pytest.mark.parametrize(
    ("instrument_type", "metric"),
    [
        (_TERM_LOAN, "duration_mod"),
        (_TERM_LOAN, "accrued"),
        (_TERM_LOAN, "clean_price"),
        (_FX_FORWARD, "spot_rate"),
        (_FX_FORWARD, "base_amount"),
    ],
)
def test_unsupported_requested_metric_raises_rather_than_returning_nothing(instrument_type: str, metric: str) -> None:
    with pytest.raises(ValueError, match="is not applicable to instrument type") as excinfo:
        _priced(instrument_type, [metric])
    message = str(excinfo.value)
    assert metric in message, message
    assert instrument_type in message, message


@pytest.mark.parametrize(
    ("instrument_type", "metrics"),
    [
        (_TERM_LOAN, ["ytm", "dv01", "discount_margin"]),
        (_FX_FORWARD, ["dv01", "fx01"]),
    ],
)
def test_supported_requested_metrics_are_still_returned(instrument_type: str, metrics: list[str]) -> None:
    result = _priced(instrument_type, metrics)
    for metric in metrics:
        assert metric in result.metrics, metric


def test_commodity_spot_cash_claim_survives_json_replay() -> None:
    root = Path(__file__).parents[2]
    envelope = json.loads(
        (root / "finstack-quant/valuations/tests/instruments/json_examples/commodity_spot_option.json").read_text()
    )
    spec = envelope["instrument"]["spec"]
    spec.update(
        exercise_style="american",
        spot_id="WTI-SPOT",
        exercise={"date": "2024-01-15", "spot": 85.0, "settlement_date": "2024-01-20", "exercised": True},
    )
    market = json.loads((root / "finstack-quant/valuations/tests/instruments/pricing-market.json").read_text())
    curve = next(c for c in market["curves"] if c["id"] == "USD-OIS")
    # A resolved cash claim needs only its discount curve, not an optionality market.
    market["curves"] = [curve]
    market["surfaces"] = []
    market["prices"] = {}
    encoded = json.loads(validate_instrument_json(json.dumps(envelope)))
    loaded = MarketContext.from_json(json.dumps(market))
    value = price_instrument(encoded, loaded, "2024-01-15", model="black76")
    # USD 10k on 20 Jan discounted five ACT/365F days on the catalogue
    # USD-OIS curve (1Y DF 0.97, log-linear).
    assert value.price == pytest.approx(9995.828376188338, abs=1e-8)
    paid = price_instrument(encoded, loaded, "2024-01-21", model="black76")
    assert float(paid.price) == 0.0


def test_metrics_for_instrument_keeps_only_registered_metrics_per_type() -> None:
    """Each type lists the grouped standard metrics Rust applies to it."""
    standard = list_standard_metrics_grouped()
    fx_option = metrics_for_instrument("fx_option")
    assert fx_option
    for group, ids in fx_option.items():
        assert ids
        assert set(ids) <= set(standard[group])
    assert not any("wal" in ids for ids in fx_option.values())
    assert any("wal" in ids for ids in metrics_for_instrument("structured_credit").values())


def test_metrics_for_instrument_rejects_unknown_type() -> None:
    """An unknown instrument type maps to ValueError."""
    with pytest.raises(ValueError, match="Unknown instrument type"):
        metrics_for_instrument("not_an_instrument")
