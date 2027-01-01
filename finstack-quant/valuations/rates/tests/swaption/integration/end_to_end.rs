//! End-to-end workflow tests

use crate::swaption::common::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_complete_pricing_workflow() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    // 1. Basic pricing
    let pv = swaption.value(&market, as_of).unwrap();
    assert!(pv.amount() > 0.0, "Step 1: Basic pricing");

    // 2. Pricing with single metric
    let result_delta = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    assert!(
        result_delta.get_measures().contains_key("delta"),
        "Step 2: Delta metric"
    );

    // 3. Pricing with all registered metrics (Rho -> Pv01, ImpliedVol metric retired per Rec 07)
    let all_metrics = vec![
        MetricId::Delta,
        MetricId::Gamma,
        MetricId::Vega,
        MetricId::Pv01,
        MetricId::Theta,
        MetricId::Dv01,
    ];
    let result_all = swaption
        .price_with_metrics(
            &market,
            as_of,
            &all_metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    // Standalone implied_vol recovers 25% from the independent QuantLib USD premium.
    let controls =
        finstack_quant_models::closed_form::IvControls::new(5.0, 1e-12, 200, 1e-6, 1e-10)
            .expect("controls");
    let iv = swaption
        .implied_vol(
            &market,
            as_of,
            finstack_quant_core::money::Money::new(
                23_873.236_234_705_15,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("premium"),
            &controls,
        )
        .expect("standalone implied_vol");
    assert!((iv - 0.25).abs() < 1e-6);
    assert!(result_all.get_measures().contains_key("pv01::USD_OIS"));
    assert!(result_all.get_measures().contains_key("theta_period_days"));

    // 4. Validate all metrics are finite
    for (name, value) in result_all.get_measures() {
        assert!(value.is_finite(), "Metric {} should be finite", name);
    }
}

#[test]
fn test_portfolio_of_swaptions() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Create a portfolio of swaptions
    let swaptions = [
        create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03),
        create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05),
        create_standard_payer_swaption(expiry, swap_start, swap_end, 0.07),
        create_standard_receiver_swaption(expiry, swap_start, swap_end, 0.05),
    ];

    // QuantLib 1.43 BlackCalculator by trade. USD PV, USD/unit rate and
    // USD/vol point at 30% vol. Retain 0.1% cross-engine tolerance.
    let rows = [
        (89_259.587_759_526, 4_036_221.011_694_067, 129.473_735_421),
        (28_009.071_771_002, 2_465_161.598_000_76, 826.363_231_915),
        (5_826.229_467_123, 784_907.549_898_646, 577.334_982_783),
        (22_352.803_973_149, -1_679_541.218_723_903, 826.363_231_915),
    ];
    assert_eq!(swaptions.len(), rows.len());
    for (swaption, (pv, delta, vega)) in swaptions.iter().zip(rows) {
        let result = swaption
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta, MetricId::Vega],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        assert_approx_eq(result.value.amount(), pv, 1e-3, "PV");
        assert_approx_eq(result.get_measures()["delta"], delta, 1e-3, "delta");
        assert_approx_eq(result.get_measures()["vega"], vega, 1e-3, "vega");
    }
}

#[test]
fn test_swaption_lifecycle() {
    let as_of = time::macros::date!(2024 - 01 - 01);
    let expiry = time::macros::date!(2025 - 01 - 01);
    let swap_start = expiry;
    let swap_end = time::macros::date!(2030 - 01 - 01);

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Price at different points in lifecycle
    let dates = vec![
        as_of,                                                 // T-1Y
        as_of.checked_add(time::Duration::days(180)).unwrap(), // T-6M
        as_of.checked_add(time::Duration::days(330)).unwrap(), // T-1M
    ];

    for date in dates {
        if date < expiry {
            let pv = swaption.value(&market, date).unwrap().amount();

            // Value should generally decrease as expiry approaches (time decay)
            // Though this depends on market movements
            assert!(
                pv > 0.0 && pv.is_finite(),
                "PV at {:?} should be positive",
                date
            );
        }
    }
}

#[test]
fn test_market_scenario_stress() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);

    // Test different market scenarios
    let scenarios = vec![
        ("Mid rate, mid vol", 0.05, 0.30),
        ("High rate, high vol", 0.10, 0.60),
        ("Low vol", 0.05, 0.15),
    ];

    for (name, rate, vol) in scenarios {
        let market = create_flat_market(as_of, rate, vol);
        let pv = swaption.value(&market, as_of).unwrap().amount();

        assert!(
            pv > 0.0 && pv.is_finite(),
            "Scenario '{}' should produce valid PV",
            name
        );
    }
}
