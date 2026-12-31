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
fn pricing_requires_the_exact_series_version_and_contractual_maturity() {
    let market = standard_market_context();
    let pricer = CdsTranchePricer::gaussian();
    for (series, version, maturity) in [
        (41, 1, STANDARD_MATURITY),
        (42, 2, STANDARD_MATURITY),
        (42, 1, time::macros::date!(2029 - 12 - 31)),
    ] {
        let mut trade = mezzanine_tranche();
        trade.series = series;
        trade.index_version = version;
        trade.maturity = maturity;
        let error = pricer
            .price_tranche(&trade, &market, base_date())
            .expect_err("a different contract cannot use this Gaussian source");
        assert!(
            error.to_string().to_lowercase().contains("correlation"),
            "{error}"
        );
    }
}

#[test]
fn pricing_rejects_future_or_cross_copula_correlation_sources() {
    let market = standard_market_context();
    let tranche = mezzanine_tranche();
    let student = finstack_quant_models::correlation::CopulaSpec::student_t(32.0)
        .expect("valid Student-t dependence law");
    for (pricer, as_of) in [
        (
            CdsTranchePricer::gaussian(),
            time::macros::date!(2024 - 12 - 31),
        ),
        (
            CdsTranchePricer::with_copula(student).expect("valid Student-t pricer"),
            base_date(),
        ),
    ] {
        let error = pricer
            .price_tranche(&tranche, &market, as_of)
            .expect_err("the Gaussian source is valid only from its own market origin");
        assert!(error.to_string().contains("dated binding"), "{error}");
    }
}

#[test]
fn test_tranche_pricing_returns_valid_pv() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
    let tranche = mezzanine_tranche();
    let market = standard_market_context();

    // Set as_of to maturity date
    let as_of = tranche.maturity;

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // The final 13-day contractual stub, including maturity, remains payable on maturity.
    assert!(result.is_ok());
    let pv = result.unwrap();
    approx_eq(
        pv.amount(),
        18_055.555_555_555_555,
        1e-6,
        "At maturity retain the unsettled final premium",
    );
}

#[test]
fn test_missing_credit_index_errors_for_price_tranche() {
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    let pricer = CdsTranchePricer::gaussian();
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
    // Independent daily conditional binomial, 384-point Gauss–Legendre
    // integration checked at 256 nodes, ACT/360 opening balances.
    approx_eq(pv_10, -496_944.541_920_44, 0.01, "USD 10m pv");
    approx_eq(pv_20, -993_889.083_840_88, 0.01, "USD 20m pv");
}
