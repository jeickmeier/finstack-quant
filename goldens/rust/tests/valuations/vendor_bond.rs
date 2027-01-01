//! Isolate the option-free quote inversion from the callable tree.
//! Reference preparation and error budgets are in goldens/reconciliation/bond.md.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde_json::{Value, json};
use time::macros::date;

#[test]
fn bdt_par_call_and_straight_leg_share_dated_cash_and_yield() {
    let case: Value =
        serde_json::from_str(include_str!("../../../data/valuations/vendor_bond.json"))
            .expect("BDT control");
    let market: MarketContext = serde_json::from_value(case["market"].clone()).expect("curve");
    // The 365-day horizon includes the coupon and call at day 181. Both
    // resolutions admit each date exactly. No interpolation is required.
    for steps in [365, 730] {
        let mut input = case["instrument"].clone();
        input["instrument"]["spec"]["instrument_pricing_overrides"]["model_config"]["tree_steps"] =
            json!(steps);
        let parsed = parse_boxed_instrument_from_json(&input.to_string(), None, None)
            .expect("callable fixed coupon bond");
        for request in [
            vec!["embedded_option_value".into()],
            vec!["option_free_ytm".into()],
            vec!["option_free_ytm".into(), "embedded_option_value".into()],
            vec!["embedded_option_value".into(), "option_free_ytm".into()],
        ] {
            let result = price_instrument(
                &parsed,
                &market,
                case["valuation_date"].as_str().expect("valuation date"),
                case["model"].as_str().expect("model"),
                &request,
                PricingOptions::default(),
            )
            .expect("price at zero OAS");
            assert_eq!(result.value.currency(), Currency::USD);
            let check = |key: &str, actual: f64| {
                let target = case["expected"][key].as_f64().expect("independent target");
                let tolerance = case["tolerances"][key]["abs"].as_f64().expect("tolerance");
                assert!(
                    (actual - target).abs() <= tolerance,
                    "{steps} steps, {key}: {actual} vs {target}"
                );
            };
            check("npv", result.value.amount());
            for key in request {
                check(&key, result.get_measures()[key.as_str()]);
            }
        }
    }
}

#[test]
fn bdt_zero_spread_is_recovered_from_the_independent_clean_quote() {
    let case: Value =
        serde_json::from_str(include_str!("../../../data/valuations/vendor_bond.json"))
            .expect("BDT control");
    let market: MarketContext = serde_json::from_value(case["market"].clone()).expect("curve");
    let mut quoted = case["instrument"].clone();
    quoted["instrument"]["spec"]["instrument_pricing_overrides"]["market_quotes"] =
        json!({"quoted_clean_price_pct": 102.428_585_570_400_88});
    let mut straight = case["instrument"].clone();
    straight["instrument"]["spec"]["call_put"] = Value::Null;

    for (input, price, holder) in [
        (quoted, 1_024_285.855_704_008_8, -23_280.556_960_026_96),
        (straight, 1_047_566.412_664_035_8, 0.0),
    ] {
        let parsed = parse_boxed_instrument_from_json(&input.to_string(), None, None)
            .expect("explicit quote");
        let result = price_instrument(
            &parsed,
            &market,
            "2025-01-07",
            "tree",
            &[
                "oas".into(),
                "embedded_option_value".into(),
                "option_free_ytm".into(),
            ],
            PricingOptions::default(),
        )
        .expect("price and spread");
        assert!((result.value.amount() - price).abs() <= 1e-5);
        assert!(result.get_measures()["oas"].abs() <= 1e-10);
        assert!((result.get_measures()["embedded_option_value"] - holder).abs() <= 1e-5);
        assert!(
            (result.get_measures()["option_free_ytm"] - 0.050_620_198_810_761_24).abs() <= 1e-10
        );
    }
}

#[test]
fn street_yield_uses_may_fifth_settlement_and_unadjusted_cash() {
    let market = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD", date!(2026 - 05 - 01), 0.05, DayCount::Act365F)
                .expect("flat curve"),
        )
        .expect("market");
    // QuantLib 1.44.1 BondFunctions on the straight contractual strip.
    // Clean quotes are respectively the observed price, the midpoint
    // implied by the option display, and the price at an 8.815% yield.
    for (clean, dirty, ytm) in [
        (103.3975, 1_039_530.555_555_555_5, 0.092_419_032_170_834_93),
        (105.3775, 1_059_330.555_555_555_5, 0.088_160_380_703_353_82),
        (105.382_384_673_041_27, 1_059_379.402_285_968_2, 0.088_15),
    ] {
        let input = json!({
            "schema": "finstack_quant.instrument/1",
            "instrument": {"type": "bond", "spec": {
                "id": "STRAIGHT-STREET-QUOTES",
                "notional": {"amount": "1000000", "currency": "USD"},
                "issue_date": "2025-04-15", "maturity": "2032-04-15",
                "cashflow_spec": {"fixed": {
                    "coupon_type": "cash", "rate": "0.10",
                    "schedule": {
                        "frequency": {"count": 6, "unit": "months"},
                        "day_count": "30_360", "business_day_convention": "unadjusted",
                        "calendar_id": "weekends_only", "grid": "natural",
                        "stub": "short_front", "adjust_accrual_dates": false
                    }
                }},
                "quote_compounding": {"periodic": 2}, "discount_curve_id": "USD",
                "instrument_pricing_overrides": {"market_quotes": {"quoted_clean_price_pct": clean}},
                "attributes": {"meta": {}, "tags": []}, "settlement_days": 2, "settlement_calendar_id": "weekends_only", "ex_coupon_days": 0
            }}
        });
        let parsed = parse_boxed_instrument_from_json(&input.to_string(), None, None)
            .expect("straight bond");
        let result = price_instrument(
            &parsed,
            &market,
            "2026-05-01",
            "discounting",
            &[
                "accrued".into(),
                "dirty_price".into(),
                "ytm".into(),
                "option_free_ytm".into(),
            ],
            PricingOptions::default(),
        )
        .expect("settlement quote");
        assert!((result.get_measures()["accrued"] - 5_555.555_555_555_556).abs() <= 1e-7);
        assert!((result.get_measures()["dirty_price"] - dirty).abs() <= 1e-7);
        for key in ["ytm", "option_free_ytm"] {
            let actual = result.get_measures()[key];
            assert!(
                (actual - ytm).abs() <= 1e-10,
                "{clean}, {key}: {actual} vs {ytm}"
            );
        }
    }
}

/// Decision #7 Option B (VALUATIONS-BONDS-04 §7): retain lattice kink smoothing
/// and verify the 15%-vol BDT boundary stress case against the independent
/// 56-digit Decimal smoothed reference column in `goldens/reconciliation/bond.md`.
#[test]
fn bdt_smoothed_exercise_boundary_matches_decimal_reference() {
    let case: Value =
        serde_json::from_str(include_str!("../../../data/valuations/vendor_bond.json"))
            .expect("BDT control");
    let market: MarketContext = serde_json::from_value(case["market"].clone()).expect("curve");
    for (steps, expected_holder) in [(365, -576.663_357_661_3), (730, -576.524_024_477_3)] {
        let mut input = case["instrument"].clone();
        input["instrument"]["spec"]["call_put"]["calls"][0]["price_pct_of_par"] = json!(102.5);
        input["instrument"]["spec"]["instrument_pricing_overrides"]["model_config"]["bdt_sigma"] =
            json!(0.15);
        input["instrument"]["spec"]["instrument_pricing_overrides"]["model_config"]["tree_steps"] =
            json!(steps);
        let parsed = parse_boxed_instrument_from_json(&input.to_string(), None, None)
            .expect("callable BDT boundary bond");
        let result = price_instrument(
            &parsed,
            &market,
            case["valuation_date"].as_str().expect("valuation date"),
            case["model"].as_str().expect("model"),
            &["embedded_option_value".into()],
            PricingOptions::default(),
        )
        .expect("price BDT boundary stress case");
        let actual = result.get_measures()["embedded_option_value"];
        assert!(
            (actual - expected_holder).abs() <= 1e-5,
            "{steps} steps: embedded_option_value {actual} vs smoothed ref {expected_holder}"
        );
    }
}
