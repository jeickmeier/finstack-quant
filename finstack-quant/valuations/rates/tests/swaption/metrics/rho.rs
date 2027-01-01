//! Per-curve discount PV01 tests (legacy `Rho` alias retired per Rec 07 cl. 9).

use crate::swaption::common::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_discount_pv01_is_finite_across_moneyness() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let pv01_payer = payer
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["pv01::USD_OIS"];

    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, 0.05);
    let pv01_receiver = receiver
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["pv01::USD_OIS"];

    assert!(
        pv01_payer.is_finite() && pv01_receiver.is_finite(),
        "Discount PV01s should be finite"
    );
}

#[test]
fn test_discount_pv01_magnitude_scales_with_tenor() {
    let as_of = time::macros::date!(2024 - 01 - 01);
    let expiry = time::macros::date!(2025 - 01 - 01);
    let swap_start = expiry;
    let market = create_flat_market(as_of, 0.05, 0.30);

    let swap_end_short = time::macros::date!(2027 - 01 - 01);
    let swaption_short = create_standard_payer_swaption(expiry, swap_start, swap_end_short, 0.05);

    let swap_end_long = time::macros::date!(2035 - 01 - 01);
    let swaption_long = create_standard_payer_swaption(expiry, swap_start, swap_end_long, 0.05);

    let pv01_short = swaption_short
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["pv01::USD_OIS"];

    let pv01_long = swaption_long
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["pv01::USD_OIS"];

    assert!(
        pv01_long.abs() > pv01_short.abs(),
        "Longer tenor should have higher discount PV01 magnitude"
    );
}

/// Discount-only PV01 in USD/bp, QuantLib 1.43 BlackSwaptionEngine, 2026-12-16.
#[test]
fn test_pv01_discount_row_matches_discount_only_not_dual_curve() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    let pv01_discount_only = -8.775_842_270_923;
    let pv01_dual_curve = 246.076_801_718_029_f64;
    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    assert!(!result.get_measures().contains_key("rho"));
    let pv01_metric = result.get_measures()["pv01::USD_OIS"];
    assert_reasonable(
        pv01_metric.abs(),
        1.0,
        500.0,
        "Discount-only PV01 magnitude",
    );

    let tol = 1e-3_f64;
    assert!(
        (pv01_metric - pv01_discount_only).abs() < tol,
        "Discount PV01 ({pv01_metric:.6}) must match discount-only central-difference \
         ({pv01_discount_only:.6}); difference {:.6} exceeds tolerance {tol}",
        (pv01_metric - pv01_discount_only).abs()
    );
    assert!((pv01_metric - pv01_dual_curve).abs() > 0.5 * pv01_dual_curve.abs());
}
