//! Invariant tests for P&L attribution.
//!
//! These tests verify fundamental mathematical invariants that must hold
//! regardless of market conditions or instrument parameters:
//!
//! 1. **Buyer + Seller NPV ≈ 0**: Long and short positions should net to zero
//! 2. **Zero change identity**: No market change → zero P&L
//! 3. **Additivity**: P&L of portfolio = sum of individual P&Ls
//! 4. **Sign conventions**: Rates up → bond value down
//!
//! Bond controls use independently discounted semiannual cash ladders with QuantLib 1.43
//! US Federal Reserve (usny) ModifiedFollowing payment dates, 30/360 accruals and linear
//! ACT/365F discount factors.
//! Uses proptest for property-based testing to discover edge cases.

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
use finstack_quant_valuations::instruments::composite::{
    CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
};
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use proptest::prelude::*;
use std::sync::Arc;
use time::Month;

/// Helper to build a flat discount curve.
fn build_flat_curve(
    curve_id: &str,
    as_of: finstack_quant_core::dates::Date,
    rate: f64,
) -> DiscountCurve {
    let tenors = [0.0, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];
    let knots: Vec<(f64, f64)> = tenors
        .iter()
        .map(|&t| {
            (
                t,
                finstack_quant_core::cashflow::flat_discount_factor(rate, t)
                    .expect("valid continuous zero quote"),
            )
        })
        .collect();

    DiscountCurve::builder(curve_id)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

// Zero Change Identity Tests

/// Property: When market conditions are unchanged, total P&L should be approximately
/// equal to carry (time value) only.
///
/// This is a fundamental identity: if nothing changes except time passing,
/// the only P&L should come from carry (theta/accrual).
#[test]
fn test_zero_market_change_identity() {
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
            .id("ZERO-CHANGE-TEST".into())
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

    // Same curve at T0 and T1 (no rate change)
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

    // Rates P&L should be zero (no rate change)
    assert!(
        attribution.rates_curves_pnl.amount().abs() < 1.0,
        "Rates P&L should be near zero with no rate change, got {}",
        attribution.rates_curves_pnl.amount()
    );

    // FX P&L should be zero (no FX change for USD bond)
    assert!(
        attribution.fx_pnl.amount().abs() < 0.01,
        "FX P&L should be zero for USD bond, got {}",
        attribution.fx_pnl.amount()
    );

    // QuantLib US settlement calendar, USD 25,000 semiannual coupons
    // and USD 1m principal. Linear DF interpolation on the quoted grid,
    // then condition at one day. Rounded to one ten-thousandth of a dollar.
    let value = bond_instrument.value(&market, as_of_t0).unwrap();
    assert!((value.amount() - 1_044_566.53427354).abs() < 0.0001);
    assert!((attribution.carry.amount() - 112.22586326).abs() < 0.0001);
    assert!((attribution.total_pnl.amount() - 112.22586326).abs() < 0.0001);
}

// Sign Convention Tests

/// Property: For a long bond position, rates increasing should produce negative P&L.
///
/// This is a fundamental fixed income relationship: bond prices fall when rates rise.
#[test]
fn test_rates_pnl_sign_convention() {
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
            .id("SIGN-CONVENTION-TEST".into())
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

    // Rates increase from 4% to 5%
    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.05);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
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

    // Rates P&L should be negative (rates up → bond value down)
    assert!(
        attribution.rates_curves_pnl.amount() < 0.0,
        "Rates P&L should be negative when rates increase, got {}",
        attribution.rates_curves_pnl.amount()
    );
}

/// Property: For a long bond position, rates decreasing should produce positive P&L.
#[test]
fn test_rates_pnl_positive_when_rates_decrease() {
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
            .id("RATES-DOWN-TEST".into())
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

    // Rates decrease from 4% to 3%
    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.03);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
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

    // Rates P&L should be positive (rates down → bond value up)
    assert!(
        attribution.rates_curves_pnl.amount() > 0.0,
        "Rates P&L should be positive when rates decrease, got {}",
        attribution.rates_curves_pnl.amount()
    );
}

// Portfolio and Position Invariants

#[test]
fn test_long_short_net_zero_invariant() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    let bond_with_id = |id: &str| {
        {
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
            .id((id).into())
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
        .unwrap()
    };
    let bond = bond_with_id("LONG-SHORT-BOND");

    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.05);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
    // The short book is a production fixed-quantity composite holding minus
    // one unit of the same bond terms, as two half-unit lots (a composite needs
    // two legs). It is attributed on its own, below.
    let short_book: Arc<dyn Instrument> = Arc::new(
        CompositeSpec::new(
            "SHORT-BOOK",
            Currency::USD,
            Money::from((1_000_000_i64, Currency::USD)),
            ["SHORT-LOT-1", "SHORT-LOT-2"]
                .map(|id| CompositeLegSpec::new(id, InstrumentJson::Bond(bond_with_id(id)), -0.5))
                .into(),
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of_t0)
        .expect("fixed short quantity")
        .instrument,
    );
    let long: Arc<dyn Instrument> = Arc::new(bond);
    let long_attr = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(&long, &market_t0, &market_t1, as_of_t0, as_of_t1, &config)
        },
    )
    .unwrap();
    let short_attr = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &short_book,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();
    // The independently attributed short book carries the same control with
    // the opposite sign, and a book holding both nets to zero in every bucket.
    assert!(
        (short_attr.total_pnl.amount() - 45_342.559_32).abs() < 0.01,
        "{}",
        short_attr.total_pnl
    );
    assert!((short_attr.rates_curves_pnl.amount() - 45_454.785_18).abs() < 0.01);
    let mut hedged = long_attr.clone();
    hedged.accumulate(short_attr).unwrap();
    assert!(
        hedged.total_pnl.amount().abs() < 0.01,
        "Long + short total P&L should net to zero, got {}",
        hedged.total_pnl
    );
    assert!(
        hedged.rates_curves_pnl.amount().abs() < 0.01,
        "Long + short rates P&L should net to zero, got {}",
        hedged.rates_curves_pnl
    );
    assert!(
        hedged.carry.amount().abs() < 0.01,
        "Long + short carry should net to zero, got {}",
        hedged.carry
    );

    // The production attribution scaler gives the same short from the long
    // result, and the two quantities are exact opposites.
    let mut short = long_attr.clone();
    short.scale(-1.0).unwrap();
    assert!(
        (short.total_pnl.amount() - 45_342.559_32).abs() < 0.01,
        "{}",
        short.total_pnl
    );
    assert!((short.rates_curves_pnl.amount() - 45_454.785_18).abs() < 0.01);
    let mut book = long_attr;
    assert!((book.total_pnl.amount() + 45_342.559_32).abs() < 0.01);
    book.accumulate(short).unwrap();
    assert_eq!(book.total_pnl.amount(), 0.0);
    assert_eq!(book.rates_curves_pnl.amount(), 0.0);
    assert_eq!(book.carry.amount(), 0.0);
}

#[test]
fn test_portfolio_additivity_invariant() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2025, Month::January, 1).unwrap();

    let bond_a = {
    let __issue = issue;
    let __maturity = create_date(2029, Month::January, 1).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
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
            .id("PORTFOLIO-BOND-A".into())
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

    let bond_b = {
    let __issue = issue;
    let __maturity = create_date(2032, Month::January, 1).unwrap();
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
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
            .id("PORTFOLIO-BOND-B".into())
            .notional(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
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

    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.035);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.045);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
    let composite: Arc<dyn Instrument> = Arc::new(
        CompositeSpec::new(
            "PORTFOLIO-BOOK",
            Currency::USD,
            Money::from((3_000_000_i64, Currency::USD)),
            [
                CompositeLegSpec::new(
                    "PORTFOLIO-BOND-A",
                    InstrumentJson::Bond(bond_a.clone()),
                    1.0,
                ),
                CompositeLegSpec::new(
                    "PORTFOLIO-BOND-B",
                    InstrumentJson::Bond(bond_b.clone()),
                    1.0,
                ),
            ]
            .into(),
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of_t0)
        .expect("fixed-quantity portfolio composite")
        .instrument,
    );
    let inst_a: Arc<dyn Instrument> = Arc::new(bond_a);
    let inst_b: Arc<dyn Instrument> = Arc::new(bond_b);
    let attr_a = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(&inst_a, &market_t0, &market_t1, as_of_t0, as_of_t1, &config)
        },
    )
    .unwrap();

    let attr_b = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(&inst_b, &market_t0, &market_t1, as_of_t0, as_of_t1, &config)
        },
    )
    .unwrap();

    let composite_attr = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &composite, &market_t0, &market_t1, as_of_t0, as_of_t1, &config,
            )
        },
    )
    .unwrap();

    // Semiannual 4% 2029 and 6% 2032 cash ladders on a 3.5% to 4.5% move.
    assert!(
        (attr_a.total_pnl.amount() + 36_568.787_34).abs() < 0.01,
        "{}",
        attr_a.total_pnl
    );
    assert!(
        (attr_b.total_pnl.amount() + 130_850.190_35).abs() < 0.01,
        "{}",
        attr_b.total_pnl
    );
    assert!(
        (composite_attr.total_pnl.amount() + 167_418.977_69).abs() < 0.01,
        "{}",
        composite_attr.total_pnl
    );
    assert!(
        (composite_attr.rates_curves_pnl.amount() + 167_732.424_70).abs() < 0.01,
        "{}",
        composite_attr.rates_curves_pnl
    );
    assert!(
        (composite_attr.carry.amount() - 313.447_01).abs() < 0.01,
        "{}",
        composite_attr.carry
    );
    let mut book = attr_a;
    book.accumulate(attr_b).unwrap();
    assert!(
        (book.total_pnl.amount() + 167_418.977_69).abs() < 0.01,
        "{}",
        book.total_pnl
    );
    assert!(
        (book.rates_curves_pnl.amount() + 167_732.424_70).abs() < 0.01,
        "{}",
        book.rates_curves_pnl
    );
    assert!(
        (composite_attr.total_pnl.amount() - book.total_pnl.amount()).abs() < 0.01,
        "composite {} vs sum {}",
        composite_attr.total_pnl,
        book.total_pnl
    );
    assert!(
        (composite_attr.rates_curves_pnl.amount() - book.rates_curves_pnl.amount()).abs() < 0.01,
        "composite rates {} vs sum {}",
        composite_attr.rates_curves_pnl,
        book.rates_curves_pnl
    );
    assert!(
        (composite_attr.carry.amount() - book.carry.amount()).abs() < 0.01,
        "composite carry {} vs sum {}",
        composite_attr.carry,
        book.carry
    );
}

proptest! {
    // Fixed RNG seed per the repo testing standard (deterministic runs;
    // failures reproduce locally without the persistence file).
    #![proptest_config(ProptestConfig {
        cases: 15,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x5EED_2026),
        ..ProptestConfig::default()
    })]

    /// Property: Carry should be non-negative for a coupon-bearing bond held over one day.
    ///
    /// A coupon bond accrues interest over time. For a single-day holding period,
    /// carry should be non-negative (could be zero if no coupon accrual on that day).
    #[test]
    fn prop_carry_non_negative_for_coupon_bond(
        coupon_rate in 0.02f64..0.08f64,
        flat_rate in 0.01f64..0.07f64,
        maturity_years in 2u32..15u32,
    ) {
        let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
        let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

        let issue = create_date(2025, Month::January, 1).unwrap();
        let maturity = create_date(2025 + maturity_years as i32, Month::January, 1).unwrap();

        let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(coupon_rate).expect("valid rate fixture");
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
            .id("PROP-CARRY-TEST".into())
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

        let curve = build_flat_curve("USD-OIS", as_of_t0, flat_rate);
        let market = MarketContext::new().insert(curve).expect("insert market curve");

        let config = FinstackConfig::default();
        let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);

        let attribution = attribute_pnl(&AttributionMethod::Parallel, &AttributionRequest { execution_policy: ExecutionPolicy::Parallel, ..AttributionRequest::new(&bond_instrument, &market, &market, as_of_t0, as_of_t1, &config) })
        .unwrap();

        prop_assert!(attribution.carry.amount() > 0.0);
        prop_assert!(attribution.residual_within_tolerance(None, None));

        // Magnitude band, not only the sign. On an unchanged flat continuous
        // curve one day of carry is the production position value accreting
        // at the quoted flat rate, V(t0) × r / 365. Measured 2026-08-12 over
        // this strategy, carry / anchor lies in [0.981, 1.009] (day-count and
        // pull-to-par), so a [0.85, 1.15] band is wide of every sample and
        // still fails a carry that is zero, doubled or off by the accrual.
        let value_t0 = bond_instrument.value(&market, as_of_t0).unwrap().amount();
        let anchor = value_t0 * flat_rate / 365.0;
        let carry = attribution.carry.amount();
        prop_assert!(
            carry >= 0.85 * anchor && carry <= 1.15 * anchor,
            "Carry ({}) should be within 15% of one day's accretion V*r/365 = {} \
             (V(t0)={}, rate={})",
            carry,
            anchor,
            value_t0,
            flat_rate
        );
    }

    /// Property: Rates P&L magnitude should increase with longer maturity.
    ///
    /// Longer maturity bonds have higher duration, so they should have larger
    /// P&L from rate changes (in absolute terms).
    #[test]
    fn prop_rates_pnl_increases_with_maturity(
        closing_rate in 0.041f64..0.050f64,
    ) {
        let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
        let as_of_t1 = create_date(2025, Month::January, 16).unwrap();
        let issue = create_date(2025, Month::January, 1).unwrap();

        let base_rate = 0.04f64;

        let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, base_rate);
        let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, closing_rate);

        let market_t0 = MarketContext::new().insert(curve_t0).expect("insert market curve");
        let market_t1 = MarketContext::new().insert(curve_t1).expect("insert market curve");

        let config = FinstackConfig::default();

        // Compare 3Y vs 10Y bond
        let maturities = [3, 10];
        let mut pnl_magnitudes = Vec::new();

        for years in maturities {
            let maturity = create_date(2025 + years, Month::January, 1).unwrap();
            let id = format!("PROP-MATURITY-{}Y", years);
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
            .id((id.as_str()).into())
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

            let attribution = attribute_pnl(&AttributionMethod::Parallel, &AttributionRequest { execution_policy: ExecutionPolicy::Parallel, ..AttributionRequest::new(&bond_instrument, &market_t0, &market_t1, as_of_t0, as_of_t1, &config) })
            .unwrap();

            pnl_magnitudes.push(attribution.rates_curves_pnl.amount().abs());
        }

        // 10Y bond should have larger rates P&L magnitude than 3Y bond
        prop_assert!(
            pnl_magnitudes[1] > pnl_magnitudes[0],
            "10Y bond rates P&L ({:.2}) should exceed 3Y bond ({:.2})",
            pnl_magnitudes[1], pnl_magnitudes[0]
        );
    }

}

/// The 5-19 bp scenarios and each doubled move are priced independently.
/// The opening USD 1,044,566.534274 grows by 112.225863 over one day.
/// Compare each signed rate move to the discounted cash ladder at its
/// closing rate. A cent accommodates the recorded quote precision.
#[test]
fn rates_pnl_scales_with_rate_change() {
    use time::macros::date;
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).unwrap();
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
            .id("SCALING-TEST".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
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
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let config = FinstackConfig::default();
    let opening = MarketContext::new()
        .insert(build_flat_curve("USD-OIS", as_of_t0, 0.04))
        .unwrap();
    for (small, first, large, second) in [
        (0.0405, -2319.12995446, 0.0410, -4638.71027074),
        (0.0406, -2783.49083773, 0.0412, -5564.98705202),
        (0.0407, -3247.62920201, 0.0414, -6490.37637030),
        (0.0408, -3711.54515631, 0.0416, -7414.87909486),
        (0.0409, -4175.23880959, 0.0418, -8338.49609414),
        (0.0410, -4638.71027074, 0.0420, -9261.22823571),
        (0.0411, -5101.95964861, 0.0422, -10183.07638626),
        (0.0412, -5564.98705202, 0.0424, -11104.04141166),
        (0.0413, -6027.79258968, 0.0426, -12024.12417690),
        (0.0414, -6490.37637030, 0.0428, -12943.32554613),
        (0.0415, -6952.73850250, 0.0430, -13861.64638262),
        (0.0416, -7414.87909486, 0.0432, -14779.08754881),
        (0.0417, -7876.79825592, 0.0434, -15695.64990629),
        (0.0418, -8338.49609414, 0.0436, -16611.33431577),
        (0.0419, -8799.97271795, 0.0438, -17526.14163714),
    ] {
        for (rate, reference) in [(small, first), (large, second)] {
            let closing = MarketContext::new()
                .insert(build_flat_curve("USD-OIS", as_of_t1, rate))
                .unwrap();
            let result = attribute_pnl(
                &AttributionMethod::Parallel,
                &AttributionRequest {
                    execution_policy: ExecutionPolicy::Parallel,
                    ..AttributionRequest::new(
                        &instrument,
                        &opening,
                        &closing,
                        as_of_t0,
                        as_of_t1,
                        &config,
                    )
                },
            )
            .unwrap();
            assert!(
                (result.rates_curves_pnl.amount() - reference).abs() < 0.01,
                "{rate}: {}",
                result.rates_curves_pnl
            );
        }
    }
}

// Edge Case Tests

/// Test attribution with very small notional.
#[test]
fn test_small_notional_edge_case() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    // Very small notional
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
            .id("SMALL-NOTIONAL-TEST".into())
            .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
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

    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.05);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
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
        (attribution.total_pnl.amount() + 4.53425593).abs() < 0.004,
        "{}",
        attribution.total_pnl
    );
    assert!((attribution.rates_curves_pnl.amount() + 4.54547852).abs() < 0.004);
    // Should still compute without error
    assert!(attribution.total_pnl.amount().is_finite());
    assert!(attribution.rates_curves_pnl.amount().is_finite());

    // Rates P&L should still be negative (rates increased)
    assert!(
        attribution.rates_curves_pnl.amount() < 0.0,
        "Rates P&L should be negative even for small notional"
    );
}

/// Test attribution with very large notional.
#[test]
fn test_large_notional_edge_case() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2025, Month::January, 1).unwrap();
    let maturity = create_date(2030, Month::January, 1).unwrap();

    // Very large notional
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
            .id("LARGE-NOTIONAL-TEST".into())
            .notional(Money::new(1_000_000_000.0, Currency::USD).expect("valid money fixture"))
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

    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.041); // 10bp increase

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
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

    // Should compute without overflow
    assert!(attribution.total_pnl.amount().is_finite());
    assert!(attribution.rates_curves_pnl.amount().is_finite());

    assert!(
        (attribution.rates_curves_pnl.amount() + 4_638_710.270_7).abs() < 1.0,
        "{}",
        attribution.rates_curves_pnl
    );
    assert!(
        (attribution.total_pnl.amount() + 4_526_484.407_5).abs() < 1.0,
        "{}",
        attribution.total_pnl
    );
}

/// Test attribution with extreme rate levels.
#[test]
fn test_extreme_rate_levels() {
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
            .id("EXTREME-RATES-TEST".into())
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

    // Test with very low rates (near zero)
    let curve_low = build_flat_curve("USD-OIS", as_of_t0, 0.001); // 10bp
    let curve_lower = build_flat_curve("USD-OIS", as_of_t1, 0.0005); // 5bp

    let market_low = MarketContext::new()
        .insert(curve_low)
        .expect("insert market curve");
    let market_lower = MarketContext::new()
        .insert(curve_lower)
        .expect("insert market curve");

    let config = FinstackConfig::default();
    let bond_instrument: Arc<dyn Instrument> = Arc::new(bond);

    let attribution_low = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market_low,
                &market_lower,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    assert!(
        (attribution_low.total_pnl.amount() - 2814.30997).abs() < 0.01,
        "{}",
        attribution_low.total_pnl
    );
    assert!((attribution_low.rates_curves_pnl.amount() - 2810.90244).abs() < 0.01);
    assert!((attribution_low.carry.amount() - 3.40753).abs() < 0.01);
    assert!(
        attribution_low.total_pnl.amount().is_finite(),
        "Attribution should compute with very low rates"
    );

    // Test with high rates
    let curve_high = build_flat_curve("USD-OIS", as_of_t0, 0.15); // 15%
    let curve_higher = build_flat_curve("USD-OIS", as_of_t1, 0.16); // 16%

    let market_high = MarketContext::new()
        .insert(curve_high)
        .expect("insert market curve");
    let market_higher = MarketContext::new()
        .insert(curve_higher)
        .expect("insert market curve");

    let attribution_high = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &bond_instrument,
                &market_high,
                &market_higher,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .unwrap();

    assert!(
        (attribution_high.total_pnl.amount() + 26633.13329).abs() < 0.01,
        "{}",
        attribution_high.total_pnl
    );
    assert!((attribution_high.rates_curves_pnl.amount() + 26879.74428).abs() < 0.01);
    assert!((attribution_high.carry.amount() - 246.61099).abs() < 0.01);
    assert!(
        attribution_high.total_pnl.amount().is_finite(),
        "Attribution should compute with high rates"
    );

    // Sign should still be correct
    assert!(
        attribution_high.rates_curves_pnl.amount() < 0.0,
        "Rates P&L should be negative when rates increase, even at high levels"
    );
}

/// Test attribution near maturity (short time to expiry).
#[test]
fn test_near_maturity_edge_case() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let issue = create_date(2024, Month::January, 1).unwrap();
    let maturity = create_date(2025, Month::February, 1).unwrap(); // 16 days to maturity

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
            .id("NEAR-MATURITY-TEST".into())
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

    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.05);

    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let config = FinstackConfig::default();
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

    // Should compute without error
    assert!(attribution.total_pnl.amount().is_finite());

    // USD 1,025,000 due Feb 3, Modified Following.
    assert!(
        (attribution.rates_curves_pnl.amount() + 483.02615).abs() < 0.01,
        "{}",
        attribution.rates_curves_pnl
    );
    assert!(
        (attribution.total_pnl.amount() + 373.12725).abs() < 0.01,
        "{}",
        attribution.total_pnl
    );
}
