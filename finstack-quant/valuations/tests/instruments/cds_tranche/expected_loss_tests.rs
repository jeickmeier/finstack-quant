//! Expected loss calculation tests for CDS Tranche.
//!
//! Tests cover:
//! - Basic expected loss calculation
//! - EL curve generation and monotonicity
//! - Homogeneous pool calculations
//! - Heterogeneous pool calculations (exact convolution)
//! - Tranche subordination effects on EL

use super::helpers::*;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranchePricer;

// ==================== Basic Expected Loss Tests ====================

#[test]
fn test_expected_loss_is_non_negative() {
    // Homogeneous Gaussian copula with a common hazard curve and recovery rate.
    let pricer = CdsTranchePricer::gaussian();
    let tranche = mezzanine_tranche();
    let market = standard_market_context();

    // Act
    let el = pricer
        .calculate_expected_loss(&tranche, &market, base_date())
        .unwrap();

    // Assert
    assert_finite_non_negative(el, "Expected loss");
    assert!(
        el <= tranche.notional.amount(),
        "Expected loss should not exceed tranche notional"
    );
}

#[test]
fn test_expected_loss_scales_with_notional() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();

    let mut tranche_10mm = mezzanine_tranche();
    tranche_10mm.notional = finstack_quant_core::money::Money::new(
        10_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    let mut tranche_20mm = mezzanine_tranche();
    tranche_20mm.notional = finstack_quant_core::money::Money::new(
        20_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    // Act
    let el_10 = pricer
        .calculate_expected_loss(&tranche_10mm, &market, base_date())
        .unwrap();
    let el_20 = pricer
        .calculate_expected_loss(&tranche_20mm, &market, base_date())
        .unwrap();

    // Assert
    // Independent 125-name conditional binomial, 256-point Gauss-Legendre integration.
    approx_eq(el_10, 2_911_233.008_345, 0.01, "USD 10m el");
    approx_eq(el_20, 5_822_466.016_691, 0.01, "USD 20m el");
}

// Note: EL curve generation and monotonicity are internal implementation details
// tested indirectly through expected loss calculations and pricing

// ==================== Homogeneous vs Heterogeneous Tests ====================

#[test]
fn test_heterogeneous_exact_convolution_expected_loss() {
    // Issuer-specific hazard curves. See Hull & White (2004) for background.
    let pricer = CdsTranchePricer::gaussian();
    let tranche = mezzanine_tranche();

    for pool_size in [10, 50] {
        let market = market_context_with_issuers(pool_size);

        // Act
        let result = pricer.calculate_expected_loss(&tranche, &market, base_date());

        // Assert
        assert!(result.is_ok());
        assert_finite_non_negative(result.unwrap(), "Heterogeneous exact convolution EL");
    }
}

#[test]
fn test_hetero_matches_homogeneous_when_issuers_identical() {
    // Arrange
    let base_market = standard_market_context();
    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();

    // Build heterogeneous market with identical issuer curves
    let mut issuer_curves = finstack_quant_core::FxHashMap::default();
    for i in 0..10 {
        let id = format!("ISSUER-{:03}", i + 1);
        issuer_curves.insert(id, std::sync::Arc::clone(index_data.index_credit_curve()));
    }

    let hetero_index = gaussian_index(STANDARD_MATURITY)
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
        .equal_weighted(
            issuer_curves,
            index_data.recovery_rate().expect("homogeneous"),
        )
        .build()
        .unwrap();

    let hetero_market = base_market
        .clone()
        .insert_credit_index("CDX.NA.IG.42", hetero_index)
        .expect("identical issuer curves reference the existing index hazard");
    // Same ten-name pool without issuer curves: the homogeneous path.
    let homo_index = gaussian_index(STANDARD_MATURITY)
        .homogeneous(10, index_data.recovery_rate().expect("homogeneous"))
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
        .build()
        .unwrap();
    let homo_market = base_market
        .insert_credit_index("CDX.NA.IG.42", homo_index)
        .expect("ten-name index without issuer curves");

    let pricer = CdsTranchePricer::gaussian();
    let tranche = custom_tranche(
        3.0,
        7.0,
        0.0,
        finstack_quant_valuations::instruments::PayReceive::Receive,
    );

    // Act
    let el_homo = pricer
        .calculate_expected_loss(&tranche, &homo_market, base_date())
        .unwrap();
    let el_hetero = pricer
        .calculate_expected_loss(&tranche, &hetero_market, base_date())
        .unwrap();

    // Assert
    relative_eq(
        el_hetero,
        el_homo,
        0.0001,
        "Issuer-curve pricing should match homogeneous when issuers identical",
    );
}

// ==================== Tranche Subordination Tests ====================

#[test]
fn test_el_ordering_by_subordination() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();

    let equity = equity_tranche();
    let mezzanine = mezzanine_tranche();
    let senior = senior_tranche();

    // Act
    let el_equity = pricer
        .calculate_expected_loss(&equity, &market, base_date())
        .unwrap();
    let el_mezz = pricer
        .calculate_expected_loss(&mezzanine, &market, base_date())
        .unwrap();
    let el_senior = pricer
        .calculate_expected_loss(&senior, &market, base_date())
        .unwrap();

    // Independent 256-point Gauss-Legendre integration over a +/-10
    // standard deviation factor with conditional binomial loss on 125
    // names. Original strike correlations 25%, 30%, 34%. All amounts
    // are USD on USD 10M face. A cent covers copula integration error.
    assert!((el_equity - 6_987_417.174_82).abs() < 0.01);
    assert!((el_mezz - 2_911_233.008_345).abs() < 0.01);
    assert!((el_senior - 1_286_238.384_105).abs() < 0.01);
    assert!(el_equity > el_mezz && el_mezz > el_senior);
}

#[test]
fn test_super_senior_low_expected_loss() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();

    let super_senior = custom_tranche(
        15.0,
        30.0,
        50.0,
        finstack_quant_valuations::instruments::PayReceive::Receive,
    );

    // Act
    let el = pricer
        .calculate_expected_loss(&super_senior, &market, base_date())
        .unwrap();
    // Same conditional binomial integral at 40% and 50% correlations.
    assert!((el - 298_375.107_528).abs() < 0.01);
}

// ==================== Edge Cases ====================

#[test]
fn test_full_portfolio_tranche_expected_loss() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();

    // Full portfolio: 0-100%
    let full_portfolio = custom_tranche(
        0.0,
        100.0,
        100.0,
        finstack_quant_valuations::instruments::PayReceive::Receive,
    );

    // Act
    let el = pricer
        .calculate_expected_loss(&full_portfolio, &market, base_date())
        .unwrap();

    // Assert: Should capture all portfolio expected loss
    assert_finite_non_negative(el, "Full portfolio EL");
    assert!(
        el <= full_portfolio.notional.amount(),
        "EL should not exceed notional"
    );
}
