//! Swaption vega against independent Black-76 values.

use crate::swaption::common::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_vega_quantlib() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Analytical vega
    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let vega_analytical = *result.get_measures().get("vega").unwrap();

    assert!(vega_analytical.is_finite(), "Vega should be finite");
    assert!(vega_analytical > 0.0, "Long option vega should be positive");

    // QuantLib 1.43 BlackSwaptionEngine, 2026-12-16, USD per
    // volatility point at 30% and offline central 29%/31% estimate.
    assert_approx_eq(
        vega_analytical,
        826.363_231_914_961_8,
        1e-10,
        "QuantLib vega",
    );
    assert_approx_eq(
        vega_analytical,
        826.356_118_743_319,
        0.001,
        "Vega finite difference",
    );
}

#[test]
fn test_atm_vega_highest() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    let atm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03);
    let otm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.08);

    let vega_atm = atm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    let vega_itm = itm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    let vega_otm = otm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    // QuantLib BlackCalculator, USD per point at 30% volatility.
    assert!((vega_atm - 826.363_231_914_961).abs() < 1e-6);
    assert!((vega_itm - 129.473_735_421_113_84).abs() < 1e-6);
    assert!((vega_otm - 353.678_986_724_306_07).abs() < 1e-6);
}

#[test]
fn test_vega_increases_with_time() {
    let as_of = time::macros::date!(2024 - 01 - 01);
    let swap_start = time::macros::date!(2027 - 01 - 01);
    let swap_end = time::macros::date!(2032 - 01 - 01);
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Short expiry
    let expiry_short = time::macros::date!(2024 - 06 - 01);
    let swaption_short = create_standard_payer_swaption(expiry_short, swap_start, swap_end, 0.05);

    // Long expiry
    let expiry_long = time::macros::date!(2026 - 01 - 01);
    let swaption_long = create_standard_payer_swaption(expiry_long, swap_start, swap_end, 0.05);

    let vega_short = swaption_short
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    let vega_long = swaption_long
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    // Longer expiry generally has higher vega (more uncertainty)
    assert!(
        vega_long > vega_short,
        "Longer expiry should have higher vega"
    );
}

#[test]
fn test_vega_scales_with_notional() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    let mut swaption1 = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption1.notional = finstack_quant_core::money::Money::new(
        1_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    let mut swaption5 = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption5.notional = finstack_quant_core::money::Money::new(
        5_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    let vega1 = swaption1
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    let vega5 = swaption5
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    // Vega should scale linearly with notional
    // QuantLib BlackCalculator vega at 30%, USD per volatility point.
    assert_approx_eq(vega1, 826.363_231_914_961, 1e-8, "USD 1m payer vega");
    assert_approx_eq(vega5, 4_131.816_159_574_805, 1e-8, "USD 5m payer vega");
}
