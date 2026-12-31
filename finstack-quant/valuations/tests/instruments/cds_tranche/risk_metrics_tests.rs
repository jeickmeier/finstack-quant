//! Risk metrics tests for CDS Tranche.
//!
//! Tests cover:
//! - CS01 (credit spread sensitivity)
//! - Correlation delta
//! - Jump-to-default
//! - Spread DV01
//! - Par spread calculation
//! - Different bump units and methods

use super::helpers::*;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranchePricer;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;

// ==================== CS01 Tests ====================

/// Price a tranche through the registered CS01 metric with an explicit
/// par-spread bump size (basis points).
fn registered_cs01(
    tranche: &finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche,
    market: &finstack_quant_core::market_data::context::MarketContext,
    bump_bp: f64,
) -> finstack_quant_core::Result<f64> {
    let mut config = finstack_quant_core::config::FinstackConfig::default();
    config
        .extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({"credit_spread_bump_bp": bump_bp}),
        )
        .expect("valid sensitivity configuration");
    let provider =
        Arc::new(finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default());
    Ok(tranche
        .price_with_metrics(
            market,
            base_date(),
            &[MetricId::Cs01],
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_config(&config)
                .with_recalibration_provider(provider),
        )?
        .get_measures()["cs01"])
}

#[test]
fn test_standard_cs01_requires_replay_recipe() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();

    // Act
    let error = registered_cs01(&tranche, &market, 1.0)
        .expect_err("standard tranche CS01 requires quote-space replay");

    // Assert
    assert!(error.to_string().contains("calibration recipe"));
}

#[test]
fn test_cs01_sell_protection_daily_loss_repricing() {
    // Arrange
    let mut tranche = mezzanine_tranche();
    tranche.side = PayReceive::Receive;
    let market = replayable_market_context();
    let as_of = base_date();

    // Act
    let result = tranche
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let cs01 = *result.get_measures().get("cs01").unwrap();

    // The protection seller bears higher losses when quoted spreads rise.
    // Independent ACT/360 CDS refits at ±1 bp, then 384-point Legendre
    // integration of the daily conditional binomial premium and losses.
    approx_eq(cs01, -32_985.029_073_49, 0.01, "seller parallel CS01 USD");
}

#[test]
fn test_cs01_buy_sell_opposite_sign() {
    // Arrange
    let market = replayable_market_context();
    let as_of = base_date();

    let sell_tranche = custom_tranche(3.0, 7.0, 500.0, PayReceive::Receive);
    let buy_tranche = custom_tranche(3.0, 7.0, 500.0, PayReceive::Pay);

    // Act
    let cs01_sell = sell_tranche
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap()
        .get_measures()
        .get("cs01")
        .copied()
        .unwrap();
    let cs01_buy = buy_tranche
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap()
        .get_measures()
        .get("cs01")
        .copied()
        .unwrap();

    // Assert
    relative_eq(
        cs01_buy,
        -cs01_sell,
        0.001,
        "Buy and sell CS01 should have opposite signs",
    );
}

#[test]
fn test_standard_cs01_is_normalized_across_bump_sizes() {
    // Arrange
    let market = replayable_market_context();
    let tranche = mezzanine_tranche();

    let cs01_1bp = registered_cs01(&tranche, &market, 1.0).expect("1bp replay-backed CS01");
    let cs01_2bp = registered_cs01(&tranche, &market, 2.0).expect("2bp replay-backed CS01");

    assert!(cs01_1bp.is_finite() && cs01_2bp.is_finite());
    relative_eq(
        cs01_1bp,
        cs01_2bp,
        0.01,
        "CS01 must be normalized to one basis point independently of finite-difference bump size",
    );
}

// ==================== Correlation Delta Tests ====================

#[test]
fn test_correlation_delta_is_finite() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let corr_delta = pricer
        .calculate_correlation_delta(&tranche, &market, as_of)
        .unwrap();

    // Assert
    assert!(corr_delta.is_finite(), "Correlation delta should be finite");
}

#[test]
fn test_correlation_delta_equity_vs_senior() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();
    let as_of = base_date();

    let equity = equity_tranche();
    let senior = senior_tranche();

    // Act
    let corr_delta_equity = pricer
        .calculate_correlation_delta(&equity, &market, as_of)
        .unwrap();
    let corr_delta_senior = pricer
        .calculate_correlation_delta(&senior, &market, as_of)
        .unwrap();

    // Assert
    // Equity and senior tranches typically have opposite correlation sensitivities
    // Equity: negative (higher corr → lower value)
    // Senior: positive (higher corr → higher value)
    assert!(corr_delta_equity.is_finite());
    assert!(corr_delta_senior.is_finite());
}

#[test]
fn test_default_payout_falls_on_equity_before_senior() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();
    let as_of = base_date();

    let equity = equity_tranche();
    let senior = senior_tranche();

    // Act
    let payout_equity = pricer
        .calculate_default_payout(&equity, &market, as_of)
        .unwrap();
    let payout_senior = pricer
        .calculate_default_payout(&senior, &market, as_of)
        .unwrap();

    // Assert
    // The equity seller pays the first loss; the senior seller pays nothing.
    assert!(payout_equity < payout_senior, "{payout_equity}");
    assert_eq!(payout_senior, 0.0);
}

#[test]
fn test_default_payout_is_zero_inside_subordination_and_the_jump_is_not() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();
    let as_of = base_date();

    // Senior tranche with high attachment point
    let senior = custom_tranche(15.0, 30.0, 50.0, PayReceive::Receive);

    // Act
    let jump = pricer
        .calculate_jump_to_default(&senior, &market, as_of)
        .unwrap();
    let payout = pricer
        .calculate_default_payout(&senior, &market, as_of)
        .unwrap();

    // Assert
    // One default of 125 names is a 0.48% loss, far below the 15% attachment.
    // Selling protection above less subordination is still worth less.
    assert_eq!(payout, 0.0);
    assert!(jump < 0.0, "{jump}");
}

#[test]
fn test_default_payout_scales_with_notional() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();
    let as_of = base_date();

    let mut tranche_10mm = equity_tranche();
    tranche_10mm.notional = finstack_quant_core::money::Money::new(
        10_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    let mut tranche_20mm = equity_tranche();
    tranche_20mm.notional = finstack_quant_core::money::Money::new(
        20_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    // Act
    let payout_10 = pricer
        .calculate_default_payout(&tranche_10mm, &market, as_of)
        .unwrap();
    let payout_20 = pricer
        .calculate_default_payout(&tranche_20mm, &market, as_of)
        .unwrap();

    // Assert
    // Single 48 bp pool loss in the 0-3% equity tranche, paid by the seller.
    approx_eq(payout_10, -1_600_000.0, 1e-8, "USD 10m payout");
    approx_eq(payout_20, -3_200_000.0, 1e-8, "USD 20m payout");
}

// ==================== Spread DV01 Tests ====================

#[test]
fn test_spread_dv01_positive_for_sell_protection() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let tranche = mezzanine_tranche();
    assert_eq!(tranche.side, PayReceive::Receive);
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let spread_dv01 = pricer
        .calculate_premium_pv01(&tranche, &market, as_of)
        .unwrap();

    // Assert
    // For protection seller, higher running coupon increases premium received → positive DV01
    assert!(spread_dv01.is_finite(), "Spread DV01 should be finite");
    assert!(
        spread_dv01 > 0.0,
        "Spread DV01 should be positive for sell protection"
    );
}

#[test]
fn test_spread_dv01_scales_with_notional() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();
    let as_of = base_date();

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
    let dv01_10 = pricer
        .calculate_premium_pv01(&tranche_10mm, &market, as_of)
        .unwrap();
    let dv01_20 = pricer
        .calculate_premium_pv01(&tranche_20mm, &market, as_of)
        .unwrap();

    // Assert
    // Independent 125-name conditional binomial, 256-point Gauss-Legendre integration.
    approx_eq(dv01_10, 4_067.479_528_00, 1e-5, "USD 10m dv01");
    approx_eq(dv01_20, 8_134.959_056_01, 1e-5, "USD 20m dv01");
}

// ==================== Par Spread Tests ====================

#[test]
fn test_par_spread_equity_greater_than_senior() {
    // Arrange
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();
    let as_of = base_date();

    let equity = equity_tranche();
    let senior = senior_tranche();

    // Act
    let par_equity = pricer
        .calculate_par_spread(&equity, &market, as_of)
        .unwrap();
    let par_senior = pricer
        .calculate_par_spread(&senior, &market, as_of)
        .unwrap();

    // Assert
    // Equity tranche has higher risk → higher par spread
    assert!(
        par_equity > par_senior,
        "Equity par spread should exceed senior par spread"
    );
}

/// The residual protection leg and ACT/360 dirty annuity give one par
/// spread for both sides. The independent daily conditional binomial
/// integral uses 384 Gauss–Legendre nodes, checked against 256 nodes.
#[test]
fn test_par_spread_positive_and_side_invariant() {
    let pricer = CdsTranchePricer::gaussian();
    let market = standard_market_context();
    let as_of = base_date();

    // Same mezzanine tranche, two sides
    let tranche_sell = mezzanine_tranche();
    assert_eq!(tranche_sell.side, PayReceive::Receive);
    let tranche_buy = custom_tranche(3.0, 7.0, 500.0, PayReceive::Pay);

    let par_sell = pricer
        .calculate_par_spread(&tranche_sell, &market, as_of)
        .expect("par spread SellProtection should succeed");
    let par_buy = pricer
        .calculate_par_spread(&tranche_buy, &market, as_of)
        .expect("par spread BuyProtection should succeed");

    approx_eq(par_sell, 622.175_056_690_23, 0.002, "seller par bp");
    approx_eq(par_buy, 622.175_056_690_23, 0.002, "buyer par bp");

    // (a) Both must be strictly positive and finite
    assert!(
        par_sell.is_finite() && par_sell > 0.0,
        "SellProtection par spread must be strictly positive and finite, got {}",
        par_sell
    );
    assert!(
        par_buy.is_finite() && par_buy > 0.0,
        "BuyProtection par spread must be strictly positive and finite, got {}",
        par_buy
    );

    // (b) Both sides must agree to within 0.1% relative tolerance — par spread is a
    //     property of the tranche, not of who holds the protection.
    relative_eq(
        par_buy,
        par_sell,
        0.001,
        "BuyProtection and SellProtection par spreads must agree",
    );

    // (c) Pricing at the computed par spread must yield ~0 NPV for each side
    let npv_tol = 10_000.0; // 0.1% of USD 10m

    let mut at_par_sell = tranche_sell;
    at_par_sell.coupon_bp = par_sell;
    let npv_sell = pricer
        .price_tranche(&at_par_sell, &market, as_of)
        .unwrap()
        .amount();
    approx_eq(
        npv_sell,
        0.0,
        npv_tol,
        "SellProtection: NPV at par spread should be ~0",
    );

    let mut at_par_buy = tranche_buy;
    at_par_buy.coupon_bp = par_buy;
    let npv_buy = pricer
        .price_tranche(&at_par_buy, &market, as_of)
        .unwrap()
        .amount();
    approx_eq(
        npv_buy,
        0.0,
        npv_tol,
        "BuyProtection: NPV at par spread should be ~0",
    );
}

#[test]
fn affine_coupon_matches_public_repricing_with_upfront_and_seasoned_losses() {
    let market = standard_market_context();
    let pricer = CdsTranchePricer::gaussian();
    let as_of = base_date();
    // Independent finite-pool calculation. Conditional binomial losses of
    // 123 surviving names, 25%/30% base correlations, 256-point Legendre
    // quadrature over +/-10 normal standard deviations (checked at 384).
    // Daily ACT/360 opening accrual, civil-day protection, Following payments, log-linear
    // discounting and USD 1,000 upfront at day 7. Allow a cent in the
    // protection leg and a microdollar per bp for copula integration.
    for (side, expected_zero, expected_one, expected_pv01) in [
        (
            PayReceive::Pay,
            3_185_925.939_045,
            3_182_028.290_504,
            -3_897.648_541_438,
        ),
        (
            PayReceive::Receive,
            -3_185_925.939_045,
            -3_182_028.290_504,
            3_897.648_541_438,
        ),
    ] {
        let mut tranche = mezzanine_tranche();
        tranche.side = side;
        tranche.credit_events = vec![
            finstack_quant_valuations_credit::cds_tranche::TrancheCreditEvent {
                date: time::macros::date!(2000 - 01 - 01),
                exited_issuers: vec![],
                loss: 0.01,
                recovered: 0.006,
            },
        ];
        tranche.coupon_bp = 0.0;
        tranche.upfront = Some((
            as_of + time::Duration::days(7),
            finstack_quant_core::money::Money::new(1000.0, tranche.notional.currency()).unwrap(),
        ));
        let zero = tranche.base_value(&market, as_of).unwrap().amount();
        let derivative = pricer
            .calculate_premium_pv01(&tranche, &market, as_of)
            .unwrap();
        tranche.coupon_bp = 1.0;
        let one = tranche.base_value(&market, as_of).unwrap().amount();
        approx_eq(zero, expected_zero, 0.01, "0 bp coupon USD");
        approx_eq(one, expected_one, 0.01, "1 bp coupon USD");
        approx_eq(derivative, expected_pv01, 1e-6, "signed premium USD per bp");
        let par = pricer
            .calculate_par_spread(&tranche, &market, as_of)
            .unwrap();
        approx_eq(par, 817.653_239_367, 1e-5, "par coupon bp");
        tranche.coupon_bp = par;
        // Par offsets only residual legs. The booked fee retains its
        // independently discounted signed value at day seven.
        let fee = match side {
            PayReceive::Pay => -999.016_776_665_481_5,
            PayReceive::Receive => 999.016_776_665_481_5,
        };
        approx_eq(
            tranche.base_value(&market, as_of).unwrap().amount(),
            fee,
            10.0, // One part per million of USD 10m.
            "booked fee at residual par",
        );
        tranche.coupon_bp = 900.0;
        assert!(
            (pricer
                .calculate_premium_pv01(&tranche, &market, as_of)
                .unwrap()
                - derivative)
                .abs()
                < 1e-8
        );
    }
}
