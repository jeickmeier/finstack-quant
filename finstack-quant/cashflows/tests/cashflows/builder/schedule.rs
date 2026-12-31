//! Tests for cashflow schedule generation and computation.
//!
//! This module covers:
//! - Schedule generation with various amortization schemes
//! - Flow ordering within dates
//! - Stub period detection
//! - Outstanding balance tracking
//! - PV/NPV calculations
//! - Day count conventions in schedule context
//!
//! # Tolerance Conventions
//!
//! - `RATE_TOLERANCE` (1e-10): For rate/factor comparisons
//! - `FACTOR_TOLERANCE` (1e-12): For year fractions
//! - `financial_tolerance(notional)`: For money amounts

use crate::helpers::financial_tolerance;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, FloatingLegCompounding, PrincipalExchange,
};
use finstack_quant_cashflows::builder::{
    CouponType, FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingRateSpec,
    OvernightIndexConstraintApplication,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::term_structures::DiscountCurve as CoreDiscCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use time::Month;
use time::macros::date;

#[test]
fn linear_vs_step_parity() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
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
    };

    let init = Money::new(1_000.0, Currency::USD).expect("valid money fixture");

    let mut b1 = CashFlowSchedule::builder();
    let _ = b1
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        })
        .expect("valid amortization")
        .fixed_cf(fixed.clone())
        .expect("valid fixed cf");
    let s1 = b1.build(None, None).unwrap();

    // Four equal USD 250 installments on the contractual quarterly dates.
    let pairs = vec![
        (date!(2025 - 04 - 15), Money::from((750_i64, Currency::USD))),
        (date!(2025 - 07 - 15), Money::from((500_i64, Currency::USD))),
        (date!(2025 - 10 - 15), Money::from((250_i64, Currency::USD))),
        (maturity, Money::zero(Currency::USD)),
    ];
    let mut b2 = CashFlowSchedule::builder();
    let _ = b2
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::StepRemaining { schedule: pairs })
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let s2 = b2.build(None, None).unwrap();

    // ACT/365F coupons on the opening balances of 1000, 750, 500, 250.
    let ledger = [
        (issue, CFKind::Notional, -1000.0),
        (date!(2025 - 04 - 15), CFKind::Fixed, 12.32876712328767),
        (date!(2025 - 04 - 15), CFKind::Amortization, 250.0),
        (date!(2025 - 07 - 15), CFKind::Fixed, 9.349315068493151),
        (date!(2025 - 07 - 15), CFKind::Amortization, 250.0),
        (date!(2025 - 10 - 15), CFKind::Fixed, 6.301369863013699),
        (date!(2025 - 10 - 15), CFKind::Amortization, 250.0),
        (maturity, CFKind::Fixed, 3.1506849315068495),
        (maturity, CFKind::Amortization, 250.0),
    ];
    for schedule in [&s1, &s2] {
        assert_eq!(schedule.get_flows().len(), ledger.len());
        for (row, (day, kind, cash)) in schedule.get_flows().iter().zip(ledger) {
            assert_eq!((row.get_date(), row.get_kind()), (day, kind));
            assert!((row.get_amount().amount() - cash).abs() < 1e-10);
        }
    }
    for (a, b) in s1.get_flows().iter().zip(s2.get_flows().iter()) {
        assert_eq!(a.get_date(), b.get_date());
        assert_eq!(a.get_kind(), b.get_kind());
        assert!(
            (a.get_amount().amount() - b.get_amount().amount()).abs()
                < financial_tolerance(init.amount()),
            "Flow amounts should match: {} vs {}",
            a.get_amount().amount(),
            b.get_amount().amount()
        );
    }
}

#[test]
fn pik_capitalization_increases_outstanding() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000.0, Currency::USD).expect("valid money fixture");

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Pik,
        rate: Decimal::try_from(0.10).expect("valid"),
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
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let s = b.build(None, None).unwrap();
    let path = s.outstanding_by_date().unwrap();
    let last_before = path
        .iter()
        .rev()
        .find(|(d, _)| *d < maturity)
        .unwrap()
        .1
        .amount();
    assert!((last_before - 1049.5890410958905).abs() < 1e-10);
}

#[test]
fn linear_amortization_spans_fixed_to_float_cadences() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let switch = Date::from_calendar_date(2025, Month::July, 1).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    let init = Money::new(1_200.0, Currency::USD).expect("valid money fixture");

    let monthly_fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };
    let quarterly_float = FloatingCouponSpec {
        coupon_type: CouponType::Cash,
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: Decimal::try_from(200.0).expect("valid"),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        },
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        })
        .expect("valid amortization")
        .fixed_to_float(switch, monthly_fixed, quarterly_float)
        .expect("valid fixed to float");
    let schedule = builder
        .build(
            Some(&super::zero_index_market(issue, "USD-SOFR-3M")),
            Some(issue),
        )
        .unwrap();

    let amortization_dates: Vec<Date> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Amortization)
        .map(|flow| flow.get_date())
        .collect();

    assert_eq!(amortization_dates.len(), 8); // six monthly + two quarterly periods
    assert!(amortization_dates.contains(&maturity));
    assert!(
        amortization_dates.contains(&Date::from_calendar_date(2025, Month::October, 1).unwrap())
    );
    for flow in schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Amortization)
    {
        assert!((flow.get_amount().amount() - 150.0).abs() < 1e-10);
    }
}

/// A mid-horizon fixed-to-float conversion starts a fresh schedule at
/// `switch` (short-front stub) rather than continuing the pre-switch roll.
#[test]
fn fixed_to_float_window_has_fresh_front_stub_at_switch() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    // Monday 21 April is a SOFR publication day. Zero lag keeps that exact switch date.
    let switch = Date::from_calendar_date(2025, Month::April, 21).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let quarterly = finstack_quant_cashflows::builder::ScheduleParams::new(
        finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortFront,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        },
    )
    .expect("valid schedule conventions");
    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: quarterly.clone(),
    };
    let floating = FloatingCouponSpec {
        coupon_type: CouponType::Cash,
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: Decimal::try_from(0.0).expect("valid"),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        },
        schedule: quarterly,
    };

    let market = super::zero_index_market(issue, "USD-SOFR-3M");
    let build = |switch_date| {
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .fixed_to_float(switch_date, fixed.clone(), floating.clone())
            .expect("valid fixed to float");
        builder.build(Some(&market), Some(issue))
    };
    let sunday = Date::from_calendar_date(2025, Month::April, 20).unwrap();
    let error = build(sunday).expect_err("zero lag cannot move the switch fixing to Monday");
    assert!(error.to_string().contains("no publication on 2025-04-20"));
    let schedule = build(switch).expect("fixed-to-float schedule");

    let first_float = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("post-switch coupon");
    let accrual = first_float
        .get_accrual()
        .as_ref()
        .expect("float coupon accrual");
    assert_eq!(
        accrual.get_start(),
        switch,
        "float window must start a fresh schedule at switch, not continue the Jan-15 roll"
    );
    let continued_roll = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    assert_ne!(
        accrual.get_start(),
        continued_roll,
        "must not continue the pre-switch quarterly roll"
    );
    assert_eq!(first_float.get_reset_date(), Some(switch));
    assert_eq!(
        accrual.get_end(),
        Date::from_calendar_date(2025, Month::July, 15).unwrap()
    );
    // 85 actual days in the short front stub on ACT/360.
    assert!((first_float.get_accrual_factor() - 0.2361111111111111).abs() < 1e-15);
}

#[test]
fn ordering_invariants_within_date() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();
    let init = Money::new(1_000.0, Currency::USD).expect("valid money fixture");
    let fixed = FixedCouponSpec {
        coupon_type: CouponType::split(Decimal::try_from(0.5).expect("valid")).expect("cash share"),
        rate: Decimal::try_from(0.10).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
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
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
            fraction: Decimal::new(25, 2),
        })
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let s = b.build(None, None).unwrap();

    // Same-date order: Fixed/Stub -> Amortization -> PIK -> Notional
    let first = date!(2025 - 04 - 15);
    assert_eq!(
        s.get_flows()
            .iter()
            .map(|cf| (cf.get_date(), cf.get_kind()))
            .collect::<Vec<_>>(),
        [
            (issue, CFKind::Notional),
            (first, CFKind::Fixed),
            (first, CFKind::Amortization),
            (first, CFKind::Pik),
            (maturity, CFKind::Fixed),
            (maturity, CFKind::Amortization),
            (maturity, CFKind::Pik),
            (maturity, CFKind::Notional),
        ]
    );
}

#[test]
fn fixed_schedule_npv_equals_sum_cashflows() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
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
    };

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = b.build(None, None).unwrap();

    // Flat DF=1.0: NPV equals strictly-future cash; issue funding is already settled.
    // Flat knots are not monotonically decreasing, so allow_non_monotonic is required.
    let curve = CoreDiscCurve::flat("USD-OIS", issue, 0.0, DayCount::Act365F).unwrap();

    let pv = finstack_quant_core::cashflow::npv(
        &curve,
        curve.base_date(),
        &schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        false,
    )
    .unwrap();

    // One ACT/365F year at 5% on USD 1m, excluding the issue exchange.
    let expected = 1_050_000.0;
    assert!(
        (pv.amount() - expected).abs() < financial_tolerance(init.amount()),
        "PV should equal sum of cashflows: {} vs {}",
        pv.amount(),
        expected
    );
}

#[test]
fn detects_stub_periods() {
    let issue = Date::from_calendar_date(2025, Month::January, 10).unwrap(); // irregular
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.04).expect("valid"),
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
    };

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = b.build(None, None).unwrap();

    let coupon_flows: Vec<&CashFlow> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed || cf.get_kind() == CFKind::Stub)
        .collect();

    let has_stub = coupon_flows.iter().any(|cf| cf.get_kind() == CFKind::Stub);
    assert!(
        has_stub,
        "Should detect stub period with irregular start date"
    );

    // Only the genuinely irregular short-front period is labeled Stub; the
    // remaining regular periods (including the last) stay Fixed.
    let stub_count = coupon_flows
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Stub)
        .count();
    assert_eq!(stub_count, 1, "exactly one genuine stub period expected");
    let earliest = coupon_flows
        .iter()
        .min_by_key(|cf| cf.get_date())
        .expect("coupons present");
    assert_eq!(
        earliest.get_kind(),
        CFKind::Stub,
        "the short-front stub coupon must be labeled Stub"
    );
}

/// Negative-rate fixed coupons must emit (negative cash amounts), not be
/// silently dropped — matching the floating path's behavior.
#[test]
fn negative_rate_fixed_coupons_are_emitted() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(-0.005).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                // -0.5% (negative-rate regime)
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
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = b.build(None, None).unwrap();

    let coupons: Vec<&CashFlow> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed)
        .collect();
    assert_eq!(coupons.len(), 2, "negative-rate coupons must be emitted");
    for cf in &coupons {
        assert!(
            cf.get_amount().amount() < 0.0,
            "negative-rate coupon should carry a negative amount, got {}",
            cf.get_amount().amount()
        );
        assert_eq!(cf.get_rate(), Some(-0.005));
    }
}

/// Unknown (typo'd) fields in nested specs must be rejected, not silently
/// defaulted.
#[test]
fn floating_rate_spec_rejects_unknown_fields() {
    let json = r#"{
        "index_id": "USD-SOFR-3M", "forward_curve_id": "USD-SOFR-3M",
        "spred_bp": "200",
        "gearing": "1", "gearing_includes_spread": true, "reset_lag_days": 2, "compounding": "simple",
        "day_count": "act_360",
        "calendar_id": "weekends_only",
        "spread_bp": "200"
    }"#;

    let err =
        serde_json::from_str::<FloatingRateSpec>(json).expect_err("typo'd field must be rejected");
    assert!(
        err.to_string().contains("spred_bp"),
        "error should name the unknown field: {err}"
    );
}

/// Retired field names remain rejected alongside other unknown fields.
#[test]
fn floating_rate_spec_rejects_floor_bp_alias() {
    let json = r#"{
        "index_id": "USD-SOFR-3M", "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "200",
        "floor_bp": "0",
        "gearing": "1", "gearing_includes_spread": true, "reset_lag_days": 2, "compounding": "simple"
    }"#;

    let error = serde_json::from_str::<FloatingRateSpec>(json)
        .expect_err("retired floor_bp field must be rejected");
    assert!(error.to_string().contains("floor_bp"));
}

#[test]
fn outstanding_by_date_dedup_and_values() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();
    let init = Money::new(10_000.0, Currency::USD).expect("valid money fixture");

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::split(Decimal::try_from(0.5).expect("valid")).expect("cash share"),
        rate: Decimal::try_from(0.12).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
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
    };

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
            fraction: Decimal::new(25, 2),
        })
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let s = b.build(None, None).unwrap();

    let end_by_date = s.outstanding_by_date().unwrap();

    // First quarter has 90 ACT/365F days of 6% capitalization and a
    // USD 2,500 repayment. Maturity settles the residual principal.
    let ledger = [
        (issue, 10_000.0),
        (date!(2025 - 04 - 15), 7647.945205479452),
        (maturity, 0.0),
    ];
    assert_eq!(end_by_date.len(), ledger.len());
    for ((day, balance), (expected_day, expected_amount)) in end_by_date.iter().zip(ledger) {
        assert_eq!(*day, expected_day);
        assert!((balance.amount() - expected_amount).abs() < 1e-10);
    }
}

#[test]
fn outstanding_by_date_includes_prepayment() {
    let prepay_date = Date::from_calendar_date(2025, Month::March, 15).unwrap();
    let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        vec![{
            let cash = Money::new(250.0, Currency::USD).expect("valid money fixture");
            CashFlowParams::new(prepay_date, None, cash, CFKind::PrePayment, 0.0, None)
                .with_principal(Money::from((-250_i64, Currency::USD)), prepay_date)
                .build()
                .expect("valid cashflow")
        }],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: prepay_date,
            balance: finstack_quant_core::money::Money::new(1_000.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: prepay_date,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta {
            issue_date: Some(prepay_date),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");

    let outstanding = schedule.outstanding_by_date().unwrap();
    assert_eq!(outstanding.len(), 1, "expected one dated balance snapshot");
    assert!(
        (outstanding[0].1.amount() - 750.0).abs() < 1e-10,
        "prepayment should reduce outstanding from 1000 to 750, got {}",
        outstanding[0].1.amount()
    );
}

#[test]
fn outstanding_by_date_includes_defaulted_notional() {
    let default_date = Date::from_calendar_date(2025, Month::March, 15).unwrap();
    let recovery_date = Date::from_calendar_date(2025, Month::September, 15).unwrap();
    let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        vec![
            // A noncash write-down: zero cash and an explicit balance decrease.
            CashFlowParams::new(
                default_date,
                None,
                Money::zero(Currency::USD),
                CFKind::DefaultedNotional,
                0.0,
                None,
            )
            .with_principal(
                Money::new(-300.0, Currency::USD).expect("valid money fixture"),
                default_date,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                recovery_date,
                None,
                Money::new(120.0, Currency::USD).expect("valid money fixture"),
                CFKind::Recovery,
                0.0,
                None,
            )
            .build()
            .expect("valid cashflow"),
        ],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: default_date,
            balance: finstack_quant_core::money::Money::new(1_000.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: recovery_date,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta {
            issue_date: Some(default_date),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");

    // Only principal rows replay: the recovery cash has no balance date
    // (record CORE-CONVENTIONS-015 #6, #11).
    let outstanding = schedule.outstanding_by_date().unwrap();
    assert_eq!(outstanding.len(), 1, "only the default moves principal");
    assert!(
        (outstanding[0].1.amount() - 700.0).abs() < 1e-10,
        "defaulted notional should reduce outstanding from 1000 to 700, got {}",
        outstanding[0].1.amount()
    );
    let at_recovery = schedule.outstanding_at_dates(&[recovery_date]).unwrap();
    assert!(
        (at_recovery[0].amount() - 700.0).abs() < 1e-10,
        "recovery should not restore outstanding, got {}",
        at_recovery[0].amount()
    );
}

#[test]
fn builder_created_schedule_sets_issue_date_for_outstanding_by_date() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();
    let init = Money::new(10_000.0, Currency::USD).expect("valid money fixture");
    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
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
    };

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = builder.build(None, None).unwrap();

    assert_eq!(schedule.get_meta().issue_date, Some(issue));
    assert!(schedule.outstanding_by_date().is_ok());
}

#[test]
fn outstanding_by_date_replays_explicit_deltas_without_an_issue_date() {
    let prepay_date = Date::from_calendar_date(2025, Month::March, 15).unwrap();
    let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        vec![{
            let cash = Money::new(250.0, Currency::USD).expect("valid money fixture");
            CashFlowParams::new(prepay_date, None, cash, CFKind::PrePayment, 0.0, None)
                .with_principal(Money::from((-250_i64, Currency::USD)), prepay_date)
                .build()
                .expect("valid cashflow")
        }],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: prepay_date,
            balance: finstack_quant_core::money::Money::new(1_000.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: prepay_date,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("valid schedule fixture");

    // Explicit deltas need no issue date to find a funding row
    // (record CORE-CONVENTIONS-015 #4, #5).
    let path = schedule.outstanding_by_date().expect("explicit replay");
    assert_eq!(path.len(), 1);
    assert_eq!(path[0].0, prepay_date);
    assert_eq!(path[0].1.amount(), 750.0);
}

#[test]
fn fixed_fee_on_issue_date_is_emitted() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fee(FeeSpec::Fixed {
            date: issue,
            amount: Money::new(12_500.0, Currency::USD).expect("valid money fixture"),
        })
        .expect("valid fee");

    let schedule = builder.build(None, None).unwrap();
    let fees: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fee)
        .collect();

    assert_eq!(fees.len(), 1, "expected exactly one issue-date fixed fee");
    assert_eq!(fees[0].get_date(), issue);
    assert!(
        (fees[0].get_amount().amount() - 12_500.0).abs() < 1e-10,
        "issue-date fixed fee amount should be preserved"
    );
}

#[test]
fn schedule_errors_on_unknown_calendar() {
    let error = finstack_quant_cashflows::builder::ScheduleParams::new(
        finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("UNKNOWN_CALENDAR_XYZ".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        },
    )
    .expect_err("calendar must resolve before publishing conventions");
    assert!(error.to_string().contains("UNKNOWN_CALENDAR_XYZ"));
}

#[test]
fn stub_period_thirty360_produces_proportional_accrual() {
    // Market convention: 30/360 treats each month as 30 days and each year as 360 days
    let issue = Date::from_calendar_date(2025, Month::February, 10).unwrap(); // Irregular start (10th)
    let maturity = Date::from_calendar_date(2026, Month::February, 15).unwrap(); // Regular end (15th)

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.06).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = b.build(None, None).unwrap();

    let coupon_flows: Vec<&CashFlow> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed || cf.get_kind() == CFKind::Stub)
        .collect();

    // Five 30/360 days followed by two regular half-years at 6%.
    let expected = [
        (
            date!(2025 - 02 - 17),
            CFKind::Stub,
            0.013888888888888888,
            833.3333333333334,
        ),
        (date!(2025 - 08 - 15), CFKind::Fixed, 0.5, 30_000.0),
        (date!(2026 - 02 - 16), CFKind::Fixed, 0.5, 30_000.0),
    ];
    assert_eq!(coupon_flows.len(), expected.len());
    for (coupon, (day, kind, fraction, cash)) in coupon_flows.iter().zip(expected) {
        assert_eq!((coupon.get_date(), coupon.get_kind()), (day, kind));
        assert!((coupon.get_accrual_factor() - fraction).abs() < 1e-12);
        assert!((coupon.get_amount().amount() - cash).abs() < 1e-8);
    }
}

/// Coupon amounts with known expected values
///
/// Verifies that:
/// - Semi-annual 5% coupon on $1M = $25,000 (exactly)
/// - Day count fraction is applied correctly
#[test]
fn coupon_amount_fixed_values() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    // 5% semi-annual coupon on $1M notional
    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                // 30/360 gives exact 0.5 year fraction for 6 months
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = b.build(None, None).unwrap();

    let coupons: Vec<&CashFlow> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed)
        .collect();

    // A regular semi-annual one-year bullet emits exactly two Fixed coupons —
    // none mislabeled as Stub (otherwise the comparison loop below is vacuous).
    assert_eq!(
        coupons.len(),
        2,
        "expected 2 regular Fixed coupons, got {}",
        coupons.len()
    );
    assert!(
        !schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::Stub),
        "regular bullet schedule must not contain Stub coupons"
    );

    // Expected coupon: $1M * 5% * 0.5 = $25,000
    let expected_coupon = 25_000.0;

    for coupon in &coupons {
        assert!(
            (coupon.get_amount().amount() - expected_coupon).abs()
                < financial_tolerance(init.amount()),
            "Coupon amount should be ${:.2}, got ${:.2}",
            expected_coupon,
            coupon.get_amount().amount()
        );

        assert!(
            (coupon.get_accrual_factor() - 0.5).abs() < 1e-12,
            "Accrual factor should be ~0.5 for semi-annual, got {}",
            coupon.get_accrual_factor()
        );
    }

    let redemption: Vec<&CashFlow> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() > 0.0)
        .collect();

    assert_eq!(
        redemption.len(),
        1,
        "Should have exactly one redemption flow"
    );
    assert!(
        (redemption[0].get_amount().amount() - init.amount()).abs()
            < financial_tolerance(init.amount()),
        "Redemption should equal notional: expected ${:.2}, got ${:.2}",
        init.amount(),
        redemption[0].get_amount().amount()
    );
}

/// Invariant test: cashflow conservation for a par bullet bond.
///
/// For a fixed-rate bullet bond, the undiscounted sum of all principal
/// flows (initial funding + final redemption) should net to zero.
///
/// This test verifies that the schedule builder doesn't "leak" or
/// "manufacture" principal.
#[test]
fn cashflow_conservation_bond_principal() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let notional_amt = 1_000_000.0;

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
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
    };

    let init = Money::new(notional_amt, Currency::USD).expect("valid money fixture");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = b.build(None, None).unwrap();

    let principal: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Notional | CFKind::Amortization))
        .map(|cf| (cf.get_date(), cf.get_kind(), cf.get_amount().amount()))
        .collect();
    assert_eq!(
        principal,
        [
            (issue, CFKind::Notional, -1_000_000.0),
            (maturity, CFKind::Notional, 1_000_000.0)
        ]
    );
}

/// Invariant test: cashflow conservation for an amortizing bond.
///
/// For a linear amortizing bond, the sum of all amortization and notional
/// flows should net to zero (funding in = principal returned out).
#[test]
fn cashflow_conservation_amortizing_bond_principal() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2027, Month::January, 15).unwrap();
    let notional_amt = 1_000_000.0;

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.04).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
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
    };

    let init = Money::new(notional_amt, Currency::USD).expect("valid money fixture");
    let final_notional = Money::new(0.0, Currency::USD).expect("valid money fixture");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .fixed_cf(fixed)
        .expect("valid fixed cf")
        .amortization(AmortizationSpec::LinearTo { final_notional })
        .expect("valid amortization");
    let schedule = b.build(None, None).unwrap();

    let principal: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Notional | CFKind::Amortization))
        .map(|cf| (cf.get_date(), cf.get_kind(), cf.get_amount().amount()))
        .collect();
    assert_eq!(
        principal,
        [
            (issue, CFKind::Notional, -1_000_000.0),
            (date!(2025 - 04 - 15), CFKind::Amortization, 125_000.0),
            (date!(2025 - 07 - 15), CFKind::Amortization, 125_000.0),
            (date!(2025 - 10 - 15), CFKind::Amortization, 125_000.0),
            (date!(2026 - 01 - 15), CFKind::Amortization, 125_000.0),
            (date!(2026 - 04 - 15), CFKind::Amortization, 125_000.0),
            (date!(2026 - 07 - 15), CFKind::Amortization, 125_000.0),
            (date!(2026 - 10 - 15), CFKind::Amortization, 125_000.0),
            (date!(2027 - 01 - 15), CFKind::Amortization, 125_000.0)
        ]
    );
    for (date, balance) in schedule.outstanding_by_date().expect("outstanding path") {
        assert!(
            balance.amount() >= -financial_tolerance(notional_amt),
            "Outstanding balance went negative on {date}: {}",
            balance.amount()
        );
    }
}

/// Invariant test: PV01 relationship (higher rates = lower NPV)
#[test]
fn npv_decreases_with_higher_discount_rate() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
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
    };

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = b.build(None, None).unwrap();

    let build_curve = |half_year: f64, year: f64| {
        CoreDiscCurve::builder("USD-OIS")
            .base_date(issue)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (0.5, half_year), (1.0, year)])
            .interp(InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap()
    };

    let curve_3pct = build_curve(0.9851119396030626, 0.9704455335485082);
    let curve_5pct = build_curve(0.9753099120283326, 0.951229424500714);
    let curve_7pct = build_curve(0.9656054162575665, 0.9323938199059483);

    let npv_3pct = finstack_quant_core::cashflow::npv(
        &curve_3pct,
        curve_3pct.base_date(),
        &schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        false,
    )
    .unwrap();
    let npv_5pct = finstack_quant_core::cashflow::npv(
        &curve_5pct,
        curve_5pct.base_date(),
        &schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        false,
    )
    .unwrap();
    let npv_7pct = finstack_quant_core::cashflow::npv(
        &curve_7pct,
        curve_7pct.base_date(),
        &schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        false,
    )
    .unwrap();

    // Monotonicity: higher discount rate = lower NPV
    // Linear discount-factor interpolation at day 181 and par plus the
    // 184-day final coupon at year one. USD 1e-8 allows conversion noise.
    assert!((npv_3pct.amount() - 1019334.4907786788).abs() < 1e-8);
    assert!((npv_5pct.amount() - 999392.991475902).abs() < 1e-8);
    assert!((npv_7pct.amount() - 979843.9858015804).abs() < 1e-8);
    assert!(
        npv_3pct.amount() > npv_5pct.amount(),
        "NPV at 3% ({}) should be greater than NPV at 5% ({})",
        npv_3pct.amount(),
        npv_5pct.amount()
    );
    assert!(
        npv_5pct.amount() > npv_7pct.amount(),
        "NPV at 5% ({}) should be greater than NPV at 7% ({})",
        npv_5pct.amount(),
        npv_7pct.amount()
    );
}

/// Saturday maturity, quarterly Act/360, T+2 payment lag: last coupon and
/// redemption share `adjust(maturity) + 2` business days; no notional on the
/// raw weekend maturity.
#[test]
fn lagged_redemption_matches_final_coupon_on_weekend_maturity() {
    let issue = Date::from_calendar_date(2025, Month::January, 17).unwrap(); // Friday
    let maturity = Date::from_calendar_date(2026, Month::January, 17).unwrap(); // Saturday
    // Following: Sat 17 -> Mon 19; +2 business days -> Wed 21.
    let redemption_date = Date::from_calendar_date(2026, Month::January, 21).unwrap();

    let float = FloatingCouponSpec {
        coupon_type: CouponType::Cash,
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR".into(),
            forward_curve_id: Some("USD-SOFR".into()),
            spread_bp: Decimal::try_from(0.0).expect("valid"),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            overnight_basis: None,
            index_day_count: None,
        },
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 2,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .floating_cf(float)
        .expect("valid floating cf");
    let schedule = builder
        .build(
            Some(&super::zero_index_market(issue, "USD-SOFR")),
            Some(issue),
        )
        .expect("lagged SOFR-style schedule");

    let last_coupon_date = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_date())
        .max()
        .expect("coupon flows");
    let redemption = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() > 0.0)
        .expect("redemption flow");

    assert_eq!(last_coupon_date, redemption_date);
    assert_eq!(redemption.get_date(), redemption_date);
    assert!(
        schedule
            .get_flows()
            .iter()
            .all(|cf| !(cf.get_kind() == CFKind::Notional && cf.get_date() == maturity)),
        "no notional may settle on the raw weekend maturity"
    );
}

/// PIK capitalizes on the lagged payment date before redemption, so the
/// balloon equals post-PIK outstanding and no residual-balance remains.
#[test]
fn pik_then_redemption_on_lagged_payment_date() {
    let issue = Date::from_calendar_date(2025, Month::January, 17).unwrap(); // Friday
    let maturity = Date::from_calendar_date(2026, Month::January, 17).unwrap(); // Saturday
    let redemption_date = Date::from_calendar_date(2026, Month::January, 21).unwrap();

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Pik,
        rate: Decimal::try_from(0.10).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 2,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let init = Money::new(1_000.0, Currency::USD).expect("valid money fixture");
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = builder.build(None, None).expect("PIK lagged schedule");

    // Economic PIK dates precede settlement by the two-day lag.
    let postings: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Pik)
        .collect();
    let expected = [
        (date!(2025 - 07 - 17), 49.58904109589041),
        (maturity, 52.91079001688873),
    ];
    assert_eq!(postings.len(), expected.len());
    for (posting, (day, delta)) in postings.iter().zip(expected) {
        assert_eq!(posting.get_date(), day);
        assert_eq!(posting.get_balance_date(), Some(day));
        assert!((posting.get_principal_delta().expect("PIK delta").amount() - delta).abs() < 1e-10);
    }
    let redemption = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() > 0.0)
        .expect("redemption flow");

    // PIK capitalizes at the final accrual end (record CORE-CONVENTIONS-015
    // #6); only the redemption cash settles on the lagged payment date.
    assert_eq!(redemption.get_date(), redemption_date);
    assert!(
        (redemption.get_amount().amount() - 1102.4998311127792).abs()
            < financial_tolerance(init.amount()),
        "redemption should equal post-PIK outstanding: got {} expected {}",
        redemption.get_amount().amount(),
        1102.4998311127792
    );
    let path = schedule.outstanding_by_date().unwrap();
    let final_outstanding = path.last().expect("outstanding path").1.amount();
    assert!(
        final_outstanding.abs() < financial_tolerance(init.amount()),
        "no residual outstanding after lagged PIK redemption, got {final_outstanding}"
    );
}

/// Lag-0 weekend maturity redeems on the adjusted business day (same as the
/// last coupon), not the Saturday raw maturity.
#[test]
fn lag_zero_weekend_maturity_redeems_on_adjusted_business_day() {
    let issue = Date::from_calendar_date(2025, Month::January, 17).unwrap(); // Friday
    let maturity = Date::from_calendar_date(2026, Month::January, 17).unwrap(); // Saturday
    let adjusted = Date::from_calendar_date(2026, Month::January, 19).unwrap(); // Monday

    let fixed = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = builder.build(None, None).expect("lag-0 weekend schedule");

    let last_coupon_date = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed)
        .map(|cf| cf.get_date())
        .max()
        .expect("coupon flows");
    let redemption = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() > 0.0)
        .expect("redemption flow");

    assert_eq!(last_coupon_date, adjusted);
    assert_eq!(redemption.get_date(), adjusted);
    assert!(
        schedule
            .get_flows()
            .iter()
            .all(|cf| cf.get_date() != maturity),
        "no flow may be dated on the unadjusted weekend maturity"
    );
}

fn principal_exchange_fixed_spec() -> FixedCouponSpec {
    FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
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
    }
}

/// Default builder still emits issue funding and maturity redemption notionals.
#[test]
fn principal_exchange_default_emits_issue_and_redemption() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(principal_exchange_fixed_spec())
        .expect("valid fixed cf");
    let schedule = builder
        .build(None, None)
        .expect("default principal exchange");

    let notionals: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional)
        .collect();
    assert_eq!(notionals.len(), 2, "default must emit issue + redemption");
    assert_eq!(notionals[0].get_date(), issue);
    assert!(notionals[0].get_amount().amount() < 0.0);
    assert_eq!(notionals[1].get_date(), maturity);
    assert!(
        (notionals[1].get_amount().amount() - init.amount()).abs()
            < financial_tolerance(init.amount())
    );
}

/// `PrincipalExchange::None` suppresses issue/redemption notionals but keeps
/// coupon amounts on the same outstanding path.
#[test]
fn principal_exchange_none_is_coupon_only() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let spec = principal_exchange_fixed_spec();

    let mut with_exchange = CashFlowSchedule::builder();
    let _ = with_exchange
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(spec.clone())
        .expect("valid fixed cf");
    let exchanged = with_exchange.build(None, None).expect("default exchange");

    let mut without_exchange = CashFlowSchedule::builder();
    let _ = without_exchange
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .principal_exchange(PrincipalExchange::None)
        .expect("valid principal exchange")
        .fixed_cf(spec)
        .expect("valid fixed cf");
    let coupons_only = without_exchange
        .build(None, None)
        .expect("no principal exchange");

    assert!(
        coupons_only
            .get_flows()
            .iter()
            .all(|cf| cf.get_kind() != CFKind::Notional),
        "PrincipalExchange::None must not emit issue or redemption notionals"
    );
    let exchanged_coupons: Vec<_> = exchanged
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed)
        .collect();
    let none_coupons: Vec<_> = coupons_only
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Fixed)
        .collect();
    let reference = [
        (date!(2025 - 07 - 15), 24794.520547945205),
        (maturity, 25205.479452054795),
    ];
    for coupons in [&exchanged_coupons, &none_coupons] {
        assert_eq!(coupons.len(), reference.len());
        for (coupon, (day, amount)) in coupons.iter().zip(reference) {
            assert_eq!(coupon.get_date(), day);
            assert!((coupon.get_amount().amount() - amount).abs() < 1e-8);
        }
    }
    for (left, right) in exchanged_coupons.iter().zip(none_coupons.iter()) {
        assert_eq!(left.get_date(), right.get_date());
        assert!(
            (left.get_amount().amount() - right.get_amount().amount()).abs()
                < financial_tolerance(init.amount()),
            "coupon amounts must match with or without notional exchange"
        );
    }
}

/// Scheduled amortization still emits when principal exchange is opted out.
#[test]
fn principal_exchange_none_keeps_amortization_flows() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(PrincipalExchange::None)
        .expect("valid principal exchange")
        .amortization(AmortizationSpec::LinearTo {
            final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        })
        .expect("valid amortization")
        .fixed_cf(principal_exchange_fixed_spec())
        .expect("valid fixed cf");
    let schedule = builder.build(None, None).expect("amortizing no-exchange");

    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::Amortization),
        "scheduled amortization must still emit"
    );
    assert!(
        schedule
            .get_flows()
            .iter()
            .all(|cf| cf.get_kind() != CFKind::Notional),
        "opt-out must not add a residual notional balloon"
    );
}

#[test]
// schema-rejection-test
fn retired_split_cash_pct_pik_pct_keys_are_rejected() {
    let err = serde_json::from_value::<CouponType>(serde_json::json!({
        "split": {"cash_pct": "0.5", "pik_pct": "0.5"}
    }))
    .expect_err("cash_pct/pik_pct are retired");
    assert!(err.to_string().contains("cash_pct"), "{err}");
    let split: CouponType = serde_json::from_value(serde_json::json!({
        "split": {"cash_fraction": "0.5"}
    }))
    .expect("canonical split keys parse");
    assert!(matches!(split, CouponType::Split { .. }));
}
