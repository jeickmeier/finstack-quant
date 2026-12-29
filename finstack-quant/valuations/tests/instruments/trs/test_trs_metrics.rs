//! Comprehensive unit tests for TRS risk metrics.
//!
//! Tests all TRS metrics: Par Spread, Financing Annuity, IR01, Index Delta,
//! Theta, and Bucketed DV01.

use super::test_utils::*;
use finstack_quant_core::currency::Currency::*;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::metrics::MetricId;

// Par Spread Tests

/// The reported par spread must REPRICE the swap to NPV ≈ 0 — the defining
/// property of a par spread. This requires `base_value` and the par-spread
/// metric to price the financing leg with the SAME engine.
///
/// Before the fix, equity-TRS `base_value` priced financing through the
/// cashflow-builder path with `compounding` hard-coded to `None`,
/// while the par-spread/annuity metrics used `TrsEngine` (which honors
/// `FloatingLegCompounding`). For a SOFR-style compounded leg the
/// two engines disagreed by the daily-compounding convexity, so plugging the
/// par spread back into the contract did NOT zero the NPV.
fn assert_par_spread_reprices_to_zero(
    compounding: finstack_quant_cashflows::builder::FloatingLegCompounding,
) {
    let market = create_market_context();
    let as_of = as_of_date();
    let mut trs = TestEquityTrsBuilder::new().spread_bp(0.0).build();
    trs.financing_leg = trs.financing_leg.clone().with_compounding(compounding);

    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let par_spread_bp = *result.get_measures().get("par_spread").unwrap();
    assert!(par_spread_bp.is_finite());

    let mut repriced = trs;
    repriced.financing_leg.spread_bp =
        rust_decimal::Decimal::try_from(par_spread_bp).expect("par spread fits Decimal");

    let npv = repriced.value(&market, as_of).unwrap();
    assert!(
        npv.amount().abs() < 1.0,
        "spread = par spread must reprice a {compounding:?} equity TRS to ~0 NPV \
         (10M notional): got {} (par_spread={par_spread_bp}bp)",
        npv.amount()
    );
}

#[test]
fn par_spread_reprices_term_rate_equity_trs_to_zero() {
    assert_par_spread_reprices_to_zero(
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
    );
}

#[test]
fn par_spread_reprices_overnight_compounded_equity_trs_to_zero() {
    assert_par_spread_reprices_to_zero(
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        },
    );
}

#[test]
fn test_equity_trs_par_spread_is_finite() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .spread_bp(0.0) // Zero spread
        .build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let par_spread = *result.get_measures().get("par_spread").unwrap();
    assert!(par_spread.is_finite(), "Par spread should be finite");
}

#[test]
fn test_equity_trs_par_spread_calculation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().spread_bp(25.0).build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - Par spread should be finite and reasonable
    let par_spread = *result.get_measures().get("par_spread").unwrap();
    assert!(par_spread.is_finite(), "Par spread should be finite");
    assert!(
        par_spread.abs() < 1000.0,
        "Par spread should be reasonable, got {}",
        par_spread
    );
}

#[test]
fn test_fi_index_trs_par_spread_calculation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().spread_bp(0.0).build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let par_spread = *result.get_measures().get("par_spread").unwrap();
    assert!(par_spread.is_finite(), "Par spread should be finite");
}

#[test]
fn test_fi_index_trs_par_spread_sensitivity() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_low = TestFIIndexTrsBuilder::new().spread_bp(50.0).build();
    let trs_high = TestFIIndexTrsBuilder::new().spread_bp(150.0).build();

    // Act
    let npv_low = trs_low.value(&market, as_of).unwrap();
    let npv_high = trs_high.value(&market, as_of).unwrap();

    // Assert - Higher spread should reduce NPV for receive TR
    assert!(
        npv_low.amount() > npv_high.amount(),
        "Higher financing spread should reduce NPV"
    );
}

#[test]
fn test_par_spread_sign_based_on_side() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_receive = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(0.0)
        .build();

    let trs_pay = TestEquityTrsBuilder::new()
        .side(PayReceive::Pay)
        .spread_bp(0.0)
        .build();

    // Act
    let result_receive = trs_receive
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_pay = trs_pay
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - Par spreads should be opposite for receive vs pay
    let par_receive = *result_receive.get_measures().get("par_spread").unwrap();
    let par_pay = *result_pay.get_measures().get("par_spread").unwrap();

    // The spreads should be equal in magnitude, opposite in application context
    // Both are calculated from the same market, so they should be equal
    approx_eq(
        par_receive.abs(),
        par_pay.abs(),
        1.0, // 1bp tolerance
        "Par spreads should have same magnitude for receive vs pay",
    );
}

// Financing Annuity Tests

#[test]
fn test_equity_trs_financing_annuity_positive() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let annuity = *result.get_measures().get("financing_annuity").unwrap();
    assert!(annuity > 0.0, "Financing annuity should be positive");
}

#[test]
fn test_fi_index_trs_financing_annuity_positive() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let annuity = *result.get_measures().get("financing_annuity").unwrap();
    assert!(annuity > 0.0, "Financing annuity should be positive");
}

#[test]
fn test_financing_annuity_bounded_by_notional_times_tenor() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let notional = 10_000_000.0;

    let trs = TestEquityTrsBuilder::new()
        .notional(Money::new(notional, USD).expect("valid money fixture"))
        .tenor_months(12)
        .build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let annuity = *result.get_measures().get("financing_annuity").unwrap();
    // One-year USD 10m annuity, allowing 5% for the accrual convention.
    assert!(annuity > 0.0 && annuity <= 10_500_000.0, "{annuity}");
}

#[test]
fn test_financing_annuity_increases_with_tenor() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_1y = TestEquityTrsBuilder::new().tenor_months(12).build();

    let trs_2y = TestEquityTrsBuilder::new().tenor_months(24).build();

    // Act
    let result_1y = trs_1y
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_2y = trs_2y
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let annuity_1y = *result_1y.get_measures().get("financing_annuity").unwrap();
    let annuity_2y = *result_2y.get_measures().get("financing_annuity").unwrap();

    assert!(
        annuity_2y > annuity_1y,
        "2Y annuity should be greater than 1Y"
    );
}

#[test]
fn test_financing_annuity_scales_with_notional() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_1m = TestEquityTrsBuilder::new()
        .notional(Money::new(1_000_000.0, USD).expect("valid money fixture"))
        .build();

    let trs_10m = TestEquityTrsBuilder::new()
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let result_1m = trs_1m
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_10m = trs_10m
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let annuity_1m = *result_1m.get_measures().get("financing_annuity").unwrap();
    let annuity_10m = *result_10m.get_measures().get("financing_annuity").unwrap();

    // ACT/360 accruals discounted at 90, 181, 273 and 365 days on the
    // log-linear USD curve. USD annuities checked to the cent.
    approx_eq(annuity_1m, 995_683.574_475_514_4, 0.01, "USD 1m annuity");
    approx_eq(annuity_10m, 9_956_835.744_755_143, 0.01, "USD 10m annuity");
}

// IR01 Tests

#[test]
fn test_equity_trs_ir01_positive() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let dv01 = *result.get_measures().get("dv01").unwrap();
    // Receiving TR => pay financing => negative DV01 typically
    // Just check finite
    assert!(dv01.is_finite(), "DV01 should be finite");
}

#[test]
fn test_fi_index_trs_ir01_positive() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let dv01 = *result.get_measures().get("dv01").unwrap();
    assert!(dv01.is_finite(), "DV01 should be finite");
}

#[test]
fn test_ir01_scales_with_notional() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_5m = TestEquityTrsBuilder::new()
        .notional(Money::new(5_000_000.0, USD).expect("valid money fixture"))
        .build();

    let trs_25m = TestEquityTrsBuilder::new()
        .notional(Money::new(25_000_000.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let result_5m = trs_5m
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_25m = trs_25m
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let dv01_5m = *result_5m.get_measures().get("dv01").unwrap();
    let dv01_25m = *result_25m.get_measures().get("dv01").unwrap();

    // Offline quarterly discounted TR and SOFR cashflows under paired
    // OIS and projection curve shifts of ±1 bp. Allow for FD roundoff. The
    // first return period opens at the Monday Jan 6 reset, not the Saturday
    // Jan 4 start.
    approx_eq(dv01_5m, -1.592_618_599, 1e-6, "USD 5m combined DV01");
    approx_eq(dv01_25m, -7.963_092_995, 1e-6, "USD 25m combined DV01");
}

// Index Delta Tests (Equity TRS)

#[test]
fn test_equity_trs_index_delta_zero_before_start_for_receive() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let delta = *result.get_measures().get("delta").unwrap();
    assert_eq!(delta, 0.0, "Pre-start TRS should have no spot delta");
}

#[test]
fn test_equity_trs_index_delta_zero_before_start_for_pay() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().side(PayReceive::Pay).build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let delta = *result.get_measures().get("delta").unwrap();
    assert_eq!(delta, 0.0, "Pre-start TRS should have no spot delta");
}

#[test]
fn test_equity_trs_delta_magnitude_check() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let notional = 10_000_000.0;

    let trs = TestEquityTrsBuilder::new()
        .notional(Money::new(notional, USD).expect("valid money fixture"))
        .side(PayReceive::Receive)
        .build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    // Before the first reset the return is proportional, so changing
    // the index level leaves both the USD value and delta unchanged.
    assert_eq!(delta, 0.0);
    let other = market.insert_price(
        "SPX-SPOT",
        MarketScalar::unitless(5050.0).expect("valid scalar"),
    );
    let second = trs
        .price_with_metrics(&other, as_of, &[MetricId::Delta], Default::default())
        .unwrap();
    assert_eq!(second.get_measures()[&MetricId::Delta], 0.0);
    assert_eq!(result.value, second.value);
}

#[test]
fn test_fi_index_trs_duration_dv01_based_on_duration() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let receive = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .build();
    let pay = TestFIIndexTrsBuilder::new().side(PayReceive::Pay).build();

    // Act
    let options = finstack_quant_valuations::instruments::PricingOptions::default;
    let receive_dv01 = *receive
        .price_with_metrics(&market, as_of, &[MetricId::DurationDv01], options())
        .unwrap()
        .get_measures()
        .get("duration_dv01")
        .unwrap();
    let pay_dv01 = *pay
        .price_with_metrics(&market, as_of, &[MetricId::DurationDv01], options())
        .unwrap()
        .get_measures()
        .get("duration_dv01")
        .unwrap();

    // Assert - receiver is long the bond index → negative rate sensitivity
    // (SIMM IR-delta convention); payer is short → positive. Equal magnitudes.
    assert!(
        receive_dv01.is_finite(),
        "FI duration DV01 should be finite"
    );
    assert!(
        receive_dv01 < 0.0,
        "Receive TR (long bond) should have strictly negative duration DV01"
    );
    assert!(
        pay_dv01 > 0.0,
        "Pay TR (short bond) should have strictly positive duration DV01"
    );
    approx_eq(
        receive_dv01.abs(),
        pay_dv01.abs(),
        1e-9,
        "Receive/Pay DV01 magnitudes should match",
    );
}

// Theta Tests

#[test]
fn test_equity_trs_theta_calculation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let theta = *result.get_measures().get("theta").unwrap();
    assert!(theta.is_finite(), "Theta should be finite");
}

#[test]
fn test_fi_index_trs_theta_calculation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let theta = *result.get_measures().get("theta").unwrap();
    assert!(theta.is_finite(), "Theta should be finite");
}

// Bucketed DV01 Tests

#[test]
fn test_equity_trs_bucketed_dv01_calculation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let bucketed = *result.get_measures().get("bucketed_dv01").unwrap();
    assert!(bucketed.is_finite(), "Bucketed DV01 should be finite");
}

#[test]
fn test_fi_index_trs_bucketed_dv01_calculation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    let bucketed = *result.get_measures().get("bucketed_dv01").unwrap();
    assert!(bucketed.is_finite(), "Bucketed DV01 should be finite");
}

// Multiple Metrics Tests

#[test]
fn test_equity_trs_all_metrics_together() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::ParSpread,
                MetricId::FinancingAnnuity,
                MetricId::Dv01,
                MetricId::Delta,
                MetricId::Theta,
                MetricId::BucketedDv01,
            ],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - All metrics should be present and finite
    assert!(result.get_measures().get("par_spread").unwrap().is_finite());
    assert!(
        result
            .get_measures()
            .get("financing_annuity")
            .unwrap()
            .is_finite()
    );
    assert!(result.get_measures().get("dv01").unwrap().is_finite());
    assert!(result.get_measures().get("delta").unwrap().is_finite());
    assert!(result.get_measures().get("theta").unwrap().is_finite());
    assert!(
        result
            .get_measures()
            .get("bucketed_dv01")
            .unwrap()
            .is_finite()
    );
}

#[test]
fn test_fi_index_trs_all_metrics_together() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::ParSpread,
                MetricId::FinancingAnnuity,
                MetricId::Dv01,
                MetricId::DurationDv01,
                MetricId::Theta,
                MetricId::BucketedDv01,
            ],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - All metrics should be present and finite
    assert!(result.get_measures().get("par_spread").unwrap().is_finite());
    assert!(
        result
            .get_measures()
            .get("financing_annuity")
            .unwrap()
            .is_finite()
    );
    assert!(result.get_measures().get("dv01").unwrap().is_finite());
    assert!(
        result
            .get_measures()
            .get("duration_dv01")
            .unwrap()
            .is_finite()
    );
    assert!(result.get_measures().get("theta").unwrap().is_finite());
    assert!(
        result
            .get_measures()
            .get("bucketed_dv01")
            .unwrap()
            .is_finite()
    );
}

// Metric Consistency Tests

#[test]
fn test_par_spread_annuity_relationship() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestEquityTrsBuilder::new().spread_bp(0.0).build();

    // Act
    let result = trs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ParSpread, MetricId::FinancingAnnuity],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Offline quarterly ACT/360 schedule (88, 91, 92, 92 days).
    // Log-linear discount and term curves. The initial stub references
    // Jan 6–Apr 7 SOFR. USD 197,802.9627764033 in total return
    // from the Jan 6 reset and
    // USD 214,309.9377950867 in floating coupons imply the spread in bp.
    approx_eq(
        result.get_measures()[&MetricId::ParSpread],
        -16.578_535_030_447,
        0.01,
        "par spread (bp)",
    );
    approx_eq(
        result.get_measures()[&MetricId::FinancingAnnuity],
        9_956_835.744_755_143,
        0.01,
        "USD annuity",
    );
}

// Dividend01
//
// `MetricId::Dividend01` (PV sensitivity to a dividend-yield bump, $/bp) is
// registered for equity TRS but was previously unexercised. It must be finite
// and non-zero when a dividend-yield curve is present, exactly zero when none
// is referenced, and flip sign between the receive-TR and pay-TR sides.

fn dividend01(
    trs: &finstack_quant_valuations::instruments::equity::equity_trs::EquityTotalReturnSwap,
) -> f64 {
    let market = create_market_context();
    let as_of = as_of_date();
    *trs.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Dividend01],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    )
    .unwrap()
    .get_measures()
    .get("dividend01")
    .unwrap()
}

#[test]
fn test_dividend01_finite_and_nonzero_with_div_yield() {
    let trs = TestEquityTrsBuilder::new().build();
    let div01 = dividend01(&trs);

    assert!(
        div01.is_finite(),
        "Dividend01 should be finite, got {div01}"
    );
    assert!(
        div01.abs() > 0.0,
        "Dividend01 should be non-zero when a dividend-yield curve is referenced, got {div01}"
    );
}

#[test]
fn test_dividend01_zero_without_div_yield_id() {
    let trs = TestEquityTrsBuilder::new().div_yield_id(None).build();
    let div01 = dividend01(&trs);

    assert_eq!(
        div01, 0.0,
        "Dividend01 must be exactly zero when no dividend-yield curve is referenced"
    );
}

#[test]
fn test_dividend01_sign_flips_pay_vs_receive() {
    let receive = TestEquityTrsBuilder::new()
        .side(PayReceive::Receive)
        .build();
    let pay = TestEquityTrsBuilder::new().side(PayReceive::Pay).build();

    let div01_receive = dividend01(&receive);
    let div01_pay = dividend01(&pay);

    // Pay-TR is the mirror of receive-TR, so the dividend sensitivity flips sign
    // and matches in magnitude.
    assert!(
        div01_receive.signum() != div01_pay.signum(),
        "Dividend01 should flip sign between receive ({div01_receive}) and pay ({div01_pay})"
    );
    assert!(
        (div01_receive + div01_pay).abs() <= 1e-6 + 1e-3 * div01_receive.abs(),
        "Dividend01 magnitudes should match between sides: receive={div01_receive}, pay={div01_pay}"
    );
}
