//! Portfolio P&L attribution against an independent cashflow worksheet.

use crate::common::*;
use finstack_quant_attribution::AttributionMethod;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::attribution::attribute_portfolio_pnl;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use std::sync::Arc;
use time::Duration;

// Independent cashflow worksheet. US corporate 30/360, semiannual,
// USNY modified following (QuantLib Settlement schedule), continuous
// ACT/365F discount. Allow a microdollar for PV subtraction.
fn check_fx(a: &finstack_quant_portfolio::attribution::PortfolioAttribution) {
    // EUR 1,029,916.666667 for a 359/360 year, spot 1.10 to 1.12.
    assert!(
        (a.total_pnl.amount() - 20598.33333333333).abs() <= 1e-6,
        "{a:?}"
    );
    assert!((a.fx_translation_pnl.amount() - 20598.33333333333).abs() <= 1e-6);
    assert!(a.residual.amount().abs() <= 1e-6);
}
#[test]
fn test_attribution_parallel_rates_shift() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);

    // Create a bond with known characteristics
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(1825); // 5 years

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
            .id("BOND_001".into())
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
            .discount_curve_id("USD".into())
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
    .expect("Bond::fixed should succeed with valid parameters");

    let position = Position::new(
        "POS_001",
        "ENTITY_A",
        "BOND_001",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("Position::new should succeed with valid parameters");

    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .unwrap();

    // Create market contexts: T0 with flat 0%, T1 with +100bp
    // Using 100bp for clearer signal (10bp may be too small to detect reliably)
    let market_t0 = market_with_usd_at_rate(0.0); // 0% flat
    let market_t1 = market_with_usd_at_rate(0.01); // 1% flat (+100bp)

    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .unwrap();

    // Verify attribution structure
    assert!(attribution.total_pnl.currency() == Currency::USD);
    assert!(attribution.rates_curves_pnl.currency() == Currency::USD);

    // USD 1,249,861.111111 at 0%, USD 1,194,402.795646 after one day and +100bp.
    assert!(
        (attribution.total_pnl.amount() + 55458.31546539).abs() < 1e-6,
        "{attribution:?}"
    );
    assert!((attribution.rates_curves_pnl.amount() + 55458.31546539).abs() < 1e-6);
    assert!(attribution.residual.amount().abs() < 1e-6);
}

#[test]
fn test_attribution_metrics_based_rates_shift() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);
    let bond = {
    let __issue = as_of_t0;
    let __maturity = as_of_t0 + Duration::days(1825);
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
            .id("BOND_METRICS_001".into())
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
            .discount_curve_id("USD".into())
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
    .expect("bond");
    let position = Position::new(
        "POS_METRICS_001",
        "ENTITY_A",
        "BOND_METRICS_001",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("position");
    let portfolio = Portfolio::builder("TEST_METRICS_ATTR")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("portfolio");

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_with_usd_at_rate(0.0),
        &market_with_usd_at_rate(0.01),
        as_of_t0,
        as_of_t1,
        &FinstackConfig::default(),
        AttributionMethod::MetricsBased,
    )
    .expect("metrics-based attribution should consume prepared endpoints");

    assert_eq!(attribution.by_position.len(), 1);
    assert!(
        (attribution.total_pnl.amount() + 55458.31546539).abs() < 1e-6,
        "{attribution:?}"
    );
    // Independent ACT/365F repricing with triangular 1bp zero shocks
    // at 3m, 6m, 1y, 2y, 3y and 5y gives -56,837.67720910 for 100bp.
    // Street convexity on the 30/360 quote-date clock adds 1,507.66212299.
    assert!(
        (attribution.rates_curves_pnl.amount() + 55330.0150861176).abs() < 1e-6,
        "{attribution:?}"
    );
    assert!((attribution.residual.amount() + 128.300379272383).abs() < 1e-6);
    assert!(attribution.reconciliation_check(1.0e-8).is_reconciled);
}

#[test]
fn test_attribution_metrics_based_fx_translation() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);
    let bond = {
    let __issue = as_of_t0;
    let __maturity = as_of_t0 + Duration::days(365);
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
            .id("BOND_METRICS_EUR".into())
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
            .discount_curve_id("EUR".into())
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
    .expect("bond");
    let position = Position::new(
        "POS_METRICS_EUR",
        "ENTITY_A",
        "BOND_METRICS_EUR",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("position");
    let portfolio = Portfolio::builder("TEST_METRICS_FX_ATTR")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("portfolio");

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_with_eur_and_fx(1.10),
        &market_with_eur_and_fx(1.12),
        as_of_t0,
        as_of_t1,
        &FinstackConfig::default(),
        AttributionMethod::MetricsBased,
    )
    .expect("metrics-based attribution should preserve FX translation");

    assert_eq!(attribution.fx_translation_pnl.currency(), Currency::USD);
    check_fx(&attribution);
    assert!(attribution.reconciliation_check(1.0e-8).is_reconciled);
}

#[test]
fn test_attribution_fx_translation() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);

    // Create EUR bond
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(365);

    let bond = {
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
            .id("BOND_EUR".into())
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
            .discount_curve_id("EUR".into())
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
    .expect("Bond::fixed should succeed with valid parameters");

    let position = Position::new(
        "POS_EUR",
        "ENTITY_A",
        "BOND_EUR",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("Position::new should succeed with valid parameters");

    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .unwrap();

    // Market with EUR curve and FX: T0 = 1.10, T1 = 1.12
    let market_t0 = market_with_eur_and_fx(1.10);
    let market_t1 = market_with_eur_and_fx(1.12);

    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .unwrap();

    check_fx(&attribution);

    // Reconciliation via the library's own check, which covers ALL factor
    // buckets. The previous hand-rolled sum omitted `cross_factor_pnl`, so it
    // only closed while that bucket happened to be zero.
    assert!(
        attribution.reconciliation_check(1.0e-8).is_reconciled,
        "portfolio attribution should close exactly: total={}",
        attribution.total_pnl.amount()
    );

    // S18 (F5-6): the EUR position was translated to USD (factors at T1 FX),
    // and the portfolio result carries that stamp.
    let policy = attribution
        .fx_policy
        .as_ref()
        .expect("translated portfolio carries its FX policy");
    assert_eq!(
        policy.strategy,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate
    );
    assert_eq!(policy.target_currency, Some(Currency::USD));
}

#[test]
fn test_attribution_carry_theta() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);

    // Create a bond that will have carry (accrued interest)
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(365);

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
            .id("BOND_CARRY".into())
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
            .discount_curve_id("USD".into())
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
    .expect("Bond::fixed should succeed with valid parameters");

    let position = Position::new(
        "POS_CARRY",
        "ENTITY_A",
        "BOND_CARRY",
        Arc::new(bond),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("Position::new should succeed with valid parameters");

    let portfolio = Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of_t0)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .unwrap();

    // Use a non-zero rate curve so that theta (time value) is non-zero
    // With a 0% flat curve, theta would be zero since there's no time value of money
    let market = market_with_usd_at_rate(0.05); // 5% flat rate
    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market,
        &market, // Same market for T0 and T1 to isolate carry
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .unwrap();

    // Same market at both dates, so the whole P&L is the time roll: carry is
    // V(T1) − V(T0) for the bond priced on its own, and every other bucket is 0.
    assert_eq!(attribution.carry.currency(), Currency::USD);
    // 5% ACT/365F: dirty marks USD 999269.07640339 and 999405.97195444.
    assert!(
        (attribution.carry.amount() - 136.89555104321).abs() < 1e-6,
        "{attribution:?}"
    );
    assert!((attribution.total_pnl.amount() - 136.89555104321).abs() < 1e-6);
    assert!(attribution.rates_curves_pnl.amount().abs() < 1e-6);
    assert!(attribution.residual.amount().abs() < 1e-6);
}

#[test]
fn test_parallel_portfolio_attribution_closes_with_serial_inner_policy() {
    let as_of_t0 = base_date();
    let as_of_t1 = as_of_t0 + Duration::days(1);
    let issue = as_of_t0;
    let maturity = as_of_t0 + Duration::days(1825);

    let positions = (0..80)
        .map(|i| {
            let instrument_id = format!("BOND_{i:03}");
            let bond = {
    let __issue = issue;
    let __maturity = maturity;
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
            .id((instrument_id.as_str()).into())
            .notional(Money::new(100_000.0 + f64::from(i) * 1_000.0, Currency::USD)
                    .expect("valid money fixture"))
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
            .discount_curve_id("USD".into())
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
            .expect("Bond::fixed should succeed with valid parameters");
            Position::new(
                format!("POS_{i:03}"),
                "ENTITY_A",
                instrument_id,
                Arc::new(bond),
                1.0,
                PositionUnit::FaceValue,
            )
            .expect("Position::new should succeed with valid parameters")
        })
        .collect::<Vec<_>>();

    let portfolio = positions
        .into_iter()
        .fold(
            Portfolio::builder("TEST_PARALLEL_ATTR")
                .base_currency(Currency::USD)
                .as_of(as_of_t0)
                .entity(Entity::new("ENTITY_A")),
            |builder, position| builder.position(position),
        )
        .build()
        .unwrap();

    let market_t0 = market_with_usd_at_rate(0.01);
    let market_t1 = market_with_usd_at_rate(0.0125);
    let config = FinstackConfig::default();

    let attribution = attribute_portfolio_pnl(
        &portfolio,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
        AttributionMethod::Parallel,
    )
    .expect("portfolio attribution should succeed");

    assert_eq!(attribution.by_position.len(), 80);

    // Reconciliation via the library's own check, which covers ALL factor
    // buckets. The previous hand-rolled sum omitted `cross_factor_pnl`, so it
    // only closed while that bucket happened to be zero.
    assert!(
        attribution.reconciliation_check(1.0e-8).is_reconciled,
        "portfolio attribution should close with serial inner attribution: total={}",
        attribution.total_pnl.amount()
    );
}
