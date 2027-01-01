//! Independent signed rate P&Ls for 5% USD corporates.
//!
//! The controls use 30/360 semiannual coupons, Modified Following payment
//! dates (QuantLib 1.43 FederalReserve / usny) and ACT/365 fixed linear discount
//! interpolation. Revalue the remaining contractual legs on the closing
//! curve and against the opening curve conditioned at the closing date.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, attribute_pnl,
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

/// Helper to compute discount factor from rate and time.
fn df_from_rate(rate: f64, years: f64) -> f64 {
    finstack_quant_core::cashflow::flat_discount_factor(rate, years)
        .expect("valid continuous zero quote")
}

/// Build a flat discount curve at the given rate.
fn build_flat_curve(
    curve_id: &str,
    as_of: finstack_quant_core::dates::Date,
    rate: f64,
) -> DiscountCurve {
    let tenors = [0.0, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];
    let knots: Vec<(f64, f64)> = tenors.iter().map(|&t| (t, df_from_rate(rate, t))).collect();

    DiscountCurve::builder(curve_id)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn run_analytical_parity_test(rate: f64, expected: f64, tolerance: f64) {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    // Avoid New Year's Day so USNY Modified Following does not roll coupons
    // and distort the Taylor DV01/convexity reference.
    let issue = create_date(2025, Month::January, 15).unwrap();
    let maturity = create_date(2030, Month::January, 15).unwrap();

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
            .id("PARITY-TEST-BOND".into())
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

    // Build markets at T0 and T1 with different rates
    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, rate);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();

    // Run attribution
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

    assert!(
        (attribution.rates_curves_pnl.amount() - expected).abs() < tolerance,
        "{}",
        attribution.rates_curves_pnl
    );
}

#[test]
fn test_analytical_parity_small_rate_increase() {
    run_analytical_parity_test(0.041, -4679.03294, 0.01);
}
#[test]
fn test_analytical_parity_large_rate_increase() {
    run_analytical_parity_test(0.05, -45780.46698, 0.01);
}
#[test]
fn test_analytical_parity_rate_decrease() {
    run_analytical_parity_test(0.035, 23728.13675, 0.01);
}

/// Test that attribution method is correctly identified.
#[test]
fn test_attribution_method_metadata() {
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
            .id("METADATA-TEST".into())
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

    let curve = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let config = FinstackConfig::default();
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market,
                &market,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    // Verify metadata
    assert!(matches!(
        attribution.meta.method,
        AttributionMethod::Parallel
    ));
    assert_eq!(attribution.meta.instrument_id, "METADATA-TEST");
    assert_eq!(attribution.meta.t0, as_of_t0);
    assert_eq!(attribution.meta.t1, as_of_t1);
}

/// Test convexity benefit: for equal magnitude rate moves,
/// the gain from rate decrease should exceed the loss from rate increase.
///
/// This is a fundamental property of positive convexity instruments (bonds).
#[test]
fn test_convexity_benefit_symmetric_moves() {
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
            .id("CONVEXITY-BENEFIT-TEST".into())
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

    let rate_base = 0.04;

    let curve_base = build_flat_curve("USD-OIS", as_of_t0, rate_base);
    let curve_up = build_flat_curve("USD-OIS", as_of_t1, 0.05);
    let curve_down = build_flat_curve("USD-OIS", as_of_t1, 0.03);

    let market_base = MarketContext::new()
        .insert(curve_base)
        .expect("insert market curve");
    let market_up = MarketContext::new()
        .insert(curve_up)
        .expect("insert market curve");
    let market_down = MarketContext::new()
        .insert(curve_down)
        .expect("insert market curve");

    let config = FinstackConfig::default();
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);

    // Attribution for rate increase
    let attr_up = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market_base,
                &market_up,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    // Attribution for rate decrease
    let attr_down = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market_base,
                &market_down,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    // January 1 issue. The fixed opposite-shock values include convexity.
    assert!(
        (attr_up.rates_curves_pnl.amount() + 45_454.785_18).abs() < 0.01,
        "{}",
        attr_up.rates_curves_pnl
    );
    assert!(
        (attr_down.rates_curves_pnl.amount() - 47_699.010_11).abs() < 0.01,
        "{}",
        attr_down.rates_curves_pnl
    );
}
