//! Numerical stability tests for CDS Tranche pricer.
//!
//! Tests cover:
//! - Extreme correlation values (near 0 and 1)
//! - Extreme market factor values
//! - Recovery rate edge cases
//! - Portfolio size edge cases
//!
//! Note: Internal numerical methods (conditional default probabilities,
//! correlation smoothing, etc.) are tested indirectly through end-to-end
//! pricing tests with extreme scenarios.

use super::helpers::*;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranchePricer;

// ==================== Economic-Invariant Helpers ====================

/// Market context whose base-correlation curve is flat at `level`, so every
/// strike prices at the same copula correlation. Flat curves are trivially
/// arbitrage-free, which isolates the correlation-monotonicity invariants
/// from base-correlation-skew effects.
fn flat_correlation_market(level: f64) -> finstack_quant_core::market_data::context::MarketContext {
    let corr_curve =
        finstack_quant_core::market_data::term_structures::BaseCorrelationCurve::builder(
            "FLAT_CORR",
        )
        .knots(vec![(3.0, level), (10.0, level), (30.0, level)])
        .build()
        .unwrap();
    let index = finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(std::sync::Arc::new(standard_hazard_curve()))
        .base_correlation_curve(std::sync::Arc::new(corr_curve))
        .build()
        .unwrap();
    standard_market_context()
        .insert(std::sync::Arc::clone(index.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", index)
        .expect("flat-correlation credit index dependencies should exist")
}

/// Undiscounted maturity EL (currency) of a tranche at a flat correlation.
fn el_at_flat_corr(attach: f64, detach: f64, coupon_bp: f64, level: f64) -> f64 {
    let pricer = CdsTranchePricer::new();
    let market = flat_correlation_market(level);
    let tranche = custom_tranche(
        attach,
        detach,
        coupon_bp,
        finstack_quant_valuations::instruments::PayReceive::Receive,
    );
    pricer.calculate_expected_loss(&tranche, &market).unwrap()
}

// ==================== Economic Invariants (2026-07 audit) ====================
//
// The extreme-correlation tests below previously asserted only
// `is_ok()`/`is_finite()`. These invariants pin the copula economics:
// equity EL decreasing in correlation, uncapped super-senior EL increasing, and the
// 0-100% tranche reproducing the (correlation-invariant) pool EL.

/// One-factor copula: equity-tranche expected loss `E[min(L, K)]` is
/// decreasing in the flat correlation (O'Kane 2008 Ch. 18; Vasicek).
/// Includes the extreme levels that the smoke tests exercise.
#[test]
fn test_equity_el_monotone_decreasing_in_correlation() {
    let levels = [0.001, 0.05, 0.30, 0.60, 0.95, 0.999];
    let els: Vec<f64> = levels
        .iter()
        .map(|&rho| el_at_flat_corr(0.0, 3.0, 500.0, rho))
        .collect();

    for (i, window) in els.windows(2).enumerate() {
        // Retain the existing relative comparison tolerance across the
        // complete correlation range.
        let eps = 1e-6 * window[0].abs().max(1.0);
        assert!(
            window[1] <= window[0] + eps,
            "equity EL must be non-increasing in correlation: \
             EL(rho={}) = {:.4} < EL(rho={}) = {:.4} violated",
            levels[i + 1],
            window[1],
            levels[i],
            window[0],
        );
    }
    // Independent 125-name binomial, composite Gauss-Legendre on [-10, 10].
    // The Gaussian base-correlation convention applies the C1 boundary
    // twice, at strike lookup and at pool evaluation. For raw quotes
    // 0.001 and 0.999 the effective correlations are 0.011954721982841
    // and 0.988045278017159. The four interior quotes pass through.
    // Offline 48- and 96-node panels agree to the cent on USD 10m.
    let expected = [
        9_581_144.991_071,
        9_073_059.773_411,
        6_556_062.388_451,
        4_274_880.562_493,
        1_601_473.327_285,
        1_130_527.296_878,
    ];
    assert_eq!(els.len(), expected.len());
    for (actual, reference) in els.into_iter().zip(expected) {
        approx_eq(actual, reference, 0.01, "equity expected loss");
    }
}

/// Expected loss of a tranche extending beyond the maximum pool loss is
/// increasing in flat correlation. A capped [15%,30%] tranche is a call
/// spread, whose EL need not be monotone: probability can migrate past its
/// detachment. Independent finite-pool references cover that case separately.
#[test]
fn test_super_senior_el_monotone_increasing_in_correlation() {
    let levels = [0.001, 0.05, 0.30, 0.60, 0.95, 0.999];
    let els: Vec<f64> = levels
        .iter()
        .map(|&rho| el_at_flat_corr(30.0, 100.0, 100.0, rho))
        .collect();

    for (i, window) in els.windows(2).enumerate() {
        // Same relative comparison tolerance as the equity test.
        let eps = 1e-6 * window[0].abs().max(1.0);
        assert!(
            window[1] >= window[0] - eps,
            "senior EL must be non-decreasing in correlation: \
             EL(rho={}) = {:.4} > EL(rho={}) = {:.4} violated",
            levels[i + 1],
            window[1],
            levels[i],
            window[0],
        );
    }
    // Same independent finite-pool integration, USD losses above 30%.
    let expected = [
        0.0,
        0.000_733,
        3_601.521_706,
        48_305.893_57,
        221_065.682_475,
        276_254.756_173,
    ];
    assert_eq!(els.len(), expected.len());
    for (actual, reference) in els.into_iter().zip(expected) {
        approx_eq(actual, reference, 0.01, "super-senior expected loss");
    }
}

/// Marginal preservation: the 0-100% tranche is the whole pool, so its EL
/// must equal the analytic pool EL `Notional × PD(T) × LGD` and be
/// invariant to the copula correlation. This is the invariant that anchors
/// every tranchelet decomposition to the bootstrapped index curve.
#[test]
fn test_full_capital_structure_el_reproduces_pool_el() {
    // USD 10m pool at 40% recovery. One year at 1%, two years each at
    // 1.5% and 2%, then one ACT/365F day at 2.5%, exponential survival.
    let analytic_pool_el = 461_681.271_570_679_1;
    for rho in [0.10, 0.50, 0.90] {
        let el = el_at_flat_corr(0.0, 100.0, 100.0, rho);
        relative_eq(
            el,
            analytic_pool_el,
            5e-3,
            &format!("0-100% tranche EL vs analytic pool EL at rho={rho}"),
        );
    }
}

// ==================== Extreme Correlation Tests ====================

#[test]
fn test_extreme_low_correlation_pricing() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let base_market = standard_market_context();
    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();

    // Test with very low correlation
    let low_corr_curve =
        finstack_quant_core::market_data::term_structures::BaseCorrelationCurve::builder(
            "TEST_LOW_CORR",
        )
        .knots(vec![(3.0, 0.001), (7.0, 0.001), (10.0, 0.001)])
        .build()
        .unwrap();

    let test_index = finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::new(low_corr_curve))
        .build()
        .unwrap();

    let market = base_market
        .insert(std::sync::Arc::clone(test_index.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", test_index)
        .expect("low-correlation credit index dependencies should exist");

    let tranche = mezzanine_tranche();
    let as_of = base_date();

    // Act
    let pv = pricer
        .price_tranche(&tranche, &market, as_of)
        .expect("valid low correlation tranche price");
    // Quarterly legs with the 0.1% quote and the same Gaussian boundary as above.
    approx_eq(pv.amount(), -1_396_018.654_669, 0.01, "low correlation PV");
}

#[test]
fn test_extreme_high_correlation_pricing() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let base_market = standard_market_context();
    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();

    // Test with very high correlation
    let high_corr_curve =
        finstack_quant_core::market_data::term_structures::BaseCorrelationCurve::builder(
            "TEST_HIGH_CORR",
        )
        .knots(vec![(3.0, 0.999), (7.0, 0.999), (10.0, 0.999)])
        .build()
        .unwrap();

    let test_index = finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::new(high_corr_curve))
        .build()
        .unwrap();

    let market = base_market
        .insert(std::sync::Arc::clone(test_index.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", test_index)
        .expect("high-correlation credit index dependencies should exist");

    let tranche = mezzanine_tranche();
    let as_of = base_date();

    // Act
    let pv = pricer
        .price_tranche(&tranche, &market, as_of)
        .expect("valid high correlation tranche price");
    // Same independent quarterly legs and Gaussian boundary for the 99.9% quote.
    approx_eq(pv.amount(), 1_284_771.208_094, 0.01, "high correlation PV");
}

// ==================== Extreme Market Scenarios Tests ====================

#[test]
fn test_pricing_with_zero_recovery_rate() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let base_market = standard_market_context();
    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();

    // Create index with zero recovery
    let zero_recovery_index =
        finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.0)
            .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
            .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
            .build()
            .unwrap();

    let market = base_market
        .insert_credit_index("CDX.NA.IG.42", zero_recovery_index)
        .expect("zero-recovery credit index dependencies should exist");

    let tranche = mezzanine_tranche();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(result.is_ok(), "Should handle zero recovery rate");
    let pv = result.unwrap();
    assert!(
        pv.amount().is_finite(),
        "PV should be finite with zero recovery"
    );
}

#[test]
fn test_pricing_with_high_recovery_rate() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let base_market = standard_market_context();
    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();

    // Create index with very high recovery
    let high_recovery_index =
        finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.90)
            .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
            .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
            .build()
            .unwrap();

    let market = base_market
        .insert_credit_index("CDX.NA.IG.42", high_recovery_index)
        .expect("high-recovery credit index dependencies should exist");

    let tranche = mezzanine_tranche();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(result.is_ok(), "Should handle high recovery rate");
    let pv = result.unwrap();
    assert!(
        pv.amount().is_finite(),
        "PV should be finite with high recovery"
    );
}

// ==================== Very Large/Small Default Probabilities ====================

#[test]
fn test_pricing_with_near_zero_default_probability() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let base_market = standard_market_context();

    // Create hazard curve with very low hazard rates
    let low_hazard_curve =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("LOW_HAZARD")
            .base_date(base_date())
            .recovery_rate(0.40)
            .knots(vec![(1.0, 0.0001), (5.0, 0.0002), (10.0, 0.0003)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap();

    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();
    let low_hazard_index =
        finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.40)
            .index_credit_curve(std::sync::Arc::new(low_hazard_curve))
            .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
            .build()
            .unwrap();

    let market = base_market
        .insert(std::sync::Arc::clone(low_hazard_index.index_credit_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG.42", low_hazard_index)
        .expect("low-hazard credit index dependencies should exist");

    let tranche = mezzanine_tranche();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(
        result.is_ok(),
        "Should handle near-zero default probability"
    );
    let pv = result.unwrap();
    assert!(pv.amount().is_finite(), "PV should be finite");
}

// Note: Adaptive integration for extreme correlations is tested indirectly
// through the extreme correlation pricing tests above

// ==================== Portfolio Size Edge Cases ====================

#[test]
fn test_very_small_portfolio() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let base_market = standard_market_context();
    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();

    // Create index with only 5 constituents
    let small_index = finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
        .num_constituents(5)
        .recovery_rate(0.40)
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
        .build()
        .unwrap();

    let market = base_market
        .insert_credit_index("CDX.NA.IG.42", small_index)
        .expect("small credit index dependencies should exist");

    let tranche = mezzanine_tranche();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(result.is_ok(), "Should handle small portfolio");
    let pv = result.unwrap();
    assert!(pv.amount().is_finite());
}

#[test]
fn test_very_large_portfolio() {
    // Arrange
    let pricer = CdsTranchePricer::new();
    let base_market = standard_market_context();
    let index_data = base_market.get_credit_index("CDX.NA.IG.42").unwrap();

    // Create index with 500 constituents
    let large_index = finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
        .num_constituents(500)
        .recovery_rate(0.40)
        .index_credit_curve(std::sync::Arc::clone(index_data.index_credit_curve()))
        .base_correlation_curve(std::sync::Arc::clone(index_data.base_correlation_curve()))
        .build()
        .unwrap();

    let market = base_market
        .insert_credit_index("CDX.NA.IG.42", large_index)
        .expect("large credit index dependencies should exist");

    let tranche = mezzanine_tranche();
    let as_of = base_date();

    // Act
    let result = pricer.price_tranche(&tranche, &market, as_of);

    // Assert
    assert!(result.is_ok(), "Should handle large portfolio");
    let pv = result.unwrap();
    assert!(pv.amount().is_finite());
}

// Note: CDF overflow protection is tested indirectly through extreme correlation
// and extreme recovery rate pricing tests which exercise the full calculation path
