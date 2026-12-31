//! Integration tests for CDS Option Greeks calculations.

use super::common::*;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::{
    assert_finite, assert_non_negative, assert_positive,
};
use time::macros::date;

#[test]
fn test_delta_call_positive() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);
    let option = CdsOptionBuilder::new().call().build(as_of);

    let result = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let delta = *result.get_measures().get("delta").unwrap();
    assert!(result.get_measures()["cds_option_allowance::absolute::delta"] > 0.0);

    assert_finite(delta, "Call delta");
    assert_non_negative(delta, "Call delta should be non-negative");
}

#[test]
fn dated_gamma_requires_the_spread_curvature_key() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);
    let option = CdsOptionBuilder::new().build(as_of);
    let error = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("CDX market"), "{error}");
}

#[test]
fn spread_gamma_rejects_an_unrepresentable_squared_step() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);
    let mut option = CdsOptionBuilder::new().build(as_of);
    option
        .metric_pricing_overrides
        .bump_config
        .credit_spread_bump_bp = Some(1e-200);
    let error = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::SpreadGamma],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("spread gamma step"), "{error}");
}

#[test]
fn test_gamma_positive() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);
    let option = CdsOptionBuilder::new().build(as_of);

    let result = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::SpreadGamma],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let gamma = *result.get_measures().get("spread_gamma").unwrap();
    assert!(result.get_measures()["cds_option_allowance::absolute::spread_gamma"] > 0.0);

    assert_finite(gamma, "Gamma");
    assert_non_negative(gamma, "Gamma should be non-negative");
}

#[test]
fn vega_uses_the_default_one_point_bump_and_accepts_an_override() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let mut option = CdsOptionBuilder::new().build(as_of);
    let mut vega = |bump| {
        option.metric_pricing_overrides.bump_config.vol_bump_decimal = bump;
        option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Vega],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect("registered vega")
            .get_measures()[&MetricId::Vega]
    };
    let default = vega(None);
    assert_positive(default, "Vega");
    assert_eq!(default, vega(Some(0.01)));
    assert_ne!(default, vega(Some(0.05)));
}

#[test]
fn test_theta_exists() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let option = CdsOptionBuilder::new().build(as_of);

    let result = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let theta = *result.get_measures().get("theta").unwrap();

    assert_finite(theta, "Theta");
    // Theta typically negative for long options (time decay)
}

#[test]
fn test_cs01_call_positive() {
    let as_of = date!(2025 - 01 - 01);
    let source = standard_market(as_of);
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source,
        as_of,
        "HZ-SN",
        "CDS-OPTION-ENTITY",
        "USD-OIS",
    )
    .expect("hazard calibration should succeed");
    let market = source.insert(hazard).expect("insert market curve");
    let option = CdsOptionBuilder::new().call().build(as_of);

    let result = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let cs01 = *result.get_measures().get("cs01").unwrap();
    assert!(result.get_measures()["cds_option_allowance::absolute::cs01"] > 0.0);

    assert_finite(cs01, "CS01");
    assert_positive(cs01, "Call option CS01 should be positive");
}

#[test]
fn test_dv01_positive() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let option = CdsOptionBuilder::new().build(as_of);

    let result = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let dv01 = *result.get_measures().get("dv01").unwrap();
    assert!(result.get_measures()["cds_option_allowance::absolute::dv01"] > 0.0);

    // DV01 = PV(rate+1bp) - PV(base); sign depends on instrument structure
    assert_finite(dv01, "DV01");
}

#[test]
fn test_delta_moneyness_effect() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);

    let mut deltas = Vec::new();
    // Strike from deep ITM to deep OTM for a call
    for strike in [50.0, 100.0, 200.0, 300.0, 500.0] {
        let option = CdsOptionBuilder::new().call().strike(strike).build(as_of);
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .unwrap();
        let delta = *result.get_measures().get("delta").unwrap();
        deltas.push((strike, delta));
    }

    // Delta should decrease as strike increases (call becomes more OTM)
    assert_decreasing(&deltas, "Strike", "Call delta");
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn test_gamma_peaks_atm() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);

    let mut gammas = Vec::new();
    for strike in [50.0, 100.0, 150.0, 200.0, 250.0, 300.0] {
        let option = CdsOptionBuilder::new().strike(strike).build(as_of);
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::SpreadGamma],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .unwrap();
        let gamma = *result.get_measures().get("spread_gamma").unwrap();
        gammas.push((strike, gamma));
    }

    // The 120 bp quoted curve puts the forward between the 100 and 150 bp strikes.
    let (peak_strike, peak_gamma) = gammas
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .expect("strike grid");
    assert_positive(peak_gamma, "Maximum gamma should be positive");
    assert!(
        (100.0..=150.0).contains(&peak_strike),
        "peak gamma at {peak_strike} bp"
    );
}

#[test]
fn test_vega_time_decay() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);

    let mut vegas = Vec::new();
    for months in [3, 6, 12, 24] {
        let option = CdsOptionBuilder::new()
            .expiry_months(months)
            .cds_maturity_months(months + 48)
            .build(as_of);
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Vega],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .unwrap();
        let vega = *result.get_measures().get("vega").unwrap();
        vegas.push((months as f64, vega));
    }

    // Vega should increase with time (more uncertainty)
    assert_increasing(&vegas, "Time to expiry", "Vega");
}

#[test]
fn test_near_expiry_greeks_decline() {
    // Test that greeks decline as we approach expiry
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);

    let long_dated = CdsOptionBuilder::new()
        .expiry_months(12)
        .cds_maturity_months(60)
        .build(as_of);

    let short_dated = CdsOptionBuilder::new()
        .expiry_months(1)
        .cds_maturity_months(13)
        .build(as_of);

    let long_vega = *long_dated
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();
    let short_vega = *short_dated
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .unwrap();

    // Longer-dated should have higher vega
    assert!(
        long_vega > short_vega,
        "Long-dated vega {} should be > short-dated {}",
        long_vega,
        short_vega
    );
}
