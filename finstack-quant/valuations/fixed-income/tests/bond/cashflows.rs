//! Bond cashflow generation tests.
//!
//! Tests cashflow generation for:
//! - Fixed-rate bonds
//! - Floating-rate bonds (FRNs)
//! - Amortizing bonds
//! - Custom cashflow schedules
//! - PIK and step-up structures

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::AmortizationSpec;
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
use rust_decimal::Decimal;
use time::macros::date;

fn create_test_curves(base_date: Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.3125, 0.984448367063912),
            (0.625, 0.969043949595689),
            (0.9375, 0.953787428992179),
            (1.25, 0.938679432969625),
            (1.5625, 0.923720536165525),
            (1.875, 0.908911260756709),
            (2.1875, 0.894252077092993),
            (2.5, 0.879743404345819),
            (2.8125, 0.865385611171243),
            (3.125, 0.851179016386663),
            (3.4375, 0.837123889660674),
            (3.75, 0.823220452215424),
            (4.0625, 0.809468877540873),
            (4.375, 0.795869292120328),
            (4.6875, 0.782421776166658),
            (5.0, 0.769126364368571),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

#[test]
fn test_fixed_rate_cashflows() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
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
                .id("FIXED_CF".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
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

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // Should have coupons + principal
    assert!(!flows.is_empty());

    // All flows on or after as_of (signed canonical schedule includes issue-date flows)
    for (date, _amount) in &flows {
        assert!(*date >= as_of);
    }

    // Last flow should include principal
    let last_flow = flows.last().unwrap();
    assert!(last_flow.1.amount() > 30.0); // Coupon + principal
}

#[test]
fn test_cashflow_dates_alignment() {
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2030 - 01 - 15);

    let bond = {
        let __issue = as_of;
        let __maturity = maturity;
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
                .id("CF_DATES".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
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

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // Verify dates are in chronological order (allowing for same-date flows)
    for i in 1..flows.len() {
        assert!(
            flows[i].0 >= flows[i - 1].0,
            "Flows should be in chronological order: flow[{}]={:?} < flow[{}]={:?}",
            i,
            flows[i].0,
            i - 1,
            flows[i - 1].0
        );
    }

    // Last flow should be at or before maturity
    assert!(flows.last().unwrap().0 <= maturity);
}

#[test]
fn test_quarterly_coupon_frequency() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);

    let bond = Bond::builder()
        .id("QUARTERLY".into())
        .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.04, Tenor::quarterly(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // 1 year = 4 quarters + principal + initial negative notional
    assert_eq!(flows.len(), 6);
}

#[test]
fn test_floating_rate_cashflows() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let bond = Bond::builder()
        .id("FRN".into())
        .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::floating(
                CurveId::new("USD-SOFR-3M"),
                150.0,
                Tenor::quarterly(),
                DayCount::Act360,
                Some(0),
            )
            .expect("finite test rate"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .unwrap();

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // Should have floating coupons + principal
    assert!(!flows.is_empty());

    // Signed canonical schedule: coupon flows are positive, initial notional is negative
    let positive_count = flows.iter().filter(|(_, a)| a.amount() > 0.0).count();
    assert!(positive_count > 0, "Should have positive coupon flows");
}

#[test]
fn test_amortizing_bond_linear() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let bond = Bond::builder()
        .id("AMORT_LINEAR".into())
        .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::amortizing(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
            AmortizationSpec::LinearTo {
                final_notional: Money::new(400.0, Currency::USD).expect("valid money fixture"),
            },
        ))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // Should have cashflows (coupons + amortization + redemption)
    assert!(!flows.is_empty(), "Amortizing bond should have cashflows");

    // Signed canonical schedule includes both positive flows (coupons,
    // amortization, redemption) and a negative initial notional.
    let positive_count = flows.iter().filter(|(_, a)| a.amount() > 0.0).count();
    assert!(
        positive_count > 0,
        "Amortizing bond should have positive coupon/amortization flows"
    );

    assert!(flows.iter().all(|(_, amount)| amount.amount().is_finite()));
}

#[test]
fn test_custom_cashflows_from_schedule() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    // Build custom step-up schedule
    let step1 = date!(2026 - 01 - 01);
    let params = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Act365F,
        business_day_convention: BusinessDayConvention::Following,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions");

    let custom_schedule = CashFlowSchedule::builder()
        .principal(
            Money::new(1000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .step_up_cf(finstack_quant_cashflows::builder::StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: Decimal::new(4, 2),
            step_schedule: vec![(step1, Decimal::new(6, 2))],
            schedule: params,
        })
        .expect("valid step up cf")
        .build(None, None)
        .unwrap();

    let bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = custom_schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides = match Some(98.0) {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        finstack_quant_valuations_fixed_income::bond::Bond::builder()
            .id("CUSTOM".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations_fixed_income::bond::CashflowSpec::custom_with_conventions(__schedule, __spec.try_schedule().cloned().expect("schedule")))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)

            .build()
    })
}
    .unwrap();

    let curves = create_test_curves(issue);
    let flows = bond.get_settlements(&curves, issue, issue, true).unwrap();

    // Should use custom cashflows
    assert!(!flows.is_empty());
}

#[test]
fn test_pik_cashflows() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    // Build PIK toggle schedule
    let custom_schedule = CashFlowSchedule::builder()
        .principal(
            Money::new(1000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Pik,
            rate: rust_decimal::Decimal::try_from(0.08).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),

                    day_count: DayCount::Act365F,

                    business_day_convention: BusinessDayConvention::Following,

                    calendar_id: Some("weekends_only".into()),

                    stub: StubKind::None,

                    grid: finstack_quant_core::dates::GridMode::Natural,

                    payment_lag_days: 0,

                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .unwrap();

    let bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = custom_schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides = match None {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        finstack_quant_valuations_fixed_income::bond::Bond::builder()
            .id("PIK".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations_fixed_income::bond::CashflowSpec::custom_with_conventions(__schedule, __spec.try_schedule().cloned().expect("schedule")))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)

            .build()
    })
}
    .unwrap();

    let curves = create_test_curves(issue);
    let schedule = bond.cashflow_schedule(&curves, issue).unwrap();

    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == finstack_quant_core::cashflow::CFKind::Pik),
        "canonical schedules must retain PIK for accrued interest and balance replay"
    );
    let settlements = bond.get_settlements(&curves, issue, issue, true).unwrap();
    assert_eq!(settlements.len(), 2, "PIK is not settlement cash");
    assert_eq!(settlements[0].1.amount(), -1000.0);
    assert!(settlements[1].1.amount() > 1000.0);
    assert_eq!(
        finstack_quant_cashflows::accrual::accrued_interest(
            &schedule,
            date!(2025 - 04 - 01),
            finstack_quant_core::currency::Currency::USD,
            &[],
        )
        .unwrap()
        .amount(),
        0.0,
        "default accrual excludes PIK"
    );
}

#[test]
fn test_cashflows_for_matured_bond() {
    let as_of = date!(2025 - 01 - 01);
    let issue = date!(2020 - 01 - 01);
    let maturity = date!(2024 - 01 - 01); // Already matured

    let bond = {
        let __issue = issue;
        let __maturity = maturity;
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
                .id("MATURED".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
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

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // The cashflow builder generates all flows from issue to maturity.
    // The CashflowProvider trait's dated_cashflows path filters to future holder-view flows.
    // However, the builder itself may still include all historical flows.
    // What matters is that when pricing, only future flows are used.

    // Verify no flows are after the maturity date
    for (date, _) in &flows {
        assert!(*date <= maturity, "No flows should be after maturity");
    }
}

#[test]
fn test_cashflows_with_short_front_stub() {
    let as_of = date!(2025 - 01 - 15); // Mid-month start
    let maturity = date!(2027 - 01 - 01);

    use finstack_quant_cashflows::builder::CouponType;
    let bond = Bond::builder()
        .id("STUB_SHORT".into())
        .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),

                    day_count: DayCount::Act365F,

                    business_day_convention: BusinessDayConvention::Following,

                    calendar_id: Some("weekends_only".into()),

                    stub: StubKind::ShortFront,

                    grid: finstack_quant_core::dates::GridMode::Natural,

                    payment_lag_days: 0,

                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        }))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // Should generate cashflows with stub handling
    assert!(!flows.is_empty());

    // All flows on or after issue date (signed canonical schedule)
    for (date, _) in &flows {
        assert!(*date >= as_of, "All flows should be on or after issue");
    }

    // Should have multiple payment dates through to maturity
    assert!(flows.len() > 1, "Should have multiple cashflows");
}

#[test]
fn test_zero_coupon_cashflows() {
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2030 - 01 - 15);

    let bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.0).expect("valid rate fixture");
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
                .id("ZERO".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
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

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // Zero coupon bond: only principal at maturity
    // The schedule builder may still generate coupon periods but with 0 amounts
    // Or it may optimize to just the redemption
    assert!(!flows.is_empty());

    // Last flow should be the principal
    let last_flow = flows.last().unwrap();
    assert_eq!(last_flow.0, maturity);
    assert!(last_flow.1.amount() > 0.0);
}

#[test]
fn half_and_double_sized_bullets_rebuild_coupons_and_principal() {
    let issue = date!(2025 - 01 - 15);
    let maturity = date!(2026 - 01 - 15);
    let market = MarketContext::new();

    // Contractual USD amounts for two equal half-year coupons at 6%.
    for (par, coupon) in [
        (100_i64, 3_i64),
        (1_000, 30),
        (1_000_000, 30_000),
        (10_000_000, 300_000),
        (50_000_000, 1_500_000),
        (200_000_000, 6_000_000),
    ] {
        let notional = Money::from((par, Currency::USD));
        let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_percent(6.0).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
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
        finstack_quant_valuations_fixed_income::bond::Bond::builder()
            .id("SIZED-BULLET".into())
            .notional(notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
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
        let schedule = bond.cashflow_schedule(&market, issue).unwrap();
        let coupons: Vec<_> = schedule.coupons().map(|flow| flow.get_amount()).collect();
        assert_eq!(coupons, vec![Money::from((coupon, Currency::USD)); 2]);
        let redemption = schedule
            .get_flows()
            .iter()
            .find(|row| {
                row.get_date() == maturity
                    && row.get_kind() == finstack_quant_core::cashflow::CFKind::Notional
            })
            .expect("bullet redemption");
        assert_eq!(redemption.get_amount(), notional);
        assert_eq!(
            redemption.get_principal_delta(),
            Some(notional.checked_neg())
        );
        assert_eq!(
            schedule.outstanding_at_dates(&[issue, maturity]).unwrap(),
            [notional, Money::zero(Currency::USD)]
        );
    }
}

#[test]
fn test_cashflow_schedule_fixed() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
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
                .id("FULL_SCHED".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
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

    let curves = create_test_curves(as_of);
    let full_schedule = bond.cashflow_schedule(&curves, as_of).unwrap();

    // Should have flows with CFKind metadata
    assert!(!full_schedule.get_flows().is_empty());
    assert_eq!(
        full_schedule
            .get_opening()
            .expect("tracked principal")
            .balance
            .amount(),
        1000.0
    );
}

#[test]
fn test_cashflow_schedule_floating() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let bond = Bond::builder()
        .id("FULL_FRN".into())
        .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::floating(
                CurveId::new("USD-SOFR-3M"),
                100.0,
                Tenor::quarterly(),
                DayCount::Act360,
                Some(0),
            )
            .expect("finite test rate"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .unwrap();

    let curves = create_test_curves(as_of);
    let full_schedule = bond.cashflow_schedule(&curves, as_of).unwrap();

    assert!(!full_schedule.get_flows().is_empty());
}

#[test]
fn test_cashflows_day_count_conventions() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let day_counts = vec![
        DayCount::Thirty360,
        DayCount::Act360,
        DayCount::Act365F,
        DayCount::ActAct,
    ];

    for day_count in day_counts {
        let bond = Bond::builder()
            .id(format!("DC_{:?}", day_count).into())
            .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(as_of)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::semi_annual(), day_count)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .build()
            .unwrap();

        let curves = create_test_curves(as_of);
        let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

        // All day count conventions should produce valid cashflows
        assert!(!flows.is_empty());
    }
}

#[test]
fn test_amortizing_full_redemption() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let bond = Bond::builder()
        .id("AMORT_FULL".into())
        .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::amortizing(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
            AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            },
        ))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();

    let curves = create_test_curves(as_of);
    let flows = bond.get_settlements(&curves, as_of, as_of, true).unwrap();

    // Should have amortization flows throughout
    assert!(!flows.is_empty());
}

/// Tests Act/Act ISMA day count with semi-annual frequency.
///
/// Market standard: ICMA Rule 251 requires frequency context for Act/Act ISMA.
/// For a full semi-annual coupon period, accrual should equal 0.5 (6 months / 12 months).
#[test]
fn test_actact_isma_daycount_context() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01); // Exactly 2 years

    let bond = Bond::builder()
        .id("ACTACT_ISMA".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::try_from(0.06).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    // 6% coupon
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::ActActIsma,
                    // ISMA convention requires frequency context
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        }))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();

    let curves = create_test_curves(issue);
    let full_schedule = bond.cashflow_schedule(&curves, issue).unwrap();

    // Find coupon flows (exclude principal redemption)
    let coupon_flows: Vec<_> = full_schedule
        .get_flows()
        .iter()
        .filter(|cf| {
            matches!(
                cf.get_kind(),
                finstack_quant_core::cashflow::CFKind::Fixed
                    | finstack_quant_core::cashflow::CFKind::Stub
            )
        })
        .collect();

    // Should have 4 semi-annual coupons across 2 years
    assert_eq!(
        coupon_flows.len(),
        4,
        "Expected 4 semi-annual coupons, got {}",
        coupon_flows.len()
    );

    // Each full coupon period should have accrual_factor = 0.5 year fraction
    // Act/Act ISMA with semi-annual frequency returns 0.5 for a full 6-month period
    // (This validates that DayCountContext with frequency is being used correctly)
    for cf in &coupon_flows {
        // For Act/Act ISMA with semi-annual frequency, a full coupon period
        // should have accrual_factor = 0.5 (6 months / 12 months = 0.5 year)
        let expected_accrual = 0.5; // Half year for semi-annual
        let tolerance = 1e-10; // Very tight tolerance for determinism

        assert!(
            (cf.get_accrual_factor() - expected_accrual).abs() < tolerance,
            "Act/Act ISMA accrual factor mismatch: got {}, expected {} ± {}",
            cf.get_accrual_factor(),
            expected_accrual,
            tolerance
        );

        // Expected coupon = notional * rate * accrual_factor
        // = 1,000,000 * 0.06 * 0.5 = 30,000 per semi-annual period
        let expected_coupon = 30_000.0;
        assert!(
            (cf.get_amount().amount() - expected_coupon).abs() < 0.01,
            "Coupon amount mismatch: got {}, expected {}",
            cf.get_amount().amount(),
            expected_coupon
        );
    }
}

/// Tests Bus/252 day count with calendar context.
///
/// Market standard: Bus/252 requires calendar-aware business day counting.
/// Accrual = (business days between dates) / 252
#[test]
fn test_bus252_daycount_with_calendar() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01); // 1 year

    let bond = Bond::builder()
        .id("BUS252".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    // 5% coupon
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Bus252,
                    // Requires calendar context
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: Some("USNY".into()),
                    // New York calendar
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        }))
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();

    let curves = create_test_curves(issue);
    let full_schedule = bond.cashflow_schedule(&curves, issue).unwrap();

    // Find coupon flows
    let coupon_flows: Vec<_> = full_schedule
        .get_flows()
        .iter()
        .filter(|cf| {
            matches!(
                cf.get_kind(),
                finstack_quant_core::cashflow::CFKind::Fixed
                    | finstack_quant_core::cashflow::CFKind::Stub
            )
        })
        .collect();

    // Should have 4 quarterly coupons across 1 year
    assert_eq!(
        coupon_flows.len(),
        4,
        "Expected 4 quarterly coupons, got {}",
        coupon_flows.len()
    );

    // For Bus/252, each accrual factor should be (business_days / 252)
    // We can't predict exact values without simulating the calendar,
    // but we can verify:
    // 1. All accrual factors are positive and reasonable
    // 2. The calendar context is being used (not default which would error)
    for cf in &coupon_flows {
        // Business days in a quarter: roughly 63 days (252/4)
        // So accrual should be around 0.25, but varies by actual business days
        assert!(
            cf.get_accrual_factor() > 0.0 && cf.get_accrual_factor() < 0.35,
            "Bus/252 accrual factor out of reasonable range: {}",
            cf.get_accrual_factor()
        );

        // Coupon should be positive and finite
        assert!(
            cf.get_amount().amount() > 0.0 && cf.get_amount().amount().is_finite(),
            "Coupon amount invalid: {}",
            cf.get_amount().amount()
        );
    }

    // Four quarterly fractions must each cover at least an eighth of a year.
    assert!(
        coupon_flows
            .iter()
            .all(|cf| cf.get_accrual_factor() > 0.125)
    );
}
