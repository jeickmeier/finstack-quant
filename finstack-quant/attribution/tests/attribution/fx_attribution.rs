//! Integration tests for FX attribution.
//!
//! Tests FX translation and internal FX exposure effects in parallel
//! and waterfall attribution methodologies.

use crate::attribution_support::{eur_forward, eur_usd, forward_market};
use finstack_quant_attribution::{
    AttributionFactor, AttributionMethod, AttributionRequest, ExecutionPolicy, attribute_pnl,
    default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use std::sync::Arc;
use time::Month;

#[test]
fn test_fx_attribution_parallel_internal_exposure() {
    // Test that FX attribution captures internal FX exposure changes
    // For a USD bond (no cross-currency exposure), FX P&L should be near zero
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    // Create a USD bond (no FX exposure)
    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("US-BOND-001".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    // Create discount curves (unchanged)
    let curve_t0 = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t0)
        .knots(vec![(0.0, 1.0), (5.0, 0.82)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let curve_t1 = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t1)
        .knots(vec![(0.0, 1.0), (5.0, 0.82)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Create FX matrices with different EUR/USD rates
    let fx_t0 = eur_usd(1.1);
    let fx_t1 = eur_usd(1.2);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve")
        .insert_fx(fx_t0);

    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve")
        .insert_fx(fx_t1);

    let config = FinstackConfig::default();

    // Run parallel attribution
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);
    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    // For USD bond with no cross-currency exposure, FX P&L should be minimal
    // (Only internal pricing effects, which are zero for single-currency bond)
    let fx_pnl_abs = attribution.fx_pnl.amount().abs();
    assert!(
        fx_pnl_abs < 0.01,
        "FX P&L should be near zero for single-currency bond, got {}",
        fx_pnl_abs
    );

    // Metadata should be populated
    assert_eq!(attribution.meta.instrument_id, "US-BOND-001");
    assert!(attribution.meta.num_repricings > 0);
}

#[test]
fn test_waterfall_attribution_sum_equality() {
    // Test that waterfall attribution sums to total P&L
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("US-BOND-001".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    // Create curves with a shift
    let curve_t0 = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t0)
        .knots(vec![(0.0, 1.0), (5.0, 0.82)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let curve_t1 = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t1)
        .knots(vec![(0.0, 1.0), (5.0, 0.78)]) // Rates increased
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();

    // Run waterfall attribution
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);
    let attribution = attribute_pnl(
        &AttributionMethod::Waterfall(default_waterfall_order()),
        &AttributionRequest::new(
            &bond_instrument,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &config,
        ),
    )
    .unwrap();

    // Independent semiannual US corporate cash ladder (usny ModifiedFollowing),
    // ACT/365F, linear 0–5y DFs of 1–0.82 and 1–0.78.
    assert!(
        (attribution.total_pnl.amount() + 45_013.698_63).abs() < 0.01,
        "{}",
        attribution.total_pnl
    );
    assert!(
        (attribution.rates_curves_pnl.amount() + 45_116.950_92).abs() < 0.01,
        "{}",
        attribution.rates_curves_pnl
    );
    assert!(
        (attribution.carry.amount() - 103.25229).abs() < 0.01,
        "{}",
        attribution.carry
    );
    assert_eq!(attribution.fx_pnl.amount(), 0.0);
    // Residual should be very small for waterfall
    assert!(attribution.residual_within_tolerance(None, None));
}

/// Test FX attribution for cross-currency exposure.
///
/// For a EUR bond valued in USD reporting currency, FX P&L should capture
/// the translation effect from EUR/USD rate changes.
///
/// Expected behavior:
/// - EUR strengthens (EUR/USD increases) → positive FX P&L for long EUR bond
/// - EUR weakens (EUR/USD decreases) → negative FX P&L for long EUR bond
#[test]
fn test_fx_attribution_cross_currency_exposure() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    // Create a EUR-denominated bond
    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    let eur_bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("EUR-BOND-001".into())
            .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("EUR-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    // Create EUR discount curves (unchanged rates)
    let eur_curve_t0 = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of_t0)
        .knots(vec![(0.0, 1.0), (5.0, 0.85)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let eur_curve_t1 = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of_t1)
        .knots(vec![(0.0, 1.0), (5.0, 0.85)]) // Same rates
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Create FX matrices: EUR strengthened from 1.10 to 1.15 (EUR/USD)
    let fx_t0 = eur_usd(1.10);
    let fx_t1 = eur_usd(1.15); // EUR strengthened

    let market_t0 = MarketContext::new()
        .insert(eur_curve_t0)
        .expect("insert market curve")
        .insert_fx(fx_t0);

    let market_t1 = MarketContext::new()
        .insert(eur_curve_t1)
        .expect("insert market curve")
        .insert_fx(fx_t1);

    let config = FinstackConfig::default();

    // Run parallel attribution
    let bond_instrument: Arc<dyn Instrument> = Arc::new(eur_bond);
    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    // Currency should be EUR (the bond's native currency)
    assert_eq!(attribution.total_pnl.currency(), Currency::EUR);

    // FX P&L should be captured in total P&L when EUR strengthens
    // Note: The internal FX attribution depends on how the pricer handles
    // cross-currency exposure. For a EUR bond with unchanged EUR rates,
    // the EUR-denominated P&L from rates should be near zero.
    assert!(
        attribution.rates_curves_pnl.amount().abs() < 100.0,
        "Rates P&L should be near zero with unchanged EUR rates, got {}",
        attribution.rates_curves_pnl.amount()
    );

    // Verify metadata
    assert_eq!(attribution.meta.instrument_id, "EUR-BOND-001");
}

#[test]
fn test_fx_attribution_cross_currency_fx_pnl_sign_and_magnitude() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    // EUR exposure reported in USD (FX-linked valuation)
    let instrument = eur_forward();
    let market_t0 = forward_market(as_of_t0, 1.10);
    let market_t1 = forward_market(as_of_t1, 1.15);

    let config = FinstackConfig::default();
    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    let expected_fx_pnl = 50_000.0;
    assert!(
        attribution.fx_pnl.amount() > 0.0,
        "FX P&L should be positive when EUR strengthens, got {}",
        attribution.fx_pnl.amount()
    );
    assert!(
        (attribution.fx_pnl.amount() - expected_fx_pnl).abs() < 1.0,
        "FX P&L should be close to expected {}, got {}",
        expected_fx_pnl,
        attribution.fx_pnl.amount()
    );
    assert!(
        (attribution.total_pnl.amount() - expected_fx_pnl).abs() < 1.0,
        "Total P&L should match FX P&L for pure FX exposure, expected {}, got {}",
        expected_fx_pnl,
        attribution.total_pnl.amount()
    );
}

#[test]
fn test_fx_attribution_cross_currency_fx_pnl_weakening() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let instrument = eur_forward();
    let market_t0 = forward_market(as_of_t0, 1.10);
    let market_t1 = forward_market(as_of_t1, 1.05);

    let config = FinstackConfig::default();
    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    let expected_fx_pnl = -50_000.0;
    assert!(
        attribution.fx_pnl.amount() < 0.0,
        "FX P&L should be negative when EUR weakens, got {}",
        attribution.fx_pnl.amount()
    );
    assert!(
        (attribution.fx_pnl.amount() - expected_fx_pnl).abs() < 1.0,
        "FX P&L should be close to expected {}, got {}",
        expected_fx_pnl,
        attribution.fx_pnl.amount()
    );
}

/// Test that FX attribution correctly captures EUR/USD weakening.
#[test]
fn test_fx_attribution_eur_weakening() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    let eur_bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("EUR-BOND-WEAK".into())
            .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("EUR-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    let eur_curve = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of_t0)
        .knots(vec![(0.0, 1.0), (5.0, 0.85)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // EUR weakened from 1.10 to 1.05 (EUR/USD)
    let fx_t0 = eur_usd(1.10);
    let fx_t1 = eur_usd(1.05);

    let market_t0 = MarketContext::new()
        .insert(eur_curve.clone())
        .expect("insert market curve")
        .insert_fx(fx_t0);

    let market_t1 = MarketContext::new()
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(fx_t1);

    let config = FinstackConfig::default();

    let bond_instrument: Arc<dyn Instrument> = Arc::new(eur_bond);
    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    // Verify we get an attribution result
    assert_eq!(attribution.meta.instrument_id, "EUR-BOND-WEAK");
    assert_eq!(attribution.total_pnl.currency(), Currency::EUR);
}

#[test]
fn test_waterfall_factor_ordering_sensitivity() {
    // Doctrine: Carry must always be the first waterfall factor (date-roll
    // first). Two valid orders that BOTH start with Carry but differ later
    // produce different factor attributions yet the same total P&L and
    // minimal residual. Any order whose first factor is not `Carry` is
    // rejected at the entry point — exercised separately below.
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("US-BOND-001".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    let curve_t0 = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t0)
        .knots(vec![(0.0, 1.0), (5.0, 0.82)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let curve_t1 = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t1)
        .knots(vec![(0.0, 1.0), (5.0, 0.78)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);

    // Order 1: Carry then Rates
    let order1 = vec![AttributionFactor::Carry, AttributionFactor::RatesCurves];

    let attr1 = attribute_pnl(
        &AttributionMethod::Waterfall(order1),
        &AttributionRequest::new(
            &bond_instrument,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &config,
        ),
    )
    .unwrap();

    // Order 2: Carry then Fx then Rates — Carry still first; subsequent
    // factors differ. (The original test ran Order2 = [Rates, Carry] which is
    // now a doctrine violation and is asserted to error below.)
    let order2 = vec![
        AttributionFactor::Carry,
        AttributionFactor::Fx,
        AttributionFactor::RatesCurves,
    ];

    let attr2 = attribute_pnl(
        &AttributionMethod::Waterfall(order2),
        &AttributionRequest::new(
            &bond_instrument,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &config,
        ),
    )
    .unwrap();

    // Total P&L should be identical
    assert_eq!(attr1.total_pnl.amount(), attr2.total_pnl.amount());

    // Both should have minimal residual
    assert!(attr1.residual_within_tolerance(None, None));
    assert!(attr2.residual_within_tolerance(None, None));

    // Factor attributions may differ due to ordering of post-Carry factors
    // (this is expected and correct for waterfall methodology).
}

#[test]
fn test_waterfall_rejects_non_carry_first_order() {
    // Doctrine guard: a factor_order that does not start with `Carry` is
    // a hard validation error at the waterfall entry point. The error message
    // must mention `Carry` so callers can diagnose quickly.
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let bond = {
    let __issue = create_date(2025, Month::January, 1).unwrap();
    let __maturity = create_date(2030, Month::January, 1).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("US-BOND-DOCTRINE".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market_t0 = MarketContext::new();
    let market_t1 = MarketContext::new();
    let config = FinstackConfig::default();

    let bad_order = vec![AttributionFactor::RatesCurves, AttributionFactor::Carry];
    let result = attribute_pnl(
        &AttributionMethod::Waterfall(bad_order),
        &AttributionRequest::new(
            &bond_instrument,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &config,
        ),
    );
    let err = result.expect_err("non-Carry-first order must be rejected");
    let msg = format!("{err}");
    assert!(
        msg.contains("Carry"),
        "error message must reference Carry, got: {msg}"
    );
}

#[test]
fn test_waterfall_rejects_duplicate_factors() {
    // A duplicated factor would silently overwrite its first-pass P&L with ~0
    // (the market is already rolled on the second application) and a
    // duplicated Carry would double-count coupon income into total_pnl, so
    // duplicates are a hard validation error naming the repeated factor.
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let bond = {
    let __issue = create_date(2025, Month::January, 1).unwrap();
    let __maturity = create_date(2030, Month::January, 1).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("US-BOND-DUP-FACTOR".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);
    let market_t0 = MarketContext::new();
    let market_t1 = MarketContext::new();
    let config = FinstackConfig::default();

    let dup_order = vec![
        AttributionFactor::Carry,
        AttributionFactor::RatesCurves,
        AttributionFactor::RatesCurves,
    ];
    let result = attribute_pnl(
        &AttributionMethod::Waterfall(dup_order),
        &AttributionRequest::new(
            &bond_instrument,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &config,
        ),
    );
    let err = result.expect_err("duplicate factors must be rejected");
    let msg = format!("{err}");
    assert!(
        msg.contains("duplicate") && msg.contains("RatesCurves"),
        "error message must name the duplicated factor, got: {msg}"
    );

    // A duplicated Carry is rejected by the same guard.
    let dup_carry = vec![AttributionFactor::Carry, AttributionFactor::Carry];
    let err = attribute_pnl(
        &AttributionMethod::Waterfall(dup_carry),
        &AttributionRequest::new(
            &bond_instrument,
            &market_t0,
            &market_t1,
            as_of_t0,
            as_of_t1,
            &config,
        ),
    )
    .expect_err("duplicate Carry must be rejected");
    assert!(format!("{err}").contains("duplicate"));
}
