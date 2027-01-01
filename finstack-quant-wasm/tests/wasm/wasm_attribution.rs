//! wasm-bindgen-test suite for `api::attribution`.
//!
//! Covers the JSON pipeline (`attributePnl` / `attributePnlJson`),
//! `attributePnlEnvelope`, and the default helpers.

#![cfg(target_arch = "wasm32")]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::money::Money;
use finstack_quant_wasm::api::attribution::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn bond_json() -> String {
    use finstack_quant_core::math::Compounding;
    use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
    use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
    use time::macros::date;

    let cashflow_spec: CashflowSpec = serde_json::from_value(serde_json::json!({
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
    }))
    .expect("fixed cashflow spec");
    let bond = Bond::builder()
        .id("WASM-ATTR-BOND".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2024 - 01 - 15))
        .maturity(date!(2029 - 01 - 15))
        .cashflow_spec(cashflow_spec)
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("bond construction");
    serde_json::to_string(&InstrumentEnvelope::new(InstrumentJson::Bond(bond)))
        .expect("instrument envelope JSON")
}

fn market(as_of: finstack_quant_core::dates::Date, rate: f64) -> MarketContext {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let curve = DiscountCurve::flat("USD-OIS", as_of, rate, DayCount::Act365F)
        .expect("flat discount curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn market_json(as_of: finstack_quant_core::dates::Date, rate: f64) -> String {
    let market = market(as_of, rate);
    serde_json::to_string(&MarketContextState::try_from(&market).expect("coherent market snapshot"))
        .expect("market JSON")
}

fn inputs_value(
    market_t0: JsValue,
    market_t1: JsValue,
    as_of_t0: JsValue,
    as_of_t1: JsValue,
    method: JsValue,
    options: (Option<JsValue>, Option<bool>),
) -> JsValue {
    let (config, full_cross_attribution) = options;
    let parse = |value: JsValue| -> serde_json::Value {
        serde_json::from_str(&value.as_string().expect("JSON fixture")).expect("valid JSON")
    };
    let mut spec = serde_json::json!({
        "market_t0": parse(market_t0), "market_t1": parse(market_t1),
        "as_of_t0": as_of_t0.as_string(), "as_of_t1": as_of_t1.as_string(),
        "method": parse(method),
    });
    if let Some(config) = config {
        let obj = parse(config);
        if let (Some(spec_map), Some(config_map)) = (spec.as_object_mut(), obj.as_object()) {
            for (k, v) in config_map {
                spec_map.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some(full_cross) = full_cross_attribution {
        spec["full_cross_attribution"] = full_cross.into();
    }
    js_sys::JSON::parse(&spec.to_string()).expect("plain attribution input object")
}

fn params(method_json: &str) -> JsValue {
    use time::macros::date;
    inputs_value(
        JsValue::from(market_json(date!(2025 - 01 - 15), 0.04)),
        JsValue::from(market_json(date!(2025 - 01 - 16), 0.042)),
        JsValue::from("2025-01-15".to_string()),
        JsValue::from("2025-01-16".to_string()),
        JsValue::from(method_json.to_string()),
        (None, None),
    )
}

#[wasm_bindgen_test]
fn default_waterfall_order_starts_with_carry() {
    let order: Vec<String> =
        serde_wasm_bindgen::from_value(default_waterfall_order().unwrap()).unwrap();
    assert_eq!(order.first().map(String::as_str), Some("carry"));
}

#[wasm_bindgen_test]
fn default_attribution_metrics_non_empty() {
    let metrics: Vec<String> =
        serde_wasm_bindgen::from_value(default_attribution_metrics().unwrap()).unwrap();
    assert!(metrics.iter().any(|m| m == "theta"));
    assert!(metrics.iter().any(|m| m == "bucketed_dv01"));
}

fn assert_redemption_cash(instrument: &dyn finstack_quant_valuations::instruments::Instrument) {
    use time::macros::date;
    let cash = finstack_quant_valuations::metrics::collect_period_cash(
        instrument,
        &market(date!(2025 - 01 - 14), 0.04),
        date!(2025 - 01 - 14),
        date!(2025 - 01 - 16),
        Currency::USD,
    )
    .expect("period receipts");
    assert_eq!(cash.total, Money::from((1_000_000_i64, Currency::USD)));
    assert_eq!(cash.income, Money::from((0_i64, Currency::USD)));
}

fn assert_redemption_attribution(result: &serde_json::Value) {
    // USD 1m redeemed at par after one day of 4% continuous ACT/365F
    // discounting. Opening DCF and accretion are independent controls,
    // with a sub-cent allowance for binary64 differences at this notional.
    for (field, expected) in [
        ("pv_t0", 999_890.416_963_563_8),
        ("pv_t1", 0.0),
        ("mark_to_market_pnl", -999_890.416_963_563_8),
        ("total_pnl", 109.583_036_436_267_1),
        ("carry", 109.583_036_436_267_1),
        ("residual", 0.0),
    ] {
        let money = &result[field];
        assert_eq!(money["currency"], "USD");
        let amount: f64 = money["amount"].as_str().unwrap().parse().unwrap();
        assert!((amount - expected).abs() < 1e-8, "{field}: {amount}");
    }
    let coupons = &result["carry_detail"]["coupon_income"]["total"];
    assert_eq!(
        coupons["amount"].as_str().unwrap().parse::<f64>().unwrap(),
        0.0
    );
}

#[wasm_bindgen_test]
fn principal_redemption_preserves_total_return_without_coupon_income() {
    use finstack_quant_core::dates::{DayCount, StubKind, Tenor};
    use finstack_quant_core::math::Compounding;
    use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
    use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
    use time::macros::date;

    let bond = Bond::builder()
        .id("WASM-PRINCIPAL".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(date!(2024 - 01 - 15))
        .maturity(date!(2025 - 01 - 15))
        .cashflow_spec(
            CashflowSpec::fixed(0.0, Tenor::semi_annual(), DayCount::Thirty360)
                .expect("zero coupon spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("bond")
        .with_stub(StubKind::ShortFront)
        .expect("stub");
    assert_redemption_cash(&bond);
    let instrument = serde_json::to_string(&InstrumentEnvelope::new(InstrumentJson::Bond(bond)))
        .expect("instrument JSON");
    let market = market_json(date!(2025 - 01 - 14), 0.04);
    let inputs = inputs_value(
        JsValue::from(market.clone()),
        JsValue::from(market),
        JsValue::from("2025-01-14".to_string()),
        JsValue::from("2025-01-16".to_string()),
        JsValue::from("\"parallel\"".to_string()),
        (None, None),
    );
    let result: serde_json::Value = serde_json::from_str(
        &attribute_pnl_json(JsValue::from(instrument), inputs).expect("attribution"),
    )
    .expect("result");
    assert_redemption_attribution(&result);
}

#[wasm_bindgen_test]
fn deposit_principal_redemption_preserves_total_return_after_maturity() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use time::macros::date;

    let deposit = Deposit::builder()
        .id("WASM-ZERO-RATE-DEPOSIT".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .start_date(date!(2024 - 01 - 15))
        .maturity(date!(2025 - 01 - 15))
        .day_count(DayCount::Act360)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .fixed_rate_opt(Some(Default::default()))
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("deposit");
    assert_redemption_cash(&deposit);
    let instrument =
        serde_json::to_string(&InstrumentEnvelope::new(InstrumentJson::Deposit(deposit)))
            .expect("instrument JSON");
    let market = market_json(date!(2025 - 01 - 14), 0.04);
    let inputs = inputs_value(
        JsValue::from(market.clone()),
        JsValue::from(market),
        JsValue::from("2025-01-14".to_string()),
        JsValue::from("2025-01-16".to_string()),
        JsValue::from("\"parallel\"".to_string()),
        (None, None),
    );
    let result: serde_json::Value = serde_json::from_str(
        &attribute_pnl_json(JsValue::from(instrument), inputs).expect("attribution"),
    )
    .expect("result");
    assert_redemption_attribution(&result);
}

#[wasm_bindgen_test]
fn attribute_pnl_end_to_end_parallel() {
    let json = attribute_pnl_json(JsValue::from(bond_json()), params("\"parallel\""))
        .expect("attributePnlJson should succeed");
    let attr: serde_json::Value = serde_json::from_str(&json).expect("PnlAttribution JSON");
    // USD DCF of eight remaining 25k USNY coupons and par on Jan 16,
    // 2029. Jan 16, 2025 endpoint repriced at 4.2% against frozen 4%.
    // Allow only floating-point error on the USD million principal.
    let rates: f64 = attr["rates_curves_pnl"]["amount"]
        .as_str()
        .expect("Money amount serializes as a decimal string")
        .parse()
        .expect("decimal amount");
    assert!((rates - (-7_595.007_044_534_53)).abs() < 1e-7, "{rates}");
}

#[wasm_bindgen_test]
fn attribute_pnl_returns_structured_object_matching_json_twin() {
    let value = attribute_pnl(JsValue::from(bond_json()), params("\"parallel\""))
        .expect("attributePnl should succeed");
    assert!(
        value.as_string().is_none(),
        "attributePnl must not return a string"
    );
    let stringified = js_sys::JSON::stringify(&value)
        .expect("structured result must JSON.stringify")
        .as_string()
        .expect("stringify yields a string");
    let object: serde_json::Value = serde_json::from_str(&stringified).expect("object JSON");
    let json = attribute_pnl_json(JsValue::from(bond_json()), params("\"parallel\""))
        .expect("attributePnlJson");
    let wire: serde_json::Value = serde_json::from_str(&json).expect("wire JSON");
    assert_eq!(
        canonicalize_numbers(object),
        canonicalize_numbers(wire),
        "structured object and wire JSON must agree"
    );
}

/// Normalize every JSON number to f64 before comparing.
///
/// `JSON.stringify` on a JS number cannot express a float-typed whole number
/// (`0.0` stringifies as `0`), while serde_json keeps the int/float
/// distinction, so a structural comparison across the two routes must not
/// hinge on number subtype.
fn canonicalize_numbers(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Number(n) => {
            serde_json::Value::from(n.as_f64().expect("finite JSON number"))
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(canonicalize_numbers).collect())
        }
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, canonicalize_numbers(v)))
                .collect(),
        ),
        other => other,
    }
}

#[wasm_bindgen_test]
fn attribute_pnl_envelope_rejects_wrong_schema() {
    let envelope = format!(
        r#"{{"schema":"finstack_quant.attribution/99","attribution":{{"instrument":{},"market_t0":{},"market_t1":{},"as_of_t0":"2025-01-15","as_of_t1":"2025-01-16","method":"parallel"}}}}"#,
        bond_json(),
        market_json(time::macros::date!(2025 - 01 - 15), 0.04),
        market_json(time::macros::date!(2025 - 01 - 16), 0.042),
    );
    let envelope = js_sys::JSON::parse(&envelope).expect("valid JSON test fixture");
    let err = attribute_pnl_envelope(envelope).expect_err("wrong schema must be rejected");
    let msg: String = err
        .dyn_into::<js_sys::Error>()
        .expect("validation errors should be JavaScript Error objects")
        .message()
        .into();
    assert!(
        msg.contains("finstack_quant.attribution/99"),
        "error should name the rejected marker: {msg}"
    );
}

#[wasm_bindgen_test]
fn attribute_pnl_missing_market_data_yields_structured_error() {
    let empty = serde_json::to_string(
        &MarketContextState::try_from(&MarketContext::new()).expect("coherent market snapshot"),
    )
    .unwrap();
    let p = inputs_value(
        JsValue::from(empty.clone()),
        JsValue::from(empty),
        JsValue::from("2025-01-15".to_string()),
        JsValue::from("2025-01-16".to_string()),
        JsValue::from("\"parallel\"".to_string()),
        (None, None),
    );
    let err = attribute_pnl(JsValue::from(bond_json()), p).expect_err("missing curves must error");
    let get = |key: &str| {
        js_sys::Reflect::get(&err, &JsValue::from(key))
            .ok()
            .and_then(|v| v.as_string())
    };
    assert_eq!(get("name").as_deref(), Some("FinstackError"));
    assert_eq!(
        get("kind").as_deref(),
        Some("not_found"),
        "a missing curve is a lookup miss, as Python's KeyError"
    );
}

#[wasm_bindgen_test]
fn requested_reporting_currency_requires_fx() {
    use time::macros::date;
    let inputs = inputs_value(
        JsValue::from(market_json(date!(2025 - 01 - 15), 0.04)),
        JsValue::from(market_json(date!(2025 - 01 - 16), 0.04)),
        "2025-01-15".into(),
        "2025-01-16".into(),
        "\"parallel\"".into(),
        (Some(r#"{"target_currency":"EUR"}"#.into()), None),
    );
    assert!(attribute_pnl_json(JsValue::from(bond_json()), inputs).is_err());
}

#[wasm_bindgen_test]
fn metrics_and_taylor_preserve_rounding() {
    use time::macros::date;
    for method in [r#""metrics_based""#, r#"{"taylor":{}}"#] {
        let inputs = inputs_value(
            JsValue::from(market_json(date!(2025 - 01 - 15), 0.04)),
            JsValue::from(market_json(date!(2025 - 01 - 16), 0.04)),
            "2025-01-15".into(),
            "2025-01-16".into(),
            method.into(),
            (
                Some(r#"{"rounding_scale":4,"metrics":["dv01"]}"#.into()),
                None,
            ),
        );
        let result: serde_json::Value =
            serde_json::from_str(&attribute_pnl_json(JsValue::from(bond_json()), inputs).unwrap())
                .unwrap();
        assert_eq!(
            result["meta"]["rounding"]["output_scale_by_currency"]["USD"],
            4
        );
    }
}
