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

    println!("\n=== Manual Verification ===");
    println!("Bond: 5% coupon, priced at 5% market rate");
    println!("As of: {:?}", as_of);
    println!("Standard coupon: 6%");
    println!("Conversion Factor: {:.4}", cf);
    println!("Model Futures Price: {:.4}", model_price);

    // Bond should price at par (clean price ~100) when coupon = market rate
    // With CF < 1.0 (since coupon < standard), futures price should be > 100
    // Model_Price = Clean_Price_Percent / CF = 100 / CF
    let expected_approx = 100.0 / cf;
    println!("Expected (100/CF): {:.4}", expected_approx);

    assert!(
        (model_price - expected_approx).abs() < 5.0,
        "Model price should be approximately 100/CF"
    );
}

/// Item 9 regression: the model futures price must be the **carry-adjusted
/// forward** CTD clean price divided by CF — not the spot `clean / CF`
/// proxy, which omits cost-of-carry to delivery and biases the futures NPV.
///
/// The test reconstructs the carry-adjusted forward independently and
/// asserts the pricer matches it, and that it differs from the old
/// spot-clean proxy by the carry over the delivery horizon.
#[test]
fn model_price_is_carry_adjusted_forward() {
    use finstack_quant_cashflows::accrual::accrued_interest_amount;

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

    // --- Independent carry-adjusted forward reconstruction ---
    let disc = market
        .get_discount(&bond.discount_curve_id)
        .expect("discount curve");
    let spot_dirty = bond.value(&market, as_of).expect("ctd PV").amount();
    let flows = bond
        .pricing_dated_cashflows(&market, as_of)
        .expect("ctd flows");
    let mut pv_interim = 0.0;
    for (date, amount) in &flows {
        if *date > as_of && *date <= delivery_date {
            pv_interim +=
                amount.amount() * disc.df_between_dates(as_of, *date).expect("interim df");
        }
    }
    let df_delivery = disc
        .df_between_dates(as_of, delivery_date)
        .expect("delivery df");
    let forward_dirty = (spot_dirty - pv_interim) / df_delivery;
    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("schedule");
    let accrued_delivery =
        accrued_interest_amount(&schedule, delivery_date, &bond.accrual_config())
            .expect("accrued at delivery")
            .amount();
    let forward_clean_pct = (forward_dirty - accrued_delivery) / bond.notional.amount() * 100.0;
    let expected = forward_clean_pct / cf;

    assert!(
        (model_price - expected).abs() < 1e-9,
        "model price must equal the carry-adjusted forward CTD clean / CF: \
         model={model_price}, expected={expected}"
    );

    // The carry-adjusted forward must differ from the old spot-clean proxy:
    // discounting the dirty PV to a clean spot price and dividing by CF.
    let spot_accrued = accrued_interest_amount(&schedule, as_of, &bond.accrual_config())
        .expect("accrued today")
        .amount();
    let spot_clean_pct = (spot_dirty - spot_accrued) / bond.notional.amount() * 100.0;
    let old_proxy = spot_clean_pct / cf;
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
    let mut future =
        create_test_bond_future(1_000_000.0, 120.0, Position::Long, date!(2025 - 03 - 20));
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
                .knots(vec![(0.0, 1.0), (1.0, (-0.02_f64).exp())])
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
    let implied_model = future.terms.entry_price
        + npv.amount() / (future.terms.contracts * future.terms.multiplier);

    assert!((model - implied_model).abs() < 1e-10);
    assert!(
        (model - fallback).abs() > 1e-6,
        "special repo must affect carry"
    );
}

#[test]
fn test_npv_manual_calculation() {
    // Manual verification test with explicit values
    // This test verifies the NPV formula step-by-step

    let entry_price = 125.00; // Round number for easier calculation
    let notional = 1_000_000.0; // 10 contracts
    let expiry = date!(2025 - 03 - 20);

    let future = create_test_bond_future(notional, entry_price, Position::Long, expiry);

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

    println!("\n=== NPV Manual Verification ===");
    println!("Entry Price: {:.4}", entry_price);
    println!("Model Price: {:.4}", model_price);
    println!("Price Differential: {:.4}", model_price - entry_price);
    println!("Conversion Factor: {:.4}", cf);
    println!("Notional: ${:.0}", notional);

    // Manual model-to-contract value (undiscounted futures convention).
    let price_diff = model_price - entry_price;
    let manual_npv = price_diff * (notional / 100.0) * 1.0; // 1.0 for Long

    println!("Manual NPV: ${:.2}", manual_npv);
    println!("Calculated NPV: ${:.2}", npv.amount());

    // Verify match (within $100 tolerance for floating point)
    assert!(
        (npv.amount() - manual_npv).abs() < 100.0,
        "NPV should match manual calculation. Calculated: {:.2}, Manual: {:.2}",
        npv.amount(),
        manual_npv
    );

    println!("NPV formula verification successful!");
}
