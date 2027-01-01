//! wasm-bindgen-test suite for `finstack_quant_wasm::api::cashflows`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::{
    cashflows,
    valuations::{pricing::price_instrument, typed::fixed_income::JsBond},
};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

/// Accrue a schedule JSON payload through the typed accrual engine.
fn accrued_interest(
    schedule_json: &str,
    as_of: &str,
    first_ex_dates: &str,
) -> Result<f64, JsValue> {
    let schedule =
        cashflows::schedule::JsCashFlowSchedule::from_json(JsValue::from(schedule_json))?;
    let money = cashflows::accrual::accrued_interest(
        &schedule,
        JsValue::from(as_of),
        JsValue::from("USD"),
        js_sys::JSON::parse(first_ex_dates)?,
    )?;
    let text: String = js_sys::JSON::stringify(&money)?.into();
    let money: serde_json::Value = serde_json::from_str(&text).unwrap();
    Ok(money["amount"].as_str().unwrap().parse().unwrap())
}

fn cashflow_spec_json() -> String {
    serde_json::json!({
        "notional": {
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
            "opening_date": "2024-08-31",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-08-31",
        "maturity": "2025-08-31",
        "coupon_program": [{
            "kind": "fixed",
            "spec": {
              "coupon_type": "cash",
              "rate": "0.06",
              "schedule": {
                "frequency": {"count": 12, "unit": "months"},
                "day_count": "30_360",
                "business_day_convention": "following",
                "calendar_id": "weekends_only",
                "stub": "none",
                "grid": "natural",
                "payment_lag_days": 0,
                "adjust_accrual_dates": false
              },
            },
        }],
    })
    .to_string()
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
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80)])
        .build()
        .unwrap();
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    serde_json::to_string(&ctx).unwrap()
}

fn floating_cashflow_spec_json() -> String {
    serde_json::json!({
        "notional": {
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
            "opening_date": "2025-01-15",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": "2026-01-15",
        "coupon_program": [{
            "kind": "floating",
            "spec": {
              "rate_spec": {
                "index_id": "USD-SOFR-3M", "forward_curve_id": "USD-SOFR-3M",
                "spread_bp": "150.0",
                "gearing": "1.0",
                "gearing_includes_spread": true,
                "index_floor_bp": null,
                "all_in_floor_bp": null,
                "all_in_cap_bp": null,
                "index_cap_bp": null,

                "reset_lag_days": 0,
                "fixing_calendar_id": null,
                "compounding": "simple",
                "overnight_basis": null},
              "coupon_type": "cash",
              "schedule": canonical_schedule_params_json(),
            },
        }],
    })
    .to_string()
}

fn step_up_cashflow_spec_json() -> String {
    serde_json::json!({
        "notional": {
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
            "opening_date": "2024-01-01",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-01-01",
        "maturity": "2026-01-01",
        "coupon_program": [{
            "kind": "step_up",
            "spec": {
                "coupon_type": "cash",
                "initial_rate": "0.06",
                "step_schedule": [["2025-01-01", "0.07"]],
                "schedule": {
                  "frequency": {"count": 12, "unit": "months"},
                  "day_count": "30_360",
                  "business_day_convention": "following",
                  "calendar_id": "weekends_only",
                  "stub": "none",
                  "grid": "natural",
                  "adjust_accrual_dates": false,
                  "payment_lag_days": 0
                },
            },
        }],
        "payment_program": [{
            "kind": "program",
            "steps": [
                {"until": "2025-01-01", "split": "pik"},
                {"until": "2026-01-01", "split": "cash"},
            ],
        }],
    })
    .to_string()
}

fn canonical_schedule_params_json() -> serde_json::Value {
    serde_json::json!({
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "business_day_convention": "following",
        "calendar_id": "weekends_only",
        "stub": "none",
        "grid": "natural",
        "adjust_accrual_dates": false,
        "payment_lag_days": 0,
    })
}

fn canonical_floating_coupon_json(lag: u32) -> serde_json::Value {
    serde_json::json!({
        "rate_spec": {
            "index_id": "USD-SOFR-3M", "forward_curve_id": "USD-SOFR-3M",
            "spread_bp": "150",
            "gearing": "1", "gearing_includes_spread": true, "compounding": "simple",
            "reset_lag_days": lag},
        "coupon_type": "cash",
        "schedule": canonical_schedule_params_json(),
    })
}

fn canonical_program_spec_json(
    coupon_program: serde_json::Value,
    payment_program: serde_json::Value,
) -> String {
    serde_json::json!({
        "notional": {
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
            "opening_date": "2025-01-01",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-01",
        "maturity": "2027-01-01",
        "coupon_program": coupon_program,
        "payment_program": payment_program,
    })
    .to_string()
}

fn floating_market_context_json() -> String {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    let base = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 15)
        .unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80)])
        .build()
        .unwrap();
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(DayCount::Act360)
        .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, 0.965), (5.0, 0.80)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    serde_json::to_string(&ctx).unwrap()
}

fn build_schedule_json(
    spec_json: &str,
    market_json: Option<&str>,
    as_of: Option<&str>,
) -> Result<String, JsValue> {
    let as_of = as_of.map(JsValue::from);
    let schedule = match market_json {
        Some(market_json) => {
            let market =
                finstack_quant_wasm::api::core::market_context::JsMarketContext::from_json(
                    JsValue::from(market_json),
                )?;
            cashflows::schedule::build_cashflow_schedule_with_market(
                JsValue::from(spec_json),
                &market,
                as_of,
            )?
        }
        None => cashflows::schedule::build_cashflow_schedule(JsValue::from(spec_json), as_of)?,
    };
    schedule.to_json()
}

fn validate_schedule_json(schedule_json: &str) -> Result<String, JsValue> {
    let schedule =
        cashflows::schedule::JsCashFlowSchedule::from_json(JsValue::from(schedule_json))?;
    schedule.validate()?;
    schedule.to_json()
}

fn settlements_json(schedule_json: &str) -> Result<String, JsValue> {
    let schedule =
        cashflows::schedule::JsCashFlowSchedule::from_json(JsValue::from(schedule_json))?;
    let flows = schedule.get_settlements(JsValue::from("2024-08-31"), JsValue::TRUE)?;
    js_sys::JSON::stringify(&flows).map(String::from)
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_builds_accrues_and_prices_custom_bond() {
    let schedule_json =
        build_schedule_json(&cashflow_spec_json(), None, None).expect("schedule should build");
    let validated = validate_schedule_json(&schedule_json).expect("valid schedule");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&schedule_json).unwrap(),
        serde_json::from_str::<serde_json::Value>(&validated).unwrap()
    );
    let flows_json = settlements_json(&schedule_json).expect("dated flows");
    let flows: Vec<serde_json::Value> = serde_json::from_str(&flows_json).unwrap();
    let schedule: serde_json::Value = serde_json::from_str(&schedule_json).unwrap();
    assert_eq!(flows.len(), schedule["flows"].as_array().unwrap().len());
    assert!(accrued_interest(&schedule_json, "2025-02-28", "[]").unwrap() > 0.0);

    let schedule_val: serde_json::Value = serde_json::from_str(&schedule_json).unwrap();
    let custom_spec = serde_json::json!({
        "fixed": {
            "coupon_type": "cash",
            "rate": "0.0",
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
    let usd = finstack_quant_wasm::api::core::currency::JsCurrency::new(JsValue::from("USD"))
        .expect("USD");
    let notional =
        finstack_quant_wasm::api::core::money::JsMoney::new(JsValue::from(1_000_000.0), &usd, None)
            .expect("notional");
    let instrument_json = JsBond::builder()
        .id(JsValue::from("CUSTOM-CF"))
        .expect("id")
        .notional(&notional)
        .expect("notional")
        .issue_date(JsValue::from("2024-09-03"))
        .expect("issue")
        .maturity(JsValue::from("2026-09-03"))
        .expect("maturity")
        .cashflow_spec(JsValue::from(custom_spec.to_string()))
        .expect("spec")
        .custom_cashflows(JsValue::from(schedule_val.to_string()))
        .expect("custom cashflows")
        .quote_compounding(JsValue::from("{\"periodic\":4}"))
        .expect("compounding")
        .discount_curve_id(JsValue::from("USD-OIS"))
        .expect("curve")
        .instrument_pricing_overrides(JsValue::from(
            r#"{"market_quotes":{"quoted_clean_price_pct":99.0}}"#,
        ))
        .expect("overrides")
        .build()
        .expect("typed bond")
        .to_json()
        .expect("bond JSON");
    // `priceInstrument` hands back a structured JS object; stringify to decode
    // it (a `Map` would collapse to `{}` and fail the assertion below).
    let priced = price_instrument(
        JsValue::from(&instrument_json),
        JsValue::from(&market_context_json()),
        JsValue::from("2024-09-03"),
        Some(JsValue::from("discounting".to_string())),
        None,
        None,
    )
    .expect("price custom bond");
    let result_json: String = js_sys::JSON::stringify(&priced)
        .expect("valuation result must be JSON.stringify-able")
        .into();
    let result: serde_json::Value = serde_json::from_str(&result_json).unwrap();
    assert_eq!(result["instrument_id"], "CUSTOM-CF");
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_builds_floating_schedule_with_market_json() {
    let market_json = floating_market_context_json();
    let schedule_json = build_schedule_json(
        &floating_cashflow_spec_json(),
        Some(&market_json),
        Some("2025-01-15"),
    )
    .expect("floating schedule should build with market");
    let schedule: serde_json::Value = serde_json::from_str(&schedule_json).unwrap();
    let float_flows: Vec<_> = schedule["flows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|flow| flow["kind"] == "floating")
        .collect();

    // Offline Decimal projection of the two log-linear SOFR strips at T+2,
    // plus 150 bp. The last quote matures Jan 20 after the US holiday while
    // the coupon accrues only through Jan 15. USD 1e-8 covers binary64 rates
    // on the USD 1m notional.
    let expected = [
        (
            "2025-04-15",
            0.050_786_311_723_801_18,
            12_696.577_930_950_294,
        ),
        ("2025-07-15", 0.050_788_085_196_132, 12_838.099_313_466_7),
        (
            "2025-10-15",
            0.050_789_858_785_561_52,
            12_979.630_578_532_388,
        ),
        (
            "2026-01-15",
            0.051_990_967_205_829_31,
            13_286.580_508_156_38,
        ),
    ];
    assert_eq!(float_flows.len(), expected.len());
    for (flow, (date, rate, usd)) in float_flows.iter().zip(expected) {
        assert_eq!(flow["date"], date);
        assert_eq!(flow["amount"]["currency"], "USD");
        assert!((flow["rate"].as_f64().unwrap() - rate).abs() < 1e-14);
        let amount = flow["amount"]["amount"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap();
        assert!((amount - usd).abs() < 1e-8);
    }
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_builds_step_up_with_payment_program() {
    let schedule_json =
        build_schedule_json(&step_up_cashflow_spec_json(), None, None).expect("step-up builds");
    let schedule: serde_json::Value =
        serde_json::from_str(&schedule_json).expect("schedule JSON parses");
    // Annual 30/360. The first 6% coupon capitalizes in full and the
    // second pays 7% cash on USD 1.06m, followed by redemption at par.
    let flows = schedule["flows"].as_array().expect("flows array");
    assert_eq!(flows.len(), 4);
    assert_eq!(flows[1]["kind"], "pik");
    assert_eq!(flows[1]["date"], "2025-01-01");
    assert_eq!(flows[1]["rate"], 0.06);
    assert_eq!(flows[1]["amount"]["amount"], "0");
    assert_eq!(flows[1]["principal_delta"]["amount"], "60000");
    assert_eq!(flows[2]["kind"], "fixed");
    assert_eq!(flows[2]["date"], "2026-01-01");
    assert_eq!(flows[2]["rate"], 0.07);
    assert_eq!(flows[2]["amount"]["amount"], "74200");
    assert_eq!(flows[3]["kind"], "notional");
    assert_eq!(flows[3]["amount"]["amount"], "1060000");
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_builds_fixed_to_float_and_explicit_windows() {
    let fixed_to_float = |lag| {
        canonical_program_spec_json(
            serde_json::json!([{
                "kind": "fixed_to_float",
                "switch": "2026-01-01",
                "fixed": {"coupon_type": "cash", "rate": "0.04", "schedule": canonical_schedule_params_json()},
                "floating": canonical_floating_coupon_json(lag),
            }]),
            serde_json::json!([]),
        )
    };
    let market = floating_market_context_json();
    let error = build_schedule_json(&fixed_to_float(0), Some(&market), Some("2025-01-15"))
        .expect_err("New Year's Day has no Term SOFR publication");
    assert!(format!("{error:?}").contains("no publication on 2026-01-01"));
    let schedule = build_schedule_json(&fixed_to_float(2), Some(&market), Some("2025-01-15"))
        .expect("T-2 fixed-to-float schedule builds");
    let schedule: serde_json::Value = serde_json::from_str(&schedule).expect("schedule parses");
    let kinds: std::collections::HashSet<_> = schedule["flows"]
        .as_array()
        .expect("flows array")
        .iter()
        .filter_map(|flow| flow["kind"].as_str())
        .collect();
    assert!(kinds.contains("fixed"));
    assert!(kinds.contains("floating"));

    let explicit_windows = canonical_program_spec_json(
        serde_json::json!([
            {
                "kind": "fixed_window",
                "start": "2025-01-01",
                "end": "2026-01-01",
                "spec": {
                    "coupon_type": "cash",
                    "rate": "0.04",
                    "schedule": canonical_schedule_params_json(),
                },
            },
            {
                "kind": "floating_window",
                "start": "2026-01-01",
                "end": "2027-01-01",
                "spec": canonical_floating_coupon_json(2),
            },
        ]),
        serde_json::json!([]),
    );
    build_schedule_json(&explicit_windows, Some(&market), Some("2025-01-15"))
        .expect("explicit fixed/floating windows build");
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_reports_overlapping_payment_windows() {
    let spec = canonical_program_spec_json(
        serde_json::json!([{
            "kind": "fixed",
            "spec": {
                "coupon_type": "cash",
                "rate": "0.04",
                "schedule": canonical_schedule_params_json(),
            },
        }]),
        serde_json::json!([
            {
                "kind": "window",
                "start": "2025-01-01",
                "end": "2026-06-01",
                "split": "pik",
            },
            {
                "kind": "window",
                "start": "2026-01-01",
                "end": "2027-01-01",
                "split": "cash",
            },
        ]),
    );
    let error =
        build_schedule_json(&spec, None, None).expect_err("overlapping payment windows fail");
    assert!(format!("{error:?}").contains("overlapping payment windows"));
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_accepts_ex_dates_and_missing_quoted_clean_price_pct() {
    let schedule_json =
        build_schedule_json(&cashflow_spec_json(), None, None).expect("schedule should build");
    let first_ex_dates = r#"["2025-08-27"]"#;
    assert!(accrued_interest(&schedule_json, "2025-02-28", first_ex_dates).unwrap() > 0.0);
    assert!(accrued_interest(&schedule_json, "2025-08-29", first_ex_dates).unwrap() < 0.0);
    assert!(accrued_interest(&schedule_json, "2025-08-29", "[]").unwrap() > 0.0);

    let custom_spec = serde_json::json!({
        "fixed": {
            "coupon_type": "cash",
            "rate": "0.0",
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
    let usd = finstack_quant_wasm::api::core::currency::JsCurrency::new(JsValue::from("USD"))
        .expect("USD");
    let notional =
        finstack_quant_wasm::api::core::money::JsMoney::new(JsValue::from(1_000_000.0), &usd, None)
            .expect("notional");
    let instrument_json = JsBond::builder()
        .id(JsValue::from("CUSTOM-CF-NO-QUOTE"))
        .expect("id")
        .notional(&notional)
        .expect("notional")
        .issue_date(JsValue::from("2024-09-03"))
        .expect("issue")
        .maturity(JsValue::from("2026-09-03"))
        .expect("maturity")
        .cashflow_spec(JsValue::from(custom_spec.to_string()))
        .expect("spec")
        .custom_cashflows(JsValue::from(&schedule_json))
        .expect("custom cashflows")
        .quote_compounding(JsValue::from("{\"periodic\":1}"))
        .expect("compounding")
        .discount_curve_id(JsValue::from("USD-OIS"))
        .expect("curve")
        .build()
        .expect("typed bond")
        .to_json()
        .expect("bond JSON");
    let instrument: serde_json::Value = serde_json::from_str(&instrument_json).unwrap();
    assert_eq!(instrument["instrument"]["spec"]["id"], "CUSTOM-CF-NO-QUOTE");
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_rejects_bad_inputs() {
    let schedule_json =
        build_schedule_json(&cashflow_spec_json(), None, None).expect("schedule should build");

    assert!(validate_schedule_json("{not json").is_err());
    assert!(accrued_interest(&schedule_json, "2025-02-30", "[]").is_err());
    let obsolete = r#"{"frequency":{"count":12,"unit":"months"}}"#;
    assert!(accrued_interest(&schedule_json, "2025-02-28", obsolete).is_err());
}

#[wasm_bindgen_test]
fn cashflows_json_bridge_rejects_amortization_over_notional() {
    let schedule_json =
        build_schedule_json(&cashflow_spec_json(), None, None).expect("schedule should build");
    let mut schedule: serde_json::Value = serde_json::from_str(&schedule_json).unwrap();
    schedule["flows"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "date": "2025-03-31",
            "reset_date": null,
            "amount": {"amount": "1000011", "currency": "USD"},
            "kind": "amortization",
            "principal_delta": {"amount": "-1000011", "currency": "USD"},
            "principal_date": "2025-03-31",
            "accrual_factor": 0.0,
            "rate": null,
        }));

    assert!(validate_schedule_json(&schedule.to_string()).is_err());
}
