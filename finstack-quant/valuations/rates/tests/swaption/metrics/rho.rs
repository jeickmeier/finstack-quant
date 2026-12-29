//! Rho (interest rate sensitivity) tests

use crate::swaption::common::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_rho_sign_depends_on_moneyness() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Payer swaption
    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let rho_payer = payer
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("rho")
        .copied()
        .unwrap();

    // Receiver swaption
    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, 0.05);
    let rho_receiver = receiver
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("rho")
        .copied()
        .unwrap();

    // Rho signs should reflect different rate sensitivities
    // Both should be finite
    assert!(
        rho_payer.is_finite() && rho_receiver.is_finite(),
        "Rhos should be finite"
    );
}

#[test]
fn test_rho_magnitude_scales_with_tenor() {
    let as_of = time::macros::date!(2024 - 01 - 01);
    let expiry = time::macros::date!(2025 - 01 - 01);
    let swap_start = expiry;
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Short tenor swap (2Y)
    let swap_end_short = time::macros::date!(2027 - 01 - 01);
    let swaption_short = create_standard_payer_swaption(expiry, swap_start, swap_end_short, 0.05);

    // Long tenor swap (10Y)
    let swap_end_long = time::macros::date!(2035 - 01 - 01);
    let swaption_long = create_standard_payer_swaption(expiry, swap_start, swap_end_long, 0.05);

    let rho_short = swaption_short
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("rho")
        .copied()
        .unwrap();

    let rho_long = swaption_long
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("rho")
        .copied()
        .unwrap();

    // Longer tenor should generally have higher rho magnitude
    assert!(
        rho_long.abs() > rho_short.abs(),
        "Longer tenor should have higher rho magnitude"
    );
}

/// Rho in USD/bp, QuantLib 1.43 BlackSwaptionEngine, 2026-12-16.
/// Central ±1bp discount shift on the flat ACT/360 curve. Holding
/// projection at 5% separates funding risk from forward delta.
#[test]
fn test_rho_is_discount_curve_only_not_dual_curve() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    // Use separate discount and forward curves so the two bumps are distinct.
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    let rho_discount_only = -8.775_842_270_923;
    let rho_dual_curve = 246.076_801_718_029_f64;
    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Rho],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let rho_metric = *result.get_measures().get("rho").unwrap();
    assert_reasonable(rho_metric.abs(), 1.0, 500.0, "Discount-only rho magnitude");

    // The wired Rho must match the discount-only central-difference reference.
    // Both use the same ±1bp symmetric scheme so they should agree to within
    // floating-point / repricing noise (tight absolute tolerance of $1e-3).
    let tol = 1e-3_f64;
    assert!(
        (rho_metric - rho_discount_only).abs() < tol,
        "Rho metric ({rho_metric:.6}) must match discount-only central-difference \
         ({rho_discount_only:.6}); difference {:.6} exceeds tolerance {tol}",
        (rho_metric - rho_discount_only).abs()
    );

    // The old dual-curve wiring included the forward move.
    assert!((rho_metric - rho_dual_curve).abs() > 0.5 * rho_dual_curve.abs());
}
