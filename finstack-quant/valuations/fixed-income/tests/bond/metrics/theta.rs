//! Theta calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::macros::date;

#[test]
fn test_theta_finite() {
    let as_of = date!(2025 - 01 - 01);
    let bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("THETA1".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = *result.get_measures().get("theta").unwrap();
    assert!(theta.is_finite());
}

#[test]
fn test_theta_sign_diagnostic() {
    use finstack_quant_core::market_data::context::MarketContext;

    let as_of = date!(2025 - 01 - 15);

    let bond = {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2028 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("THETA_SIGN".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (0.25, 0.9888),
                (0.5, 0.9775),
                (1.0, 0.955),
                (2.0, 0.91),
                (3.0, 0.87),
                (5.0, 0.80),
                (7.0, 0.73),
                (10.0, 0.65),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = Instrument::price_with_metrics(
        &bond,
        &market,
        as_of,
        &[
            MetricId::Theta,
            MetricId::ThetaCarry,
            MetricId::ThetaRollDown,
        ],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    )
    .unwrap();
    let theta = *result.get_measures().get("theta").unwrap();
    assert!(result.get_measures()["theta_carry"].is_finite());
    assert!(result.get_measures()["theta_roll_down"].is_finite());

    assert!(
        theta > 0.0,
        "Bond theta should be positive (carry > 0 for long bond), got {theta}"
    );
}

#[test]
fn theta_receives_coupon_and_redemption_once_at_maturity() {
    use finstack_quant_core::{
        dates::StubKind,
        market_data::{context::MarketContext, term_structures::DiscountCurve},
        types::Rate,
    };
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::collect_period_cash;
    let maturity = date!(2025 - 07 - 02);
    let as_of = date!(2025 - 07 - 01);
    let bond = {
        let __issue = date!(2025 - 01 - 02);
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::None,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("THETA-REDEMPTION".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0), (10.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    let metrics = [MetricId::Theta, MetricId::ThetaCarry];
    let result = bond
        .price_with_metrics(&market, as_of, &metrics, PricingOptions::default())
        .unwrap();
    // No discounting. Redemption pays $1m plus a $20,000 semiannual coupon.
    assert!((result.value.amount() - 1_020_000.0).abs() < 1e-7);
    assert!((result.get_measures()["theta_carry"] - 1_020_000.0).abs() < 1e-7);
    assert!(result.get_measures()["theta"].abs() < 1e-7);
    let direct = collect_period_cash(&bond, &market, as_of, maturity, Currency::USD)
        .unwrap()
        .total
        .amount();
    assert_eq!(direct, 1_020_000.0);
    assert_eq!(
        collect_period_cash(
            &bond,
            &market,
            maturity,
            date!(2025 - 07 - 03),
            Currency::USD
        )
        .unwrap()
        .total
        .amount(),
        0.0
    );
    let settled = bond
        .price_with_metrics(&market, maturity, &metrics, PricingOptions::default())
        .unwrap();
    assert_eq!(settled.get_measures()["theta"], 0.0);
    assert_eq!(settled.get_measures()["theta_carry"], 0.0);
}

/// £100mm 4% semi-annual gilt issued 2024-07-31, maturing 2025-07-31: a
/// £2mm coupon on Fri 2025-01-31 (ex-dividend from Thu 2025-01-23) and
/// £102mm on 2025-07-31. Discount factors are 0.96^(days/365) from the
/// valuation date (log-linear, ACT/365F); theta rolls the base date with the
/// valuation date, so the rolled curve keeps that shape.
fn ex_coupon_gilt_and_market(
    as_of: finstack_quant_core::dates::Date,
) -> (
    Bond,
    finstack_quant_core::market_data::context::MarketContext,
) {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::DiscountCurve,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let mut gilt = {
        let __issue = date!(2024 - 07 - 31);
        let __maturity = date!(2025 - 07 - 31);
        let __conv: finstack_quant_valuations_fixed_income::BondConvention =
            finstack_quant_valuations_fixed_income::BondConvention::UkGilt;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_percent(4.0).expect("coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: __conv.frequency(),
                    day_count: __conv.day_count(),
                    business_day_convention: __conv.business_day_convention(),
                    calendar_id: Some(
                        __conv
                            .calendar_id()
                            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                            .into(),
                    ),
                    stub: __conv.stub_convention(),
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("GILT-4-2025".into())
                .notional(Money::from((100_000_000_i64, Currency::GBP)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(__conv.quote_compounding())
                .discount_curve_id("GBP-SONIA".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: __conv.settlement_days(),
                        settlement_calendar_id: match __conv {
                            finstack_quant_valuations_fixed_income::BondConvention::UsTreasury
                            | finstack_quant_valuations_fixed_income::BondConvention::UsAgency => {
                                Some("ficc_gsd".into())
                            }
                            _ => None,
                        },
                        ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                        ex_coupon_after_record: __conv
                            == finstack_quant_valuations_fixed_income::BondConvention::UkGilt,
                        ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                    },
                )
                .build()
        })
    }
    .expect("gilt");
    gilt.metric_pricing_overrides.theta_period = Some(Tenor::parse("1W").expect("1W"));
    let curve = DiscountCurve::builder("GBP-SONIA")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.8)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    (gilt, MarketContext::new().insert(curve).expect("market"))
}

fn one_week_gilt_theta(as_of: finstack_quant_core::dates::Date) -> f64 {
    let (gilt, market) = ex_coupon_gilt_and_market(as_of);
    gilt.price_with_metrics(&market, as_of, &[MetricId::Theta], Default::default())
        .expect("theta")
        .get_measures()["theta"]
}

#[test]
fn theta_across_the_ex_date_counts_the_coupon_the_holder_is_entitled_to() {
    // 2025-01-20 -> 2025-01-27 crosses the ex-date (23 Jan) but not the
    // payment (31 Jan). The holder on 20 Jan keeps the coupon: it leaves PV
    // on 23 Jan as a receivable, so it is period cash of this window.
    //   PV(20 Jan) = 2mm * df(11) + 102mm * df(192)   (cum: coupon in PV)
    //   PV(27 Jan) =                102mm * df(185)   (ex: coupon out of PV)
    //   theta = PV(27 Jan) - PV(20 Jan) + 2mm
    //         = 102mm * (df(185) - df(192)) + 2mm * (1 - df(11))  = 80,647.65
    // About one week of carry at ~4%; master gives about -1,919,352 (coupon lost).
    let expected = 80_647.649_616_408_8;
    let theta = one_week_gilt_theta(date!(2025 - 01 - 20));
    assert!(
        (theta - expected).abs() < 1e-4,
        "theta {theta}, expected {expected}"
    );
}

#[test]
fn theta_after_the_ex_date_does_not_count_the_coupon_again() {
    // 2025-01-27 -> 2025-02-03 contains the 31 Jan payment, but the coupon
    // was already ex on 27 Jan: neither PV holds it and it belongs to the
    // previous window, so it is not period cash here.
    //   theta = 102mm * (df(178) - df(185))  = 78,249.90
    // Master adds the +2mm payment.
    let expected = 78_249.895_632_752_86;
    let theta = one_week_gilt_theta(date!(2025 - 01 - 27));
    assert!(
        (theta - expected).abs() < 1e-4,
        "theta {theta}, expected {expected}"
    );
}
