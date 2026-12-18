//! Carry calculations requiring the private fair-price kernels.

use super::*;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Position;
use time::macros::date;

#[path = "../../../tests/bond_future/fixtures.rs"]
mod fixtures;
use fixtures::{
    cme_specs, create_test_bond, create_test_bond_future, create_test_market, npv_with_ctd,
};

// ========== Model Futures Price Tests ==========

#[test]
fn test_model_futures_price_par_bond() {
    // For a par bond (coupon = market rate), clean price should be ~100
    // Model futures price should be close to 100 / CF
    let bond = create_test_bond(
        100_000.0,
        0.06,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06);
    let as_of = date!(2025 - 01 - 15);

    // Calculate CF (should be ~1.0 for par bond)
    let cf = BondFuturePricer::calculate_conversion_factor(&bond, &cme_specs(10.0), as_of)
        .expect("Failed to calculate conversion factor for par bond");

    // Calculate model futures price
    let model_price = BondFuturePricer::fair_price(
        &bond,
        cf,
        &market,
        as_of,
        as_of + time::Duration::days(90),
        &bond.discount_curve_id,
    )
    .expect("Failed to calculate model futures price for par bond");

    // For a par bond with CF ~1.0, model price should be close to 100
    println!("CF: {}, Model Price: {}", cf, model_price);
    assert!(
        (model_price - 100.0).abs() < 5.0,
        "Par bond model price should be near 100, got {}",
        model_price
    );
}

#[test]
fn test_model_futures_price_discount_bond() {
    // Discount bond: coupon < market rate, clean price < 100
    let bond = create_test_bond(
        100_000.0,
        0.04,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06); // Higher market rate than coupon
    let as_of = date!(2025 - 01 - 15);

    let cf = BondFuturePricer::calculate_conversion_factor(&bond, &cme_specs(10.0), as_of)
        .expect("Failed to calculate conversion factor for discount bond");

    let model_price = BondFuturePricer::fair_price(
        &bond,
        cf,
        &market,
        as_of,
        as_of + time::Duration::days(90),
        &bond.discount_curve_id,
    )
    .expect("Failed to calculate model futures price for discount bond");

    // Model price should be positive and reasonable
    println!("Discount bond - CF: {}, Model Price: {}", cf, model_price);
    assert!(model_price > 0.0, "Model price should be positive");
    assert!(model_price < 150.0, "Model price should be reasonable");
}

#[test]
fn test_model_futures_price_premium_bond() {
    // Premium bond: coupon > market rate, clean price > 100
    let bond = create_test_bond(
        100_000.0,
        0.08,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06); // Lower market rate than coupon
    let as_of = date!(2025 - 01 - 15);

    let cf = BondFuturePricer::calculate_conversion_factor(&bond, &cme_specs(10.0), as_of)
        .expect("Failed to calculate conversion factor for premium bond");

    let model_price = BondFuturePricer::fair_price(
        &bond,
        cf,
        &market,
        as_of,
        as_of + time::Duration::days(90),
        &bond.discount_curve_id,
    )
    .expect("Failed to calculate model futures price for premium bond");

    // Model price should be above 100 for premium bond
    println!("Premium bond - CF: {}, Model Price: {}", cf, model_price);
    assert!(
        model_price > 95.0,
        "Premium bond model price should be reasonably high"
    );
    assert!(model_price < 150.0, "Model price should be reasonable");
}

#[test]
fn test_model_futures_price_manual_verification() {
    // Manual verification test with known values
    let bond = create_test_bond(
        100_000.0,
        0.05,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.05);
    let as_of = date!(2025 - 01 - 15);

    let cf = BondFuturePricer::calculate_conversion_factor(&bond, &cme_specs(10.0), as_of)
        .expect("Failed to calculate conversion factor for manual verification");
    let model_price = BondFuturePricer::fair_price(
        &bond,
        cf,
        &market,
        as_of,
        as_of + time::Duration::days(90),
        &bond.discount_curve_id,
    )
    .expect("Failed to calculate model futures price for manual verification");

    // CME IR232 10Y contract, five whole years remaining, rounded to
    // four decimals.
    assert_eq!(cf, 0.9573);
    // Independent CTD worksheet in points per 100, exact rational arithmetic
    // outside this test with QuantLib 1.43 US banking dates.
    // Curve: knots 1, 1.025^-2, 1.025^-10 and 1.025^-20 at 0, 1, 5 and 10
    // years, linear in the discount factor, time = days / 365.
    // Bond: 5% semiannual 30/360 on the unadjusted 15 January / 15 July
    // dates, so every coupon is 2.5 (180/360) and the last flow is 102.5.
    // Payments are Modified Following: 2025-07-15, 2026-01-15, 2026-07-15,
    // 2027-01-15, 2027-07-15, 2028-01-18, 2028-07-17, 2029-01-16,
    // 2029-07-16 and 2030-01-15. The coupon dated the valuation date is
    // already paid.
    //   spot dirty             = sum(flow x DF)       = 100.045728563906883
    //   DF(2025-04-15, 90 days)                       = 0.988118618239306349
    //   forward dirty          = spot dirty / DF      = 101.248703057710654
    //   accrued at delivery    = 5 x 90 / 360         = 1.25
    //   forward clean                                 = 99.998703057710654
    //   model = forward clean / 0.9573                = 104.459106923337151
    // No coupon falls between valuation and delivery. The worksheet is
    // exact, so the 1e-9 point budget covers only f64 roundoff over ten
    // discounted flows, as in the sibling worksheets below.
    let expected = 104.459_106_923_337_15;
    assert!(
        (model_price - expected).abs() < 1e-9,
        "model={model_price}, expected={expected}"
    );
}

/// Independent CTD worksheet in points per 100. QuantLib 1.43 US banking
/// dates, 30/360 coupons and linear ACT/365F discount factors at 1, 5 and
/// 10 years. The July coupon belongs to the cash holder through delivery.
#[test]
fn model_price_is_carry_adjusted_forward() {
    // Discount/premium CTD over a steep curve so carry is material.
    let bond = create_test_bond(
        100_000.0,
        0.04,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06);
    let as_of = date!(2025 - 01 - 15);
    // Delivery roughly six months out — a sizeable carry horizon.
    let delivery_date = date!(2025 - 07 - 15);
    let cf = 0.8234_f64;

    let model_price = BondFuturePricer::fair_price(
        &bond,
        cf,
        &market,
        as_of,
        delivery_date,
        &bond.discount_curve_id,
    )
    .expect("carry-adjusted model price should compute");

    // Keep the 1e-9 point roundoff budget and reject the spot-only proxy.
    let expected = 111.977_798_558_677_97;
    assert!(
        (model_price - expected).abs() < 1e-9,
        "model={model_price}, expected={expected}"
    );
    let old_proxy = 111.150_033_274_362_03;
    assert!(
        (model_price - old_proxy).abs() > 1e-3,
        "carry adjustment must shift the model price away from the spot \
         clean/CF proxy (model={model_price}, old_proxy={old_proxy})"
    );
}

#[test]
fn future_model_price_and_npv_share_special_repo_curve() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 15);
    let mut future = create_test_bond_future(10.0, 120.0, Position::Long, date!(2025 - 03 - 20));
    future.repo_curve_id = Some(CurveId::new("USD-SPECIAL-REPO"));
    let bond = create_test_bond(
        100_000.0,
        0.05,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06)
        .insert(
            DiscountCurve::builder("USD-SPECIAL-REPO")
                .base_date(as_of)
                .knots(vec![(0.0, 1.0), (1.0, 0.980_198_673_306_755_3)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("repo curve"),
        )
        .expect("insert market curve");
    let cf = 0.8234;

    let model = BondFuturePricer::fair_price_for_future(&future, &bond, cf, &market, as_of)
        .expect("future-aware model price");
    let fallback = BondFuturePricer::fair_price(
        &bond,
        cf,
        &market,
        as_of,
        future.delivery_start,
        &bond.discount_curve_id,
    )
    .expect("discount-curve fallback");
    let npv = npv_with_ctd(&future, &bond, cf, &market, as_of).expect("npv");
    // Same worksheet, 5% CTD financed to March 21 at 2% continuous.
    // Ten contracts at USD 1,000 per point give a 1e-6 USD budget.
    assert!(
        (model - 115.650_454_960_861_03).abs() < 1e-10,
        "model={model}"
    );
    assert!(
        (npv.amount() + 43_495.450_391_389_735).abs() < 1e-6,
        "npv={npv:?}"
    );
    assert!(
        (model - fallback).abs() > 1e-6,
        "special repo must affect carry"
    );
}

#[test]
fn test_npv_matches_ten_contract_reference() {
    let entry_price = 125.00; // Round number for easier calculation
    let expiry = date!(2025 - 03 - 20);

    let future = create_test_bond_future(10.0, entry_price, Position::Long, expiry);

    // Create a par bond (coupon = market rate) for predictable model price
    let ctd_bond = create_test_bond(
        100_000.0,
        0.06,
        date!(2020 - 01 - 15),
        date!(2030 - 01 - 15),
    );
    let market = create_test_market(0.06);
    let as_of = date!(2025 - 01 - 15);

    // Calculate components
    let cf = BondFuturePricer::calculate_conversion_factor(&ctd_bond, &cme_specs(10.0), as_of)
        .expect("Failed to calculate conversion factor");

    // Use the contract's delivery date so the model price matches the one
    // the instrument NPV derives internally (it carries the CTD to delivery).
    let model_price = BondFuturePricer::fair_price(
        &ctd_bond,
        cf,
        &market,
        as_of,
        future.delivery_start,
        &ctd_bond.discount_curve_id,
    )
    .expect("Failed to calculate model price");

    let npv =
        npv_with_ctd(&future, &ctd_bond, cf, &market, as_of).expect("Failed to calculate NPV");

    // The independent CTD worksheet gives a unit conversion factor for
    // 6% coupons and the March 21 forward below. Long ten contracts at
    // 125 points each, undiscounted dollar mark:
    // (100.015596266166 - 125) x 10 x USD 1,000 per point.
    // The 1e-9 point budget on the model price scales by the same
    // USD 10,000 per point to a USD 1e-5 budget on the mark.
    assert_eq!(cf, 1.0);
    assert!(
        (model_price - 100.015_596_266_166_24).abs() < 1e-9,
        "model={model_price}"
    );
    assert!(
        (npv.amount() + 249_844.037_338_337_6).abs() < 1e-5,
        "npv={npv:?}"
    );
}
