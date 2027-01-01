//! Integration test for bond P&L attribution.
//!
//! Tests attribution across carry, curve shifts, and other factors for a
//! simple fixed-rate bond.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, attribute_pnl,
    attribute_pnl_metrics_based,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::Month;

fn flat_curve(id: &str, base_date: finstack_quant_core::dates::Date, rate: f64) -> DiscountCurve {
    let tenors = [
        0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 6.5, 7.0, 7.5, 8.0, 8.5,
        9.0, 9.5, 10.0,
    ];
    DiscountCurve::from_zero_rates(
        id,
        base_date,
        &tenors.map(|t| (t, rate)),
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("flat discount curve")
}

#[test]
fn test_bond_attribution_parallel() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    // Create a 5-year bond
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

    // Create discount curve at T₀ (flat 4%)
    let curve_t0 = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t0)
        .knots(vec![(0.0, 1.0), (5.0, 0.82)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Create discount curve at T₁ (rates increased to 5%)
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

    // Should have some P&L from curve shift
    assert_ne!(attribution.total_pnl.amount(), 0.0);

    // Currency must be USD
    assert_eq!(attribution.total_pnl.currency(), Currency::USD);

    // Directional assertions for market-standard bond behavior:
    //
    // 1. Carry should be non-negative for a coupon-bearing bond
    //    (bond earns coupon income over time, though may be small for 1-day period)
    assert!(
        attribution.carry.amount() >= -0.01,
        "Carry should be non-negative for coupon bond, got {}",
        attribution.carry.amount()
    );

    // 2. Rates increased (DF at 5Y went from 0.82 to 0.78, implying higher rates)
    //    Bond value should decrease when rates increase → negative rates P&L
    assert!(
        attribution.rates_curves_pnl.amount() < 0.0,
        "Rates P&L should be negative when rates increase (bond value decreases), got {}",
        attribution.rates_curves_pnl.amount()
    );

    // 3. Residual should be small for a simple bond with single-factor attribution
    // For parallel attribution, market-standard tolerance is:
    // - Single factor (rates only): < 1%
    // - Multiple interacting factors: < 5%
    // - Large market moves with convexity: < 10%
    let residual_pct = attribution.meta.residual_pct.expect("non-zero total").abs();
    assert!(
        residual_pct < 5.0,
        "Residual percentage should be < 5% for parallel attribution, got {:.2}%",
        residual_pct
    );
}

#[test]
fn test_bond_attribution_structure() {
    // Test that attribution structure is correctly populated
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

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t0)
        .knots(vec![(0.0, 1.0), (5.0, 0.82)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let market_t0 = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let market_t1 = market_t0.clone();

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

    // Check structure
    assert_eq!(attribution.meta.instrument_id, "US-BOND-001");
    assert_eq!(attribution.meta.t0, as_of_t0);
    assert_eq!(attribution.meta.t1, as_of_t1);
    assert!(matches!(
        attribution.meta.method,
        AttributionMethod::Parallel
    ));
}

#[test]
fn test_parallel_bond_attribution_isolates_funding_when_repo_curve_present() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let mut bond = {
    let __issue = create_date(2025, Month::January, 15).unwrap();
    let __maturity = create_date(2030, Month::January, 15).unwrap();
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
            .id("US-BOND-FUNDING".into())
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
    bond.repo_curve_id = Some(finstack_quant_core::types::CurveId::new("USD-REPO"));

    let market_t0 = MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of_t0, 0.05))
        .expect("insert market curve")
        .insert(flat_curve("USD-REPO", as_of_t0, 0.03))
        .expect("insert market curve");
    let market_t1 = market_t0.clone();

    let instrument: Arc<dyn Instrument> = Arc::new(bond);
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
                &FinstackConfig::default(),
            )
        },
    )
    .unwrap();

    let detail = attribution.carry_detail.expect("carry detail");
    // Independent US settlement ladder of USD 25k coupons discounted at
    // 5% ACT/365F, repo at 3%. Settlement carry uses repo_curve_id (3%),
    // giving flat Street yield from T+1 of 5.0669632475% semiannual. Held for
    // one 30/360 day it returns 138.6065124655 on the 997,131.369427869 opening
    // value. Pull-to-par is that return less the coupon earned. Separate gross
    // carry and overlay, rounded to a microdollar.
    assert!(
        (detail.total.amount() - 136.602694413).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.funding_cost.unwrap().amount() - 81.959371114).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.coupon_income.as_ref().unwrap().total.amount() - 138.888888889).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.pull_to_par.unwrap().amount() + 0.282376423).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.roll_down.as_ref().unwrap().total.amount() + 2.003818053).abs() < 1e-6,
        "{detail:?}"
    );
}

#[test]
fn test_metrics_based_bond_attribution_populates_carry_decomposition() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let mut bond = {
    let __issue = create_date(2025, Month::January, 15).unwrap();
    let __maturity = create_date(2030, Month::January, 15).unwrap();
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
            .id("US-BOND-CARRY".into())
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
    // Attach a funding (repo) curve and explicit carry_funding_amount
    // (VALUATIONS-FRAMEWORK-13 §8) so funding_cost is NON-zero: with
    // funding_cost = 0 both a `− funding` and a `+ funding` partition
    // identity pass, hiding a sign error in the test.
    bond.repo_curve_id = Some(finstack_quant_core::types::CurveId::new("USD-REPO"));

    let market_t0 = MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of_t0, 0.05))
        .expect("insert market curve")
        .insert(flat_curve("USD-REPO", as_of_t0, 0.03))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of_t1, 0.05))
        .expect("insert market curve");

    bond.metric_pricing_overrides.carry_funding_amount =
        Some(bond.value(&market_t0, as_of_t0).expect("t0 PV"));

    let metrics = [
        MetricId::Theta,
        MetricId::CarryTotal,
        MetricId::CouponIncome,
        MetricId::PullToPar,
        MetricId::RollDown,
        MetricId::FundingCost,
    ];
    let val_t0 = bond
        .price_with_metrics(
            &market_t0,
            as_of_t0,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let val_t1 = bond
        .price_with_metrics(
            &market_t1,
            as_of_t1,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .unwrap();

    let detail = attribution.carry_detail.expect("carry detail");
    assert!(detail.coupon_income.is_some());
    assert!(detail.pull_to_par.is_some());
    assert!(detail.roll_down.is_some());
    assert!(detail.funding_cost.is_some());

    // Metrics decompose payment cash only. No coupon pays overnight,
    // so the full Street return on opening PV appears as pull to par.
    // Independent US settlement ladder of USD 25k coupons discounted at
    // 5% ACT/365F, repo at 3%. Settlement carry uses repo_curve_id (3%),
    // giving flat Street yield from T+1 of 5.0669632475% semiannual.
    // Separate gross carry and overlay, rounded to a microdollar.
    assert!(
        (detail.total.amount() - 136.602694413).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.funding_cost.unwrap().amount() - 81.959371114).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.coupon_income.as_ref().unwrap().total.amount() - 0.0).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.pull_to_par.unwrap().amount() - 138.606512466).abs() < 1e-6,
        "{detail:?}"
    );
    assert!(
        (detail.roll_down.as_ref().unwrap().total.amount() + 2.003818053).abs() < 1e-6,
        "{detail:?}"
    );
    assert!((val_t0.get_measures()[MetricId::CarryTotal.as_str()] - 54.643323299).abs() < 1e-6);
}

#[test]
fn test_metrics_based_bond_attribution_without_carry_metrics_keeps_legacy_shape() {
    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();

    let bond = {
    let __issue = create_date(2025, Month::January, 15).unwrap();
    let __maturity = create_date(2030, Month::January, 15).unwrap();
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
            .id("US-BOND-LEGACY-CARRY".into())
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

    let market_t0 = MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of_t0, 0.05))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of_t1, 0.05))
        .expect("insert market curve");

    let val_t0 = bond
        .price_with_metrics(
            &market_t0,
            as_of_t0,
            &[MetricId::Theta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let val_t1 = bond
        .price_with_metrics(
            &market_t1,
            as_of_t1,
            &[],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .unwrap();

    let detail = attribution.carry_detail.clone().expect("carry detail");
    assert!(detail.coupon_income.is_none());
    assert!(detail.pull_to_par.is_none());
    // Degenerate (Theta-only) branch now routes carry to roll_down so partition holds.
    assert!(detail.roll_down.is_some());
    assert!(detail.funding_cost.is_none());

    // Same cashflow ladder and 5% overnight discount as the financed case.
    assert!(
        (detail.total.amount() - 136.602694413).abs() < 1e-6,
        "{detail:?}"
    );
    assert!((detail.roll_down.unwrap().total.amount() - 136.602694413).abs() < 1e-6);

    let mut scaled = attribution;
    scaled.scale(0.5).expect("finite representable scale");
    let scaled_detail = scaled.carry_detail.expect("scaled carry detail");
    assert!((scaled_detail.total.amount() - 68.301347207).abs() < 1e-6);
}

/// A bond priced off a hazard curve built directly from hazard rates (no
/// calibration recipe) cannot produce quote-space credit metrics. The
/// metrics-based method's own default menu drops them with a note, like the
/// Taylor method's credit step, while an explicitly requested CS01 still
/// fails and names the missing recipe.
#[test]
fn test_bond_metrics_based_on_unreplayable_hazard_curve() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_core::types::CurveId;

    let as_of_t0 = create_date(2025, Month::January, 15).unwrap();
    let as_of_t1 = create_date(2025, Month::January, 16).unwrap();
    let mut bond = {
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
            .id("CREDIT-BOND".into())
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
    bond.credit_curve_id = Some(CurveId::new("HZ"));
    let hazard = |base_date, rate: f64| {
        HazardCurve::builder("HZ")
            .base_date(base_date)
            .recovery_rate(0.4)
            .knots([(5.0, rate)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve")
    };
    let market_t0 = MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of_t0, 0.04))
        .expect("insert market curve")
        .insert(hazard(as_of_t0, 0.02))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_curve("USD-OIS", as_of_t1, 0.041))
        .expect("insert market curve")
        .insert(hazard(as_of_t1, 0.02))
        .expect("insert market curve");
    let config = FinstackConfig::default();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );

    let attribution = attribute_pnl(&AttributionMethod::MetricsBased, &request)
        .expect("the default metric menu degrades instead of failing");
    assert!(
        attribution.rates_curves_pnl.amount() < 0.0,
        "rates still attribute: {}",
        attribution.rates_curves_pnl.amount()
    );
    assert_eq!(attribution.credit_curves_pnl.amount(), 0.0);
    assert!(
        attribution
            .meta
            .notes
            .iter()
            .any(|note| note.contains("'HZ'") && note.contains("calibration recipe")),
        "{:?}",
        attribution.meta.notes
    );

    let explicit = [MetricId::Theta, MetricId::Cs01];
    let error = attribute_pnl(
        &AttributionMethod::MetricsBased,
        &AttributionRequest {
            metrics: Some(&explicit),
            ..request
        },
    )
    .expect_err("an explicitly requested CS01 must not be dropped");
    assert!(
        error
            .to_string()
            .contains("calibration recipe for hazard curve 'HZ'"),
        "{error}"
    );
}

#[test]
fn fixing_publication_moves_the_surprise_to_rates_at_the_closing_cutoff() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::Compounding;
    use finstack_quant_valuations::instruments::fixed_income::bond::{
        CashflowSpec, FloatingBondParams,
    };
    use time::macros::date;

    let origin = date!(2025 - 01 - 02);
    let index = "USD-SOFR-3M";
    let base = MarketContext::new()
        .insert(flat_curve("USD-OIS", origin, 0.04))
        .unwrap()
        .insert(ForwardCurve::flat(index, origin, 0.03, DayCount::Act360).unwrap())
        .unwrap();
    let config = FinstackConfig::default();

    // Independent quarterly SOFR ledger. Simple projected ACT/360
    // resets implied by 3% continuous, payable Apr 2, Jul 2, Oct 2 and
    // Jan 2 with principal. T+2 index dates and USD holidays give
    // deposit terms of 91 (or 90), 94, 92 and 92 days.
    // Each dated amount discounted at 4% ACT/365F.
    for (reset, forecast, opening_pv, projected_pv, released_pv, surprise, carry) in [
        (
            origin,
            0.03011403808066794,
            990_571.300207775,
            990_571.300207775,
            1_001_682.656991172,
            11_111.356783397,
            0.0,
        ),
        (
            date!(2025 - 01 - 03),
            0.030112781778135755,
            990_488.163551130,
            990_596.716147169,
            1_001_586.125201211,
            10_989.409054042,
            108.552596039,
        ),
    ] {
        let mut bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(FloatingBondParams {
            id: "RESET-RELEASE".into(),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            forward_curve_id: index.into(),
            spread_bp: 0.into(),
            issue_date: reset,
            maturity: date!(2026 - 01 - 02),
            frequency: Tenor::quarterly(),
            quote_compounding: Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        }, finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate)
        .unwrap();
        let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
            unreachable!()
        };
        spec.rate_spec.reset_lag_days = 0;
        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let with_observation = |rate| {
            let mut market = base.clone();
            market
                .insert_fixing(
                    index,
                    ScalarTimeSeries::new(
                        "FIXING:USD-SOFR-3M",
                        vec![(reset, rate)],
                        None,
                        SeriesInterpolation::Step,
                        SeriesExtrapolation::Error,
                    )
                    .unwrap(),
                )
                .unwrap();
            market
        };
        let projected_rate = instrument
            .cashflow_schedule(&base, origin)
            .unwrap()
            .get_meta()
            .projected_fixings
            .iter()
            .find(|quote| quote.date() == reset)
            .map(|quote| quote.value())
            .unwrap();
        let preloaded = with_observation(0.075);
        let published = preloaded
            .clone()
            .with_published_fixings(reset, vec![index.into()])
            .unwrap();
        let expected = with_observation(forecast);
        let expected_release = expected
            .clone()
            .with_published_fixings(reset, vec![index.into()])
            .unwrap();
        assert!(
            (projected_rate - forecast).abs() < 1e-12,
            "{projected_rate}"
        );
        for (market, date, pv) in [
            (&base, origin, opening_pv),
            (&base, reset, projected_pv),
            (&preloaded, reset, projected_pv),
            (&published, reset, released_pv),
        ] {
            let actual = instrument.value(market, date).unwrap().amount();
            assert!((actual - pv).abs() < 1e-6, "{date}: {actual}");
        }
        for method in [
            AttributionMethod::Parallel,
            AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
            AttributionMethod::Taylor(Default::default()),
        ] {
            let attribute = |opening, closing| {
                attribute_pnl(
                    &method,
                    &AttributionRequest::new(&instrument, opening, closing, origin, reset, &config),
                )
                .unwrap()
            };
            let before = attribute(&base, &preloaded);
            assert!(
                before.rates_curves_pnl.amount().abs() < 1e-6,
                "{method} before release"
            );
            let no_surprise = attribute(&expected, &expected_release);
            assert!(
                no_surprise.rates_curves_pnl.amount().abs() < 1e-6,
                "{method} expected release"
            );
            assert!((before.carry.amount() - carry).abs() < 1e-6);
            assert!((no_surprise.carry.amount() - carry).abs() < 1e-6);
            for opening in [&base, &preloaded] {
                let after = attribute(opening, &published);
                assert!(
                    (after.rates_curves_pnl.amount() - surprise).abs() < 1e-6,
                    "{method} rates on {reset}: {:?}, expected {surprise}",
                    after.rates_curves_pnl
                );
                assert!((after.carry.amount() - carry).abs() < 1e-6);
                assert!(
                    after.residual.amount().abs() < 1e-6,
                    "{method} residual on {reset}: {:?}",
                    after.residual
                );
            }
        }
    }
}
