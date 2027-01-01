//! IR Future convexity adjustment tests.

use super::utils::*;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_rates::ir_future::FutureContractSpecs;

#[test]
fn test_strict_convexity_error() {
    let (as_of, start, end) = near_term_dates();
    let market = build_standard_market(as_of, 0.05);

    // Create future with explicit None convexity (overriding default 0.0 from utils)
    let mut future =
        create_custom_future("STRICT_TEST", 1.0, start, start, end, 97.50, Position::Long);
    future.contract_specs.convexity_adjustment = None;
    future.vol_surface_id = None;

    let result = future.value(&market, as_of);

    // Should fail because strict mode requires explicit adjustment or HW parameters
    assert!(result.is_err());
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("convexity_adjustment")
    );
}

#[test]
fn test_automatic_convexity_far_forward_error() {
    let (as_of, start, end) = far_forward_dates();
    let market = build_standard_market(as_of, 0.05);

    let mut future = create_custom_future("FAR", 1.0, start, start, end, 97.50, Position::Long);
    future.contract_specs.convexity_adjustment = None;

    let result = future.value(&market, as_of);

    // Should fail in strict mode
    assert!(result.is_err());
}

#[test]
fn test_explicit_convexity_adjustment() {
    let (as_of, start, end) = standard_dates();
    let market = build_standard_market(as_of, 0.05);

    let specs_with_ca = FutureContractSpecs {
        face_value: 1_000_000.0,
        tick_size: 0.0025,
        delivery_months: 3,
        convexity_adjustment: Some(0.0005), // 5 bp adjustment
    };

    let mut future = create_standard_future(start, end);

    future.contract_specs = specs_with_ca;

    let pv = future.value(&market, as_of).unwrap();
    assert!(pv.amount().is_finite());
}

#[test]
fn test_convexity_impact() {
    let (as_of, start, end) = far_forward_dates();
    let market = build_standard_market(as_of, 0.05);

    // Case 1: Explicit Zero
    let specs_zero_ca = FutureContractSpecs {
        face_value: 1_000_000.0,
        tick_size: 0.0025,
        delivery_months: 3,
        convexity_adjustment: Some(0.0),
    };
    let mut with_zero_ca = create_standard_future(start, end);
    with_zero_ca.contract_specs = specs_zero_ca;
    let pv_zero_ca = with_zero_ca.value(&market, as_of).unwrap().amount();

    // Case 2: Explicit Positive Adjustment
    let specs_pos_ca = FutureContractSpecs {
        face_value: 1_000_000.0,
        tick_size: 0.0025,
        delivery_months: 3,
        convexity_adjustment: Some(0.0050), // 50bps
    };
    let mut with_pos_ca = create_standard_future(start, end);
    with_pos_ca.contract_specs = specs_pos_ca;
    let pv_pos_ca = with_pos_ca.value(&market, as_of).unwrap().amount();

    // PV should be lower with positive convexity adjustment (Long Future: PV ~ Rate_implied - (Rate_fwd + Conv))
    // If Conv is positive, AdjustedRate is higher, so (Implied - Adjusted) is smaller.
    assert!(pv_pos_ca < pv_zero_ca);
}

#[test]
fn test_convexity_adjustment_sign() {
    let (as_of, start, end) = far_forward_dates();
    let market = build_standard_market(as_of, 0.05);

    // Positive convexity adjustment (typical for futures)
    let positive_ca = FutureContractSpecs {
        face_value: 1_000_000.0,
        tick_size: 0.0025,
        delivery_months: 3,
        convexity_adjustment: Some(0.0010),
    };

    // Negative convexity adjustment (unusual, but test it)
    let negative_ca = FutureContractSpecs {
        face_value: 1_000_000.0,
        tick_size: 0.0025,
        delivery_months: 3,
        convexity_adjustment: Some(-0.0010),
    };

    let mut fut_pos = create_standard_future(start, end);

    fut_pos.contract_specs = positive_ca;
    let mut fut_neg = create_standard_future(start, end);
    fut_neg.contract_specs = negative_ca;

    let pv_pos = fut_pos.value(&market, as_of).unwrap().amount();
    let pv_neg = fut_neg.value(&market, as_of).unwrap().amount();

    // Different convexity adjustments should produce different valuations
    assert_ne!(
        pv_pos, pv_neg,
        "Convexity adjustments should impact valuation"
    );
}

#[test]
fn test_large_convexity_adjustment() {
    let (as_of, start, end) = standard_dates();
    let market = build_standard_market(as_of, 0.05);

    let large_ca = FutureContractSpecs {
        face_value: 1_000_000.0,
        tick_size: 0.0025,
        delivery_months: 3,
        convexity_adjustment: Some(0.02), // 200 bp - unrealistically large
    };

    let mut future = create_standard_future(start, end);

    future.contract_specs = large_ca;

    let pv = future.value(&market, as_of).unwrap();

    // Should still produce valid result even with extreme convexity adjustment
    // 200bp on $1M ≈ $5k impact; $100k allows for numerical edge cases in this test
    assert!(pv.amount().is_finite());
    assert!(
        pv.amount().abs() < 100_000.0,
        "Large convexity PV should still be bounded, got {}",
        pv.amount()
    );
}

#[test]
fn test_hw_term_convexity_adjustment() {
    // Use far forward dates where convexity adjustment is more material
    let (as_of, start, end) = far_forward_dates();

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let mut future = create_custom_future(
        "HW_CONVEX",
        1.0,
        start,
        start,
        end,
        95.0, // 5% implied rate
        Position::Long,
    );
    future.contract_specs.convexity_adjustment = None;
    future
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    future.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);

    let pv = future.value(&market, as_of).unwrap();
    assert!(pv.amount().is_finite());

    let mut future_zero_ca =
        create_custom_future("ZERO_CA", 1.0, start, start, end, 95.0, Position::Long);
    future_zero_ca.contract_specs.convexity_adjustment = Some(0.0);
    let pv_zero_ca = future_zero_ca.value(&market, as_of).unwrap().amount();

    assert!(pv.amount() < pv_zero_ca);
}

#[test]
fn test_hw_term_convexity_increases_with_maturity() {
    let as_of = time::macros::date!(2024 - 01 - 01);

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let near_start = time::macros::date!(2024 - 07 - 01);
    let near_end = time::macros::date!(2024 - 10 - 01);
    let mut near_future = create_custom_future(
        "NEAR",
        1.0,
        near_start,
        near_start,
        near_end,
        95.0,
        Position::Long,
    );
    near_future.contract_specs.convexity_adjustment = None;
    near_future
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    near_future
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);

    let far_start = time::macros::date!(2027 - 01 - 01);
    let far_end = time::macros::date!(2027 - 04 - 01);
    let mut far_future = create_custom_future(
        "FAR",
        1.0,
        far_start,
        far_start,
        far_end,
        95.0,
        Position::Long,
    );
    far_future.contract_specs.convexity_adjustment = None;
    far_future
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    far_future
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);

    let pv_near = near_future.value(&market, as_of).unwrap().amount();
    let pv_far = far_future.value(&market, as_of).unwrap().amount();

    let mut near_zero = create_custom_future(
        "NEAR_Z",
        1.0,
        near_start,
        near_start,
        near_end,
        95.0,
        Position::Long,
    );
    near_zero.contract_specs.convexity_adjustment = Some(0.0);

    let mut far_zero = create_custom_future(
        "FAR_Z",
        1.0,
        far_start,
        far_start,
        far_end,
        95.0,
        Position::Long,
    );
    far_zero.contract_specs.convexity_adjustment = Some(0.0);

    let pv_near_zero = near_zero.value(&market, as_of).unwrap().amount();
    let pv_far_zero = far_zero.value(&market, as_of).unwrap().amount();

    // USD 2,500 per price point on a 95.00 entry. Independent offline
    // ACT/360 term-forward and exact Ho-Lee (kappa=0, sigma=0.01, ACT/365F)
    // references for days 182–274 and 1096–1186.
    assert!(
        (pv_near_zero - (-80.202_349_658_475_48)).abs() < 1e-8,
        "{pv_near_zero}"
    );
    assert!(
        (pv_far_zero - (-78.451_540_634_376_03)).abs() < 1e-8,
        "{pv_far_zero}"
    );
    assert!(
        (pv_near - (-86.445_978_534_115_4)).abs() < 1e-8,
        "{pv_near}"
    );
    assert!(
        (pv_far - (-209.506_039_189_122_36)).abs() < 1e-8,
        "{pv_far}"
    );
}

#[test]
fn test_hw_term_convexity_increases_with_vol() {
    let (as_of, start, end) = far_forward_dates();

    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let mut future = create_custom_future("VOL_TEST", 1.0, start, start, end, 95.0, Position::Long);
    future.contract_specs.convexity_adjustment = None;
    future
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);

    future.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.005);
    let pv_low_vol = future.value(&market, as_of).unwrap().amount();

    future.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.015);
    let pv_high_vol = future.value(&market, as_of).unwrap().amount();

    assert!(
        pv_high_vol < pv_low_vol,
        "Higher vol should produce lower PV due to larger convexity adjustment: {} vs {}",
        pv_high_vol,
        pv_low_vol
    );

    let mut future_zero =
        create_custom_future("ZERO", 1.0, start, start, end, 95.0, Position::Long);
    future_zero.contract_specs.convexity_adjustment = Some(0.0);
    let pv_zero = future_zero.value(&market, as_of).unwrap().amount();

    // Same contract economics, days 731–821, Ho-Lee kappa=0 at 0, 50 and 150 bp.
    assert!(
        (pv_zero - (-78.451_540_634_376_03)).abs() < 1e-8,
        "{pv_zero}"
    );
    assert!(
        (pv_low_vol - (-94.052_155_286_590_28)).abs() < 1e-8,
        "{pv_low_vol}"
    );
    assert!(
        (pv_high_vol - (-218.865_725_626_713_47)).abs() < 1e-8,
        "{pv_high_vol}"
    );
}
