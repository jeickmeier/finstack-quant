//! wasm-bindgen-test suite for `api::core` market-data and date bindings.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::core::dates::{
    JsDayCount, JsDayCountContext, JsVolatilityClock, create_date,
};
use finstack_quant_wasm::api::core::market_discount::JsDiscountCurve;
use finstack_quant_wasm::api::core::market_forward::JsForwardCurve;
use finstack_quant_wasm::api::core::market_fx::*;
use finstack_quant_wasm::api::core::market_fx::{JsFxConversionPolicy, JsFxMatrix};
use finstack_quant_wasm::api::core::surfaces::{JsFxDeltaVolSurface, JsVolCube};
use finstack_quant_wasm::api::models::volatility::{
    get_cube_vol, get_cube_vol_clamped, get_fx_delta_pillar_vols, get_fx_delta_vol,
};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

#[wasm_bindgen_test]
fn fx_matrix_rate_returns_structured_result() {
    let matrix = JsFxMatrix::new(JsValue::NULL).expect("direct-quote matrix");
    matrix
        .set_quotes(serde_wasm_bindgen::to_value(&[("EUR", "USD", 1.10)]).expect("quote array"))
        .unwrap();

    let result = matrix
        .rate(
            JsValue::from("EUR"),
            JsValue::from("USD"),
            JsValue::from("2024-01-02"),
            &JsFxConversionPolicy::cashflow_date(),
        )
        .unwrap();

    assert!((result.rate() - 1.10).abs() < 1e-12);
    assert!(!result.triangulated());
}

#[wasm_bindgen_test]
fn forward_curve_rate_between_and_index_tenor() {
    // Offline 60-digit Decimal. ACT/360 simple deposits over 91 and 92 days,
    // 4% then 4.5%. Allow for binary64 rounding in the factor ratios.
    let t_3m = 0.252_777_777_777_777_77;
    let t_6m = 0.508_333_333_333_333_3;
    let p_3m = 0.989_990_100_098_999;
    let p_6m = 0.978_734_651_605_535_3;
    let options = js_sys::JSON::parse(
        &serde_json::json!({
            "id": "USD-SOFR-3M",
            "baseDate": "2025-01-01",
            "knots": [t_3m, p_3m, t_6m, p_6m],
            "dayCount": "act_360",
            "interp": "log_linear",
            "extrapolation": "extend",
            "indexTenor": "3M"
        })
        .to_string(),
    )
    .expect("valid options");
    let curve = JsForwardCurve::new(options).expect("forward curve");
    let rate = |t1: f64, t2: f64, accrual: f64| {
        curve.rate_between(JsValue::from(t1), JsValue::from(t2), JsValue::from(accrual))
    };

    assert!(
        (rate(0.0, t_3m, 0.252_777_777_777_777_77).expect("first period") - 0.04).abs() < 1e-14
    );
    assert!(
        (rate(t_3m, t_6m, 0.255_555_555_555_555_54).expect("second period") - 0.045).abs() < 1e-14
    );
    assert!(rate(t_3m, t_3m, 0.0).is_err());
    assert!(rate(t_6m, t_3m, -0.255_555_555_555_555_54).is_err());

    assert_eq!(curve.knots().len(), 3);
    assert_eq!(curve.factors()[0], 1.0);
    assert_eq!(curve.index_tenor().as_deref(), Some("3M"));
}

/// `DiscountCurve` options object built from JSON text.
fn discount_options(options: serde_json::Value) -> JsValue {
    js_sys::JSON::parse(&options.to_string()).expect("valid options")
}

#[wasm_bindgen_test]
fn discount_curve_negative_rate_and_strict_options_are_explicit() {
    let chf = serde_json::json!({
        "id": "CHF-OIS",
        "baseDate": "2025-01-01",
        "knots": [0.0, 1.0, 1.0, 1.002],
        "interp": "linear",
        "extrapolation": "extend",
        "dayCount": "act_365f",
    });
    let curve = JsDiscountCurve::new(discount_options(chf.clone())).expect("negative-rate curve");
    assert!(
        curve
            .forward(JsValue::from(0.0), JsValue::from(1.0))
            .expect("negative forward")
            < 0.0
    );

    let mut legacy_mode = chf.clone();
    legacy_mode["validationMode"] = "negative_rate_friendly".into();
    assert!(JsDiscountCurve::new(discount_options(legacy_mode)).is_err());

    let mut stray_floor = chf.clone();
    stray_floor["forwardFloor"] = (-0.01).into();
    assert!(JsDiscountCurve::new(discount_options(stray_floor)).is_err());

    let mut missing_dc = chf;
    missing_dc.as_object_mut().unwrap().remove("dayCount");
    assert!(JsDiscountCurve::new(discount_options(missing_dc)).is_err());
}

#[wasm_bindgen_test]
fn fx_matrix_requires_an_explicit_routing_choice() {
    assert!(JsFxMatrix::new(JsValue::UNDEFINED).is_err());
    assert!(JsFxMatrix::new(JsValue::NULL).is_ok());
    assert!(JsFxMatrix::new(JsValue::from("USD")).is_ok());
}

#[wasm_bindgen_test]
fn fx_matrix_policy_can_be_reused() {
    let matrix = JsFxMatrix::new(JsValue::NULL).expect("direct-quote matrix");
    let policy = JsFxConversionPolicy::cashflow_date();
    matrix
        .set_quote_on(
            JsValue::from("EUR"),
            JsValue::from("USD"),
            JsValue::from("2024-01-02"),
            &policy,
            JsValue::from(1.10),
        )
        .unwrap();
    let first = matrix
        .rate(
            JsValue::from("EUR"),
            JsValue::from("USD"),
            JsValue::from("2024-01-02"),
            &policy,
        )
        .unwrap();
    let second = matrix
        .rate(
            JsValue::from("EUR"),
            JsValue::from("USD"),
            JsValue::from("2024-01-02"),
            &policy,
        )
        .unwrap();
    assert_eq!(first.rate(), second.rate());
}

fn fx_quote_options() -> js_sys::Object {
    js_sys::Object::new()
}

#[wasm_bindgen_test]
fn fx_delta_vol_surface_basic_accessors_and_implied_vol() {
    let ref_date = create_date(JsValue::from(2025), JsValue::from(1), JsValue::from(15)).unwrap();
    let clock = JsVolatilityClock::new(
        JsValue::from(ref_date),
        JsValue::from(JsDayCount::act365f()),
        None,
    )
    .unwrap();
    let opts = fx_quote_options();
    js_sys::Reflect::set(&opts, &"expiryClock".into(), &JsValue::from(clock)).unwrap();
    let surface = JsFxDeltaVolSurface::new(
        JsValue::from("EURUSD-DELTA-VOL"),
        JsValue::from("EUR/USD"),
        JsValue::from([0.25, 0.5, 1.0].to_vec()),
        JsValue::from([0.08, 0.085, 0.09].to_vec()),
        JsValue::from([0.01, 0.012, 0.015].to_vec()),
        JsValue::from([0.005, 0.006, 0.007].to_vec()),
        Some(opts.into()),
    )
    .unwrap();

    assert_eq!(surface.id(), "EURUSD-DELTA-VOL");
    assert_eq!(surface.pair(), "EUR/USD");
    assert_eq!(surface.quote_type(), "black_lognormal");
    assert_eq!(surface.expiry_clock().unwrap().reference_date(), ref_date);
    assert_eq!(surface.expiries().as_ref(), [0.25, 0.5, 1.0]);

    let pillar = get_fx_delta_pillar_vols(&surface, JsValue::from(0)).unwrap();
    assert_eq!(
        js_sys::Object::keys(&js_sys::Object::from(pillar.clone())).length(),
        3
    );
    let atm = js_sys::Reflect::get(&pillar, &JsValue::from_str("atm"))
        .unwrap()
        .as_f64()
        .unwrap();
    assert!((atm - 0.08).abs() < 1e-12);

    // ATM-DNS strike at expiry 1.0 should recover the 0.09 ATM vol.
    let forward: f64 = 1.20;
    let atm_vol: f64 = 0.09;
    // Unadjusted forward delta-neutral strike, independently evaluated in Decimal.
    let k_atm = 1.204_869_854_799_488;
    let vol = get_fx_delta_vol(
        &surface,
        JsValue::from(1.0),
        JsValue::from(k_atm),
        JsValue::from(forward),
        JsValue::from("flat"),
        JsValue::from(1e-3),
    )
    .unwrap();
    let vol = js_sys::Reflect::get(&vol, &JsValue::from_str("sigma"))
        .unwrap()
        .as_f64()
        .unwrap();
    assert!((vol - atm_vol).abs() < 1e-9);
}

#[wasm_bindgen_test]
fn fx_delta_vol_surface_rejects_mixed_10d_arguments() {
    let opts = fx_quote_options();
    js_sys::Reflect::set(&opts, &"rr10d".into(), &JsValue::from(vec![0.018, 0.020])).unwrap();
    match JsFxDeltaVolSurface::new(
        JsValue::from("BAD"),
        JsValue::from("EUR/USD"),
        JsValue::from([0.25, 0.5].to_vec()),
        JsValue::from([0.08, 0.085].to_vec()),
        JsValue::from([0.01, 0.012].to_vec()),
        JsValue::from([0.005, 0.006].to_vec()),
        Some(opts.into()),
    ) {
        Ok(_) => panic!("mixed rr10d/bf10d must error"),
        Err(err) => {
            // Structured errors are `js_sys::Error` objects: the message lives
            // on `.message`, not on the value's string form.
            let msg = js_sys::Reflect::get(&err, &"message".into())
                .ok()
                .and_then(|m| m.as_string())
                .unwrap_or_default();
            let kind = js_sys::Reflect::get(&err, &"kind".into())
                .ok()
                .and_then(|k| k.as_string())
                .unwrap_or_default();
            assert!(
                msg.contains("rr_10d and bf_10d must both be provided or both omitted"),
                "unexpected error message: {msg}"
            );
            assert_eq!(kind, "validation");
        }
    }
}

#[wasm_bindgen_test]
fn normal_sabr_requires_positive_shifted_levels_when_beta_is_positive() {
    let cev = JsVolCube::new(
        JsValue::from("CEV"),
        JsValue::from([1.0].to_vec()),
        JsValue::from([2.0].to_vec()),
        JsValue::from(r#"[{"alpha":0.01,"beta":0.5,"rho":-0.2,"nu":0.4}]"#),
        JsValue::from([-0.01].to_vec()),
        None,
    )
    .unwrap();
    assert!(
        get_cube_vol(
            &cev,
            JsValue::from(1.0),
            JsValue::from(2.0),
            JsValue::from(-0.01),
            JsValue::from("normal"),
        )
        .is_err()
    );
    assert!(
        get_cube_vol_clamped(
            &cev,
            JsValue::from(1.0),
            JsValue::from(2.0),
            JsValue::from(-0.01),
            JsValue::from("normal"),
        )
        .is_err()
    );

    let normal = JsVolCube::new(
        JsValue::from("NORMAL"),
        JsValue::from([1.0].to_vec()),
        JsValue::from([2.0].to_vec()),
        JsValue::from(r#"[{"alpha":0.01,"beta":0.0,"rho":-0.2,"nu":0.4}]"#),
        JsValue::from([-0.01].to_vec()),
        None,
    )
    .unwrap();
    assert!(
        get_cube_vol(
            &normal,
            JsValue::from(1.0),
            JsValue::from(2.0),
            JsValue::from(-0.02),
            JsValue::from("normal"),
        )
        .unwrap()
        .is_finite()
    );
}

#[wasm_bindgen_test]
fn day_count_context_supports_context_dependent_conventions() {
    let start = create_date(JsValue::from(2024), JsValue::from(1), JsValue::from(1)).unwrap();
    let end = create_date(JsValue::from(2024), JsValue::from(7), JsValue::from(1)).unwrap();

    assert!(
        JsDayCount::act_act_isma()
            .year_fraction(
                JsValue::from(start),
                JsValue::from(end),
                &JsDayCountContext::new(None, None, None, None, None).expect("empty context")
            )
            .is_err()
    );

    let period = js_sys::Array::of2(&JsValue::from(start), &JsValue::from(end));
    let isma_ctx = JsDayCountContext::new(
        None,
        Some(JsValue::from("6M")),
        None,
        Some(JsValue::from(period)),
        None,
    )
    .expect("context");
    let isma = JsDayCount::act_act_isma()
        .year_fraction(JsValue::from(start), JsValue::from(end), &isma_ctx)
        .unwrap();
    assert!((isma - 0.5).abs() < 1e-12);

    let bus_ctx = JsDayCountContext::new(Some(JsValue::from("target2")), None, None, None, None)
        .expect("context");
    let bus = JsDayCount::bus252()
        .year_fraction(JsValue::from(start), JsValue::from(end), &bus_ctx)
        .unwrap();
    assert!(bus > 0.0);
}

#[wasm_bindgen_test]
fn day_count_exposes_act365l_and_signed_fraction() {
    let start = create_date(JsValue::from(2024), JsValue::from(1), JsValue::from(1)).unwrap();
    let end = create_date(JsValue::from(2025), JsValue::from(1), JsValue::from(1)).unwrap();
    let empty = JsDayCountContext::new(None, None, None, None, None).expect("empty context");
    let ctx = JsDayCountContext::new(
        None,
        Some(JsValue::from("1Y")),
        None,
        Some(js_sys::Array::of2(&JsValue::from(start), &JsValue::from(end)).into()),
        None,
    )
    .expect("coupon context");
    assert_eq!(
        JsDayCount::act365l()
            .year_fraction(JsValue::from(start), JsValue::from(end), &ctx)
            .unwrap(),
        1.002_739_726_027_397_4,
        "the whole of 2024 in a period ending in common year 2025"
    );
    assert!(
        JsDayCount::act365l()
            .year_fraction(JsValue::from(start), JsValue::from(end), &empty)
            .is_err()
    );
    assert!(
        JsDayCount::act365l()
            .signed_year_fraction(JsValue::from(start), JsValue::from(end), &empty)
            .is_err()
    );
    assert_eq!(
        JsDayCount::act_act()
            .signed_year_fraction(JsValue::from(end), JsValue::from(start), &empty)
            .unwrap(),
        -1.0
    );
}

#[wasm_bindgen_test]
fn act365l_partial_fraction_uses_enclosing_coupon_year() {
    let start = create_date(JsValue::from(2023), JsValue::from(10), JsValue::from(15)).unwrap();
    let query = create_date(JsValue::from(2023), JsValue::from(12), JsValue::from(15)).unwrap();
    let end = create_date(JsValue::from(2024), JsValue::from(4), JsValue::from(15)).unwrap();
    let ctx = JsDayCountContext::new(
        None,
        Some(JsValue::from("6M")),
        None,
        Some(js_sys::Array::of2(&JsValue::from(start), &JsValue::from(end)).into()),
        None,
    )
    .expect("coupon context");
    let accrued = JsDayCount::act365l()
        .year_fraction(JsValue::from(start), JsValue::from(query), &ctx)
        .unwrap();
    assert!((accrued - 0.166_666_666_666_666_66).abs() < 1e-14);
}

#[wasm_bindgen_test]
fn discount_curve_new_and_accessors() {
    let curve = JsDiscountCurve::new(discount_options(serde_json::json!({
        "id": "USD-OIS",
        "baseDate": "2024-01-15",
        "knots": [0.5, 0.99, 1.0, 0.98, 2.0, 0.96],
        "interp": "monotone_convex",
        "extrapolation": "extend",
        "dayCount": "act_365f",
    })))
    .expect("discount curve");
    assert_eq!(curve.id(), "USD-OIS");
    assert_eq!(curve.base_date(), "2024-01-15");
    assert!((curve.df(JsValue::from(0.5)).unwrap() - 0.99).abs() < 1e-6);
    assert!((curve.df(JsValue::from(1.0)).unwrap() - 0.98).abs() < 1e-6);
    assert!(
        curve
            .zero_rate(JsValue::from(1.0), JsValue::from("continuous"))
            .unwrap()
            > 0.0
    );
    let f = curve
        .forward(JsValue::from(0.5), JsValue::from(1.0))
        .expect("forward rate");
    assert!(f > 0.0);
}

#[wasm_bindgen_test]
fn discount_curve_flat_uses_continuous_compounding() {
    let curve = JsDiscountCurve::flat(
        JsValue::from("USD-OIS"),
        JsValue::from("2024-01-15"),
        JsValue::from(0.04),
        JsValue::from("act_365f"),
    )
    .expect("flat discount curve");

    // Offline 60-digit Decimal continuous discount factors for flat 4%.
    for (t, expected) in [
        (0.0, 1.0),
        (0.25, 0.990_049_833_749_168_1),
        (1.0, 0.960_789_439_152_323_2),
        (5.0, 0.818_730_753_077_981_8),
        (30.0, 0.301_194_211_912_202_1),
    ] {
        assert!((curve.df(JsValue::from(t)).unwrap() - expected).abs() < 1e-12);
    }
    assert!(
        (curve
            .forward(JsValue::from(2.0), JsValue::from(9.0))
            .expect("flat forward")
            - 0.04)
            .abs()
            < 1e-12
    );
}

#[wasm_bindgen_test]
fn fx_matrix_quote_and_rate() {
    let m = JsFxMatrix::new(JsValue::NULL).expect("direct-quote matrix");
    m.set_quotes(serde_wasm_bindgen::to_value(&[("USD", "EUR", 0.92)]).expect("quote array"))
        .expect("set quote");
    let r = m
        .rate(
            JsValue::from("USD"),
            JsValue::from("EUR"),
            JsValue::from("2024-01-15"),
            &JsFxConversionPolicy::cashflow_date(),
        )
        .expect("fx rate");
    assert!((r.rate() - 0.92).abs() < 1e-9);
    assert!(!r.triangulated());
}

#[wasm_bindgen_test]
fn fx_pair_convention_keeps_order_and_explicit_pip_size() {
    let conv = JsFxPairConvention::new(
        JsValue::from("USD"),
        JsValue::from("JPY"),
        JsValue::from(0.01),
    )
    .expect("USDJPY convention");
    assert_eq!(conv.base().to_string(), "USD");
    assert_eq!(conv.quote().to_string(), "JPY");
    assert!((conv.pip_size() - 0.01).abs() < 1e-12);
    assert!(
        JsFxPairConvention::new(
            JsValue::from("EUR"),
            JsValue::from("EUR"),
            JsValue::from(0.0001)
        )
        .is_err()
    );
    let inverted = invert_fx_rate(JsValue::from(1.10)).expect("positive rate");
    assert!((inverted - 0.909_090_909_090_909_1).abs() < 1e-12);
}
