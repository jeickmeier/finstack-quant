//! Core pricing functionality tests for CDS Tranche.
//!
//! Tests cover:
//! - Basic tranche pricing (PV calculation)
//! - Different tranche types (equity, mezzanine, senior)
//! - Buy vs sell protection
//! - Notional scaling
//! - Maturity edge cases
//!
//! Note: Internal implementation details like payment schedules, premium/protection
//! leg decomposition, and accrual-on-default mechanics are tested indirectly
//! through these end-to-end pricing tests and through public metric APIs.

use super::helpers::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranchePricer;

// ==================== Basic Pricing Tests ====================

#[test]
fn test_tranche_pricing_returns_valid_pv() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(result.is_ok(), "Pricing should succeed");
    let pv = result.unwrap();
    assert_eq!(pv.currency(), Currency::USD);
    assert!(pv.amount().is_finite(), "PV should be finite");
}

#[test]
fn direct_pricer_rejects_mutated_invalid_tranche() {
    let pricer = CdsTranchePricer::new();
    let mut tranche = mezzanine_tranche();
    tranche.detach_pct = tranche.attach_pct;

    let error = pricer
        .price_tranche(&tranche, &standard_market_context(), base_date())
        .expect_err("zero-width tranche must fail before pricing");
    assert!(
        error
            .to_string()
            .contains("attachment must be strictly below detachment")
    );
}

#[test]
fn test_equity_tranche_pricing() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let tranche = equity_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(result.is_ok());
    let pv = result.unwrap();
    assert!(pv.amount().is_finite());
}

#[test]
fn test_senior_tranche_pricing() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let tranche = senior_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(result.is_ok());
    let pv = result.unwrap();
    assert!(pv.amount().is_finite());
}

// ==================== Buy vs Sell Protection Tests ====================

#[test]
fn test_buy_sell_protection_symmetry() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let market = standard_market_context();
    let as_of = base_date();

    let sell_tranche = custom_tranche(3.0, 7.0, 500.0, PayReceive::Receive);
    let buy_tranche = custom_tranche(3.0, 7.0, 500.0, PayReceive::Pay);

    // Act
    let sell_pv = pricer
        .price_tranche(&sell_tranche, &market, as_of)
        .unwrap()
        .amount();
    let buy_pv = pricer
        .price_tranche(&buy_tranche, &market, as_of)
        .unwrap()
        .amount();

    // Assert
    relative_eq(
        buy_pv,
        -sell_pv,
        0.001,
        "Buy and sell protection should have opposite sign PVs",
    );
}

#[test]
fn test_sell_protection_pv_components() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let tranche = custom_tranche(3.0, 7.0, 500.0, PayReceive::Receive);
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let pv = pricer
        .price_tranche(&tranche, &market, as_of)
        .unwrap()
        .amount();

    // Assert: For sell protection with positive coupon, should receive premium
    // Net PV can be positive or negative depending on spread levels
    assert!(pv.is_finite(), "PV should be finite");
}

// ==================== Maturity Edge Cases ====================

#[test]
fn test_at_maturity_pricing() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let tranche = mezzanine_tranche();
    let market = standard_market_context();

    // Set as_of to maturity date
    let as_of = tranche.maturity;

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // The final 12-day contractual stub remains payable on maturity.
    assert!(result.is_ok());
    let pv = result.unwrap();
    approx_eq(
        pv.amount(),
        16_666.666_666_666_668,
        1e-6,
        "At maturity retain the unsettled final premium",
    );
}

#[test]
fn test_missing_credit_index_errors_for_price_tranche() {
    let pricer = CdsTranchePricer::new();
    let tranche = mezzanine_tranche();
    let market = MarketContext::new()
        .insert(standard_discount_curve())
        .expect("insert market curve");
    let as_of = base_date();

    let err = pricer
        .price_tranche(&tranche, &market, as_of)
        .expect_err("missing credit index should be rejected");
    assert_eq!(err.kind(), finstack_quant_core::ErrorKind::NotFound);
    let err_text = err.to_string();
    assert!(err_text.contains("CDX.NA.IG.42"));
    assert!(err_text.contains(&tranche.id.to_string()));
}

#[test]
fn test_fully_wiped_tranche_prices_to_zero() {
    let pricer = CdsTranchePricer::new();
    let mut tranche = custom_tranche(3.0, 7.0, 500.0, PayReceive::Receive);
    tranche.credit_events = vec![
        finstack_quant_valuations_credit::cds_tranche::TrancheCreditEvent {
            date: time::macros::date!(2000 - 01 - 01),
            exited_issuers: vec![],
            loss: 0.07,
            recovered: 0.0,
        },
    ];

    let pv = pricer
        .price_tranche(&tranche, &standard_market_context(), base_date())
        .expect("fully wiped tranche should price")
        .amount();

    approx_eq(pv, 0.0, 1e-12, "fully wiped tranche should have zero PV");
}

#[test]
fn test_same_day_upfront_has_opposite_sign_for_buy_and_sell() {
    let pricer = CdsTranchePricer::new();
    let market = standard_market_context();
    let as_of = base_date();
    let upfront = Money::new(150_000.0, Currency::USD).expect("valid money fixture");

    let sell_base = custom_tranche(3.0, 7.0, 500.0, PayReceive::Receive);
    let buy_base = custom_tranche(3.0, 7.0, 500.0, PayReceive::Pay);
    let mut sell = custom_tranche(3.0, 7.0, 500.0, PayReceive::Receive);
    let mut buy = custom_tranche(3.0, 7.0, 500.0, PayReceive::Pay);
    sell.upfront = Some((as_of, upfront));
    buy.upfront = Some((as_of, upfront));

    let sell_base_pv = pricer
        .price_tranche(&sell_base, &market, as_of)
        .expect("sell tranche base PV")
        .amount();
    let buy_base_pv = pricer
        .price_tranche(&buy_base, &market, as_of)
        .expect("buy tranche base PV")
        .amount();
    let sell_pv = pricer
        .price_tranche(&sell, &market, as_of)
        .expect("sell tranche PV")
        .amount();
    let buy_pv = pricer
        .price_tranche(&buy, &market, as_of)
        .expect("buy tranche PV")
        .amount();

    approx_eq(
        sell_pv - sell_base_pv,
        upfront.amount(),
        1e-6,
        "same-day upfront should add directly to sell-protection PV",
    );
    approx_eq(
        buy_pv - buy_base_pv,
        -upfront.amount(),
        1e-6,
        "same-day upfront should subtract directly from buy-protection PV",
    );
}

#[test]
fn test_after_maturity_pricing_returns_zero() {
    let pricer = CdsTranchePricer::new();
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = tranche.maturity + time::Duration::days(1);

    let pv = pricer
        .price_tranche(&tranche, &market, as_of)
        .expect("post-maturity pricing should succeed")
        .amount();

    approx_eq(pv, 0.0, 1e-12, "post-maturity tranche should have zero PV");
}

// ==================== Notional Scaling Tests ====================

#[test]
fn test_pv_scales_with_notional() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let market = standard_market_context();
    let as_of = base_date();

    let mut tranche_10mm = mezzanine_tranche();
    tranche_10mm.notional = finstack_quant_core::money::Money::new(10_000_000.0, Currency::USD)
        .expect("valid money fixture");

    let mut tranche_20mm = mezzanine_tranche();
    tranche_20mm.notional = finstack_quant_core::money::Money::new(20_000_000.0, Currency::USD)
        .expect("valid money fixture");

    // Act
    let pv_10 = pricer
        .price_tranche(&tranche_10mm, &market, as_of)
        .unwrap()
        .amount();
    let pv_20 = pricer
        .price_tranche(&tranche_20mm, &market, as_of)
        .unwrap()
        .amount();

    // Assert
    // Independent 125-name conditional binomial, 256-point Gauss-Legendre integration.
    approx_eq(pv_10, -498_922.705_947_82, 0.01, "USD 10m pv");
    approx_eq(pv_20, -997_845.411_895_64, 0.01, "USD 20m pv");
}
