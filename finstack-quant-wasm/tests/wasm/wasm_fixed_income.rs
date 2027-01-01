//! wasm-bindgen-test suite for the typed `Bond` / `TermLoan` classes in
//! `finstack_quant_wasm::api::valuations::typed::fixed_income`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::core::money::JsMoney;
use finstack_quant_wasm::api::core::types::{JsBps, JsRate};
use finstack_quant_wasm::api::valuations::pricing::price_instrument;
use finstack_quant_wasm::api::valuations::typed::fixed_income::{
    JsBond, JsRevolvingCredit, JsTermLoan,
};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn usd_money(amount: f64) -> JsMoney {
    let usd = finstack_quant_wasm::api::core::currency::JsCurrency::new(JsValue::from("USD"))
        .expect("USD currency");
    JsMoney::new(JsValue::from(amount), &usd, None).expect("money")
}

fn fixed_bond() -> JsBond {
    let spec = serde_json::json!({
        "fixed": {
            "coupon_type": "cash",
            "rate": "0.05",
            "schedule": {
                "frequency": {"count": 6, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "following",
                "stub": "short_front",
                "grid": "natural",
                "payment_lag_days": 0,
                "adjust_accrual_dates": false,
                "calendar_id": "usny"
            }
        }
    });
    JsBond::builder()
        .id(JsValue::from("BOND-1"))
        .expect("id")
        .notional(&usd_money(1_000_000.0))
        .expect("notional")
        .issue_date(JsValue::from("2024-01-01"))
        .expect("issue_date")
        .maturity(JsValue::from("2034-01-01"))
        .expect("maturity")
        .cashflow_spec(JsValue::from(spec.to_string()))
        .expect("cashflow_spec")
        .quote_compounding(JsValue::from("{\"periodic\":2}"))
        .expect("quote_compounding")
        .discount_curve_id(JsValue::from("USD-OIS"))
        .expect("discount_curve_id")
        .build()
        .expect("fixed bond")
}

fn market_context_json() -> String {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let base = finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
        .unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.5, 0.99), (1.0, 0.98), (5.0, 0.90), (10.0, 0.80)])
        .build()
        .unwrap();
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    serde_json::to_string(&ctx).unwrap()
}

fn credit_market_context_json() -> String {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    let base = finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
        .unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.82), (10.0, 0.67)])
        .build()
        .unwrap();
    let hazard = HazardCurve::builder("ACME-HZD")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.02), (10.0, 0.02)])
        .build()
        .unwrap();
    serde_json::to_string(
        &MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve"),
    )
    .unwrap()
}

fn explicit_credit_bond_json(
    id: &str,
    call_price_pct: Option<f64>,
    put_price_pct: Option<f64>,
) -> String {
    let mut envelope: serde_json::Value =
        serde_json::from_str(&fixed_bond().to_json().unwrap()).unwrap();
    let spec = &mut envelope["instrument"]["spec"];
    spec["id"] = serde_json::json!(id);
    spec["credit_curve_id"] = serde_json::json!("ACME-HZD");
    spec["settlement_days"] = serde_json::json!(0);
    spec["instrument_pricing_overrides"] = serde_json::json!({
        "model_config": {
            "hw1f_mean_reversion": 0.0,
            "hw1f_sigma": 0.0,
            "hazard_mean_reversion": 0.0,
            "hazard_sigma": 0.0,
        }
    });

    if call_price_pct.is_some() || put_price_pct.is_some() {
        let calls = call_price_pct
            .map(|price_pct_of_par| {
                serde_json::json!({
                    "start": "2024-06-30",
                    "end": "2024-06-30",
                    "price_pct_of_par": price_pct_of_par,
                })
            })
            .into_iter()
            .collect::<Vec<_>>();
        let puts = put_price_pct
            .map(|price_pct_of_par| {
                serde_json::json!({
                    "start": "2024-06-30",
                    "end": "2024-06-30",
                    "price_pct_of_par": price_pct_of_par,
                })
            })
            .into_iter()
            .collect::<Vec<_>>();
        spec["call_put"] = serde_json::json!({ "calls": calls, "puts": puts });
    }

    serde_json::to_string(&envelope).unwrap()
}

/// Strip the wall-clock `meta.timestamp` before comparing two results.
/// Decode a `priceInstrument` return (a structured JS object, not a JSON
/// string) and drop the wall-clock stamp so two runs are comparable.
///
/// Round-tripping via `JSON.stringify` also catches an ES2015 `Map`
/// regression: a `Map` stringifies to `{}` and would lose every field.
fn without_timestamp(result: &wasm_bindgen::JsValue) -> serde_json::Value {
    let text: String = js_sys::JSON::stringify(result)
        .expect("valuation result must be JSON.stringify-able")
        .into();
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        value.get("instrument_id").is_some(),
        "valuation object must retain its fields: {text}"
    );
    if let Some(meta) = value.get_mut("meta").and_then(|m| m.as_object_mut()) {
        meta.remove("timestamp");
    }
    value
}

/// Whole-bp `Bps` rejects fractional input instead of rounding it, while
/// `Rate::from_bp` keeps a fractional quote such as a 62.5bp FRN margin.
#[wasm_bindgen_test]
fn bp_rejects_fractional_input() {
    assert!(JsBps::new(JsValue::from(62.5)).is_err());
    assert!(JsRate::from_bp(JsValue::from(12.4)).is_ok());
    assert!(JsRate::from_bp(JsValue::from(true)).is_err());
    // Whole values still construct.
    assert!(JsBps::new(JsValue::from(200.0)).is_ok());
    assert!(JsRate::from_bp(JsValue::from(250.0)).is_ok());
}

#[wasm_bindgen_test]
fn bond_fixed_to_json_is_tagged_and_matches_rust() {
    let bond = fixed_bond();
    assert_eq!(bond.id(), "BOND-1");
    let json = bond.to_json().expect("toJson");
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["schema"], "finstack_quant.instrument/1");
    assert_eq!(value["instrument"]["type"], "bond");
    assert_eq!(value["instrument"]["spec"]["id"], "BOND-1");

    // Same builder called directly in Rust serializes identically.
    let mut rust_spec =
        finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
            0.05,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .unwrap();
    if let finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
        ref mut fixed,
    ) = rust_spec
    {
        fixed
            .schedule
            .update(|input| {
                input.business_day_convention =
                    finstack_quant_core::dates::BusinessDayConvention::Following;
                input.stub = finstack_quant_core::dates::StubKind::ShortFront;
                input.calendar_id = Some("usny".into());
            })
            .unwrap();
    }
    let rust_bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
        .id("BOND-1".into())
        .notional(
            finstack_quant_core::money::Money::new(
                1_000_000.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("valid money fixture"),
        )
        .issue_date(
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .unwrap(),
        )
        .maturity(
            finstack_quant_core::dates::Date::from_calendar_date(2034, time::Month::January, 1)
                .unwrap(),
        )
        .cashflow_spec(rust_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();
    let rust_json = serde_json::to_string(
        &finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope::new(
            finstack_quant_valuations::instruments::json_loader::InstrumentJson::Bond(rust_bond),
        ),
    )
    .unwrap();
    assert_eq!(json, rust_json);
}

#[wasm_bindgen_test]
fn bond_floating_constructor_builds_frn() {
    let params = serde_json::json!({
        "id": "FRN-1",
        "notional": {"amount": "1000000", "currency": "USD"},
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "200.125",
        "issue_date": "2024-01-01",
        "maturity": "2030-01-01",
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "quote_compounding": {"periodic": 4},
        "discount_curve_id": "USD-OIS",
    });
    let frn = JsBond::floating_with_convention(
        JsValue::from(params.to_string()),
        JsValue::from("us_corporate"),
    )
    .expect("floating bond");
    assert_eq!(frn.id(), "FRN-1");
    let value: serde_json::Value = serde_json::from_str(&frn.to_json().unwrap()).unwrap();
    assert_eq!(value["instrument"]["type"], "bond");
    let rate_spec = &value["instrument"]["spec"]["cashflow_spec"]["floating"]["rate_spec"];
    assert_eq!(rate_spec["spread_bp"], "200.125");
}

#[wasm_bindgen_test]
fn bond_from_json_rejects_invalid_json_and_wrong_type() {
    assert!(JsBond::from_json(JsValue::from("{not valid json")).is_err());
    let loan_json = JsTermLoan::example().unwrap().to_json().unwrap();
    assert!(JsBond::from_json(JsValue::from(&loan_json)).is_err());
}

#[wasm_bindgen_test]
fn bond_json_round_trip_preserves_fields_and_price() {
    let original = fixed_bond().to_json().unwrap();
    let round_tripped = JsBond::from_json(JsValue::from(&original))
        .unwrap()
        .to_json()
        .unwrap();
    assert_eq!(original, round_tripped);
    let market = market_context_json();
    let price = |json: &str| {
        price_instrument(
            JsValue::from_str(json),
            JsValue::from(&market),
            JsValue::from("2024-06-30"),
            Some(JsValue::from_str("default")),
            None,
            None,
        )
        .expect("price fixed bond")
    };
    let typed = price(&original);
    let via_json = price(&round_tripped);
    assert_eq!(without_timestamp(&typed), without_timestamp(&via_json));
}

#[wasm_bindgen_test]
fn rates_credit_values_bond_call_and_put_rights() {
    fn price(instrument_json: &str, market_json: &str, model: &str) -> f64 {
        let result = price_instrument(
            JsValue::from(instrument_json),
            JsValue::from(market_json),
            JsValue::from("2024-06-30"),
            Some(JsValue::from(model.to_string())),
            None,
            None,
        )
        .expect("selected bond model must price");
        let parsed = without_timestamp(&result);
        parsed["value"]["amount"]
            .as_f64()
            .or_else(|| parsed["value"]["amount"].as_str()?.parse().ok())
            .expect("numeric valuation amount")
    }

    let market = credit_market_context_json();
    let bullet_json = explicit_credit_bond_json("WASM-RATES-CREDIT-BULLET", None, None);
    let callable_json = explicit_credit_bond_json("WASM-RATES-CREDIT-CALL", Some(80.0), None);
    let puttable_json = explicit_credit_bond_json("WASM-RATES-CREDIT-PUT", None, Some(120.0));
    let bullet = price(&bullet_json, &market, "rates_credit");
    let callable = price(&callable_json, &market, "rates_credit");
    let puttable = price(&puttable_json, &market, "rates_credit");
    let hazard = price(&bullet_json, &market, "hazard_rate");
    // The rates-only tree needs an explicit Hull-White pair.
    let mut tree_document: serde_json::Value =
        serde_json::from_str(&callable_json).expect("callable bond JSON");
    tree_document["instrument"]["spec"]["instrument_pricing_overrides"] = serde_json::json!({
        "model_config": {"tree_model": "hull_white", "hw1f_mean_reversion": 0.03, "hw1f_sigma": 0.01, "tree_steps": 100}
    });
    let tree = price(&tree_document.to_string(), &market, "tree");

    assert!(
        0.0 < callable && callable < bullet && bullet < puttable,
        "expected callable < bullet < puttable, got {callable} < {bullet} < {puttable}"
    );
    assert!(0.0 < hazard && hazard < 1_500_000.0);
    assert!(0.0 < tree && tree < 1_500_000.0);

    let callable_json = explicit_credit_bond_json("WASM-HAZARD-REJECTS-CALL", Some(80.0), None);
    let error = price_instrument(
        JsValue::from(&callable_json),
        JsValue::from(&market),
        JsValue::from("2024-06-30"),
        Some(JsValue::from("hazard_rate".to_string())),
        None,
        None,
    )
    .expect_err("hazard_rate must reject embedded exercise rights");
    let message = js_sys::Reflect::get(&error, &wasm_bindgen::JsValue::from_str("message"))
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_default();
    assert!(
        message.contains("non-callable"),
        "unexpected hazard-rate rejection: {message}"
    );
}

#[wasm_bindgen_test]
fn stochastic_rates_credit_result_exports_full_width_seed_as_decimal_string() {
    // Keep this ID stable: its derived seed is intentionally above
    // Number.MAX_SAFE_INTEGER, which a JSON number could not carry.
    let id = "WASM-HAZARD-BIGINT";
    let mut instrument: serde_json::Value =
        serde_json::from_str(&explicit_credit_bond_json(id, None, None)).unwrap();
    instrument["instrument"]["spec"]["instrument_pricing_overrides"] = serde_json::json!({
        "model_config": {
            "hw1f_mean_reversion": 0.0,
            "hw1f_sigma": 0.0,
            "hazard_mean_reversion": 0.0,
            "hazard_sigma": 0.01,
            "mc_paths": 2,
            "mc_antithetic": true,
            "mc_seed_scenario": "bond_hazard_lsmc",
            "tree_steps": 4
        }
    });

    let result = price_instrument(
        JsValue::from(&serde_json::to_string(&instrument).unwrap()),
        JsValue::from(&credit_market_context_json()),
        JsValue::from("2024-06-30"),
        Some(JsValue::from("rates_credit".to_string())),
        None,
        None,
    )
    .expect("stochastic rates-credit bond price must serialize");

    let get = |target: &wasm_bindgen::JsValue, key: &str| {
        js_sys::Reflect::get(target, &wasm_bindgen::JsValue::from_str(key))
            .unwrap_or_else(|_| panic!("missing JavaScript property {key}"))
    };
    let details = get(&result, "details");
    let data = get(&details, "data");
    let seed = get(&data, "seed");

    assert_eq!(
        get(&data, "model_key").as_string().as_deref(),
        Some("rates_credit")
    );
    assert_eq!(get(&data, "make_whole_training_paths").as_f64(), Some(0.0));
    assert_eq!(
        get(&data, "make_whole_training_simulated_paths").as_f64(),
        Some(0.0)
    );

    let expected = finstack_quant_models::monte_carlo::seed::derive_seed(
        &finstack_quant_core::types::InstrumentId::from(id),
        "bond_hazard_lsmc",
    );
    assert!(
        expected > 9_007_199_254_740_991,
        "fixture seed must exceed Number.MAX_SAFE_INTEGER"
    );
    assert_eq!(seed.as_string(), Some(expected.to_string()));
}

#[wasm_bindgen_test]
fn term_loan_example_round_trips_and_prices() {
    let loan = JsTermLoan::example().unwrap();
    assert_eq!(loan.id(), "TERM-LOAN-USD-5Y");
    let json = loan.to_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["instrument"]["type"], "term_loan");

    let round_tripped = JsTermLoan::from_json(JsValue::from(&json))
        .unwrap()
        .to_json()
        .unwrap();
    assert_eq!(json, round_tripped);

    let market = market_context_json();
    let priced = price_instrument(
        JsValue::from(&json),
        JsValue::from(&market),
        JsValue::from("2024-06-30"),
        Some(JsValue::from("default".to_string())),
        None,
        None,
    )
    .expect("price loan");
    let result = without_timestamp(&priced);
    assert_eq!(result["instrument_id"], "TERM-LOAN-USD-5Y");
}

#[wasm_bindgen_test]
fn term_loan_from_json_rejects_invalid_json_and_wrong_type() {
    assert!(JsTermLoan::from_json(JsValue::from("[1, 2")).is_err());
    let bond_json = fixed_bond().to_json().unwrap();
    assert!(JsTermLoan::from_json(JsValue::from(&bond_json)).is_err());
}

#[wasm_bindgen_test]
fn revolving_credit_example_round_trips_through_the_envelope() {
    let facility = JsRevolvingCredit::example().expect("example facility");
    assert_eq!(facility.id(), "RCF-USD-3Y");
    let json = facility.to_json().expect("serialize");
    let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(value["instrument"]["type"], "revolving_credit");
    let back = JsRevolvingCredit::from_json(JsValue::from(&json)).expect("parse");
    assert_eq!(back.to_json().expect("serialize again"), json);
}

#[wasm_bindgen_test]
fn revolving_credit_from_json_rejects_other_instrument_types() {
    assert!(JsRevolvingCredit::from_json(JsValue::from("{not valid json")).is_err());
    let loan_json = JsTermLoan::example().unwrap().to_json().unwrap();
    assert!(JsRevolvingCredit::from_json(JsValue::from(&loan_json)).is_err());
}
