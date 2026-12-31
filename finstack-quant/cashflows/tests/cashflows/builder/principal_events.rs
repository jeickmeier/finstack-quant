//! Tests for principal event validation in cashflow schedules.
//!
//! These tests verify boundary conditions and validation rules for principal events,
//! including date constraints relative to issue and maturity dates.
//!
//! # Coverage
//!
//! - Date boundary validation (before issue, at issue, at maturity, after maturity)
//! - Currency mismatch detection
//! - Multiple events on same date
//! - Draw vs repay semantics
//! - Outstanding balance constraints

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowBuilder, CashFlowSchedule, CouponType, FeeSpec, FixedCouponSpec,
    FloatingCouponSpec, FloatingRateSpec, PrincipalEventSpec, ScheduleParams, StepUpCouponSpec,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};

fn semiannual_30360() -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Thirty360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

// Principal Event Date Validation

#[test]
fn principal_events_after_maturity_rejected() {
    // Principal events after maturity should be rejected to prevent
    // post-maturity flows after outstanding has been zeroed out.

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let post_maturity = Date::from_calendar_date(2026, Month::February, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let draw = Money::new(100_000.0, Currency::USD).expect("valid money fixture");

    // Event after maturity should cause build to fail
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                post_maturity,
                post_maturity,
                draw,
                Money::from((-100000_i64, Currency::USD)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let result = builder.build(None, None);
    assert!(
        result.is_err(),
        "Build should fail when principal event is after maturity"
    );

    // Error should indicate date is out of range
    let err_msg = format!("{}", result.unwrap_err());
    assert!(
        err_msg.contains("after the effective terminal accrual date"),
        "Error message should mention date is outside allowed range: {}",
        err_msg
    );
}

#[test]
fn principal_events_at_maturity_accepted() {
    // Principal events exactly at maturity should be allowed
    // (e.g., final draw for a bullet redemption structure)

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let draw = Money::new(500_000.0, Currency::USD).expect("valid money fixture");

    // Event exactly at maturity should be allowed
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                maturity,
                maturity,
                draw,
                Money::from((-500000_i64, Currency::USD)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let result = builder.build(None, None);
    assert!(
        result.is_ok(),
        "Build should succeed when principal event is exactly at maturity"
    );
}

// Principal Event Before Issue Date

#[test]
fn principal_events_before_issue_included_and_adjusts_outstanding() {
    // Principal events before issue date are included and should adjust
    // the initial outstanding balance (e.g., delayed funding structures).

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let pre_issue = Date::from_calendar_date(2024, Month::December, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let draw = Money::new(100_000.0, Currency::USD).expect("valid money fixture");

    // Draw 100k before issue (positive delta increases outstanding)
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, pre_issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                pre_issue,
                pre_issue,
                draw,
                Money::from((-100000_i64, Currency::USD)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let schedule = builder.build(None, None).unwrap();

    // Pre-issue event should appear in flows
    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_date() == pre_issue),
        "Pre-issue event should appear in flows"
    );

    // Outstanding at issue should include the pre-issue draw
    let issue_outstanding = schedule.outstanding_at_dates(&[issue]).unwrap()[0].amount();
    assert!(
        (issue_outstanding - 1_100_000.0).abs() < 0.01,
        "Outstanding at issue should include pre-issue draw: expected {}, got {}",
        1_100_000.0,
        issue_outstanding
    );
}

#[test]
fn principal_events_at_issue_accepted() {
    // Principal events exactly at issue date should be allowed
    // (e.g., partial funding at closing)

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let draw = Money::new(500_000.0, Currency::USD).expect("valid money fixture");

    // Additional draw at issue (delayed draw term loan pattern)
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                issue,
                issue,
                draw,
                Money::from((-500000_i64, Currency::USD)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let result = builder.build(None, None);
    assert!(
        result.is_ok(),
        "Build should succeed when principal event is at issue date"
    );
}

#[test]
fn prepayment_order_applies_identically_before_on_and_after_issue() {
    use finstack_quant_cashflows::builder::PrepaymentApplicationOrder::{
        ForwardOrder, InverseOrder, ProRata,
    };
    use time::macros::date;

    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let issue = date!(2025 - 01 - 15);
    let maturity = date!(2026 - 01 - 15);
    // Before prepayment, two $30 installments leave a $40 balloon.
    for (order, first, second, balloon) in [
        (InverseOrder, 30, 30, 20),
        (ForwardOrder, 10, 30, 40),
        (ProRata, 24, 24, 32),
    ] {
        for date in [date!(2025 - 01 - 14), issue, date!(2025 - 01 - 16)] {
            let schedule = CashFlowSchedule::builder()
                .principal(usd(100), date!(2025 - 01 - 14), issue, maturity)
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: Decimal::ZERO,
                    schedule: semiannual_30360(),
                })
                .expect("valid fixed cf")
                .amortization(AmortizationSpec::LinearTo {
                    final_notional: usd(40),
                })
                .expect("valid amortization")
                .add_principal_event(
                    PrincipalEventSpec::new(date, date, usd(-20), usd(30), CFKind::PrePayment)
                        .expect("valid principal event")
                        .with_application_order(Some(order))
                        .expect("prepayment allocation"),
                )
                .expect("add principal event")
                .build(None, None)
                .expect("prepaid amortizing loan");
            let repayments: Vec<_> = schedule
                .get_flows()
                .iter()
                .filter(|cf| {
                    cf.get_principal_delta()
                        .is_some_and(|delta| delta.amount_decimal() < Decimal::ZERO)
                })
                .map(|cf| (cf.get_date(), cf.get_kind(), cf.get_amount()))
                .collect();
            assert_eq!(
                repayments,
                [
                    // The cash includes a premium of 10.
                    (date, CFKind::PrePayment, usd(30)),
                    (date!(2025 - 07 - 15), CFKind::Amortization, usd(first)),
                    (maturity, CFKind::Amortization, usd(second)),
                    (maturity, CFKind::Notional, usd(balloon)),
                ],
                "{order:?} on {date}"
            );
        }
    }
}

// Currency Mismatch Validation

#[test]
fn principal_events_currency_mismatch_rejected() {
    // Principal events with different currency than notional should be rejected
    // to avoid cross-currency outstanding tracking.

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let mid_date = Date::from_calendar_date(2025, Month::July, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let eur_draw = Money::new(100_000.0, Currency::EUR).expect("valid money fixture");

    // Event in EUR when notional is USD
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                mid_date,
                mid_date,
                eur_draw,
                Money::from((-100_000_i64, Currency::EUR)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let result = builder.build(None, None);
    assert!(
        result.is_err(),
        "Build should fail when principal event currency differs from notional"
    );
}

#[test]
fn principal_event_delta_cash_currency_mismatch_rejected() {
    let day = Date::from_calendar_date(2025, Month::July, 15).unwrap();
    let usd_delta = Money::from((100_i64, Currency::USD));
    let eur_cash = Money::from((100_i64, Currency::EUR));
    assert!(matches!(
        PrincipalEventSpec::new(day, day, usd_delta, eur_cash, CFKind::Notional),
        Err(finstack_quant_core::Error::CurrencyMismatch { .. })
    ));
}

#[test]
fn multiple_principal_events_same_date_accepted() {
    // Multiple principal events on the same date should be processed
    // (e.g., draw and partial repay on same day for restructuring)

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let mid_date = Date::from_calendar_date(2025, Month::July, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let draw = Money::new(200_000.0, Currency::USD).expect("valid money fixture");
    let repay_delta = Money::new(-100_000.0, Currency::USD).expect("valid money fixture");
    let repay_cash = Money::new(100_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                mid_date,
                mid_date,
                draw,
                Money::from((-200000_i64, Currency::USD)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .add_principal_event(
            PrincipalEventSpec::new(
                mid_date,
                mid_date,
                repay_delta,
                repay_cash,
                CFKind::Amortization,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let result = builder.build(None, None);
    assert!(
        result.is_ok(),
        "Build should succeed with multiple events on same date"
    );

    // Verify net effect: draw 200k, repay 100k => +100k outstanding
    let schedule = result.unwrap();
    let principal_flows_on_mid: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| {
            cf.get_date() == mid_date
                && (cf.get_kind() == CFKind::Notional || cf.get_kind() == CFKind::Amortization)
        })
        .collect();

    // Should have both events as separate flows
    assert!(
        principal_flows_on_mid.len() >= 2,
        "Should have at least 2 principal flows on mid_date"
    );

    // Net outstanding change should be +100k (draw 200k, repay 100k)
    let outstanding = schedule.outstanding_by_date().unwrap();
    let mid_outstanding = outstanding
        .iter()
        .find(|(d, _)| *d == mid_date)
        .map(|(_, m)| m.amount())
        .unwrap();
    assert!(
        (mid_outstanding - 1_100_000.0).abs() < 0.01,
        "Outstanding after same-day events should be {}, got {}",
        1_100_000.0,
        mid_outstanding
    );
}

// Draw and Repay Semantics

#[test]
fn principal_event_draw_increases_outstanding() {
    // A draw should increase outstanding balance
    //
    // Note: The sign convention for draws may vary by implementation.
    // Negative delta typically means cash outflow (draw), positive means inflow (repay).
    // Check actual behavior and document.

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let mid_date = Date::from_calendar_date(2025, Month::July, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let draw = Money::new(500_000.0, Currency::USD).expect("valid money fixture");

    // Draw 500k more (positive delta increases outstanding)
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                mid_date,
                mid_date,
                draw,
                Money::from((-500000_i64, Currency::USD)),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let schedule = builder.build(None, None).unwrap();
    let outstanding = schedule.outstanding_by_date().unwrap();

    // Find outstanding at mid_date
    let mid_outstanding = outstanding
        .iter()
        .find(|(d, _)| *d == mid_date)
        .map(|(_, m)| m.amount())
        .unwrap();

    assert!(
        (mid_outstanding - 1_500_000.0).abs() < 0.01,
        "Outstanding should increase after draw: expected {}, got {}",
        1_500_000.0,
        mid_outstanding
    );
}

#[test]
fn principal_event_repay_effect_on_outstanding() {
    //
    // Note: The sign convention and exact semantics depend on implementation.
    // This test verifies events are processed, not specific values.

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let mid_date = Date::from_calendar_date(2025, Month::July, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let repay_delta = Money::new(-300_000.0, Currency::USD).expect("valid money fixture");

    // Add a repayment event (Amortization kind; cash defaults to -delta)
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                mid_date,
                mid_date,
                repay_delta,
                Money::from((300_000_i64, Currency::USD)),
                CFKind::Amortization,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let schedule = builder.build(None, None).unwrap();

    let notional_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional)
        .collect();

    // Should have at least 2 notional flows: initial funding + our event (+ maturity redemption)
    assert!(
        notional_flows.len() >= 2,
        "Should have at least 2 notional flows, got {}",
        notional_flows.len()
    );

    // Verify a repayment flow exists at mid_date with positive cash
    let mid_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == mid_date && cf.get_kind() == CFKind::Amortization)
        .collect();

    assert!(
        !mid_flows.is_empty(),
        "Should have an amortization flow at mid_date"
    );
    assert_eq!(
        mid_flows[0].get_amount().amount(),
        300_000.0,
        "Amortization must retain its supplied cash amount"
    );

    // Outstanding should decrease by 300k
    let outstanding = schedule.outstanding_by_date().unwrap();
    let mid_outstanding = outstanding
        .iter()
        .find(|(d, _)| *d == mid_date)
        .map(|(_, m)| m.amount())
        .unwrap();
    assert!(
        (mid_outstanding - 700_000.0).abs() < 0.01,
        "Outstanding should decrease after repayment: expected {}, got {}",
        700_000.0,
        mid_outstanding
    );
}

#[test]
fn principal_event_preserves_explicit_signed_cash() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let draw_date = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    let repay_date = Date::from_calendar_date(2025, Month::July, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                draw_date,
                draw_date,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                Money::new(-100_000.0, Currency::USD).expect("valid money fixture"),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .add_principal_event(
            PrincipalEventSpec::new(
                repay_date,
                repay_date,
                Money::new(-50_000.0, Currency::USD).expect("valid money fixture"),
                Money::new(50_000.0, Currency::USD).expect("valid money fixture"),
                CFKind::Amortization,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let schedule = builder.build(None, None).unwrap();
    let draw_flow = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_date() == draw_date && cf.get_kind() == CFKind::Notional)
        .expect("draw flow emitted");
    let repay_flow = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_date() == repay_date && cf.get_kind() == CFKind::Amortization)
        .expect("repayment flow emitted");

    assert_eq!(draw_flow.get_amount().amount(), -100_000.0);
    assert_eq!(repay_flow.get_amount().amount(), 50_000.0);

    let outstanding = schedule.outstanding_by_date().unwrap();
    let post_repay = outstanding
        .iter()
        .find(|(d, _)| *d == repay_date)
        .map(|(_, m)| m.amount())
        .unwrap();
    assert!((post_repay - 1_050_000.0).abs() < 0.01);
}

// Empty Events List

#[test]
fn empty_principal_events_accepted() {
    // Empty events list should be valid (no ad-hoc principal changes)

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
        .expect("valid amortization");

    let result = builder.build(None, None);
    assert!(
        result.is_ok(),
        "Build should succeed with empty events list"
    );
}

// Pre-Issue / At-Issue Emission Exclusivity (M2)

/// Count flows matching a date and kind.
fn count_flows(schedule: &CashFlowSchedule, date: Date, kind: CFKind) -> usize {
    schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == date && cf.get_kind() == kind)
        .count()
}

#[test]
fn pre_issue_and_at_issue_events_emit_once_each() {
    // With a pre-issue event present, the issue date enters the date loop's
    // input set; issue-dated events and funding must still be emitted exactly
    // once and outstanding must absorb each delta exactly once.

    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let pre_issue = Date::from_calendar_date(2024, Month::December, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, pre_issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                pre_issue,
                pre_issue,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                Money::new(-100_000.0, Currency::USD).expect("valid money fixture"),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .add_principal_event(
            PrincipalEventSpec::new(
                issue,
                issue,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
                Money::new(-200_000.0, Currency::USD).expect("valid money fixture"),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let schedule = builder.build(None, None).unwrap();

    assert_eq!(
        count_flows(&schedule, pre_issue, CFKind::Notional),
        1,
        "pre-issue event must be emitted exactly once"
    );
    // Issue date carries the initial funding flow plus the at-issue event.
    assert_eq!(
        count_flows(&schedule, issue, CFKind::Notional),
        2,
        "issue date must carry funding + at-issue event exactly once each"
    );

    // Outstanding at issue: 1,000,000 + 100,000 + 200,000 (each delta once).
    let issue_outstanding = schedule.outstanding_at_dates(&[issue]).unwrap()[0].amount();
    assert!(
        (issue_outstanding - 1_300_000.0).abs() < 0.01,
        "outstanding at issue must absorb each delta exactly once: got {issue_outstanding}"
    );

    // Redemption at maturity repays the full outstanding exactly once.
    let mut redemptions = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() >= maturity && cf.get_kind() == CFKind::Notional);
    let repayment = redemptions.next().expect("one redemption");
    assert_eq!(repayment.get_date(), maturity);
    assert!(redemptions.next().is_none());
    let redemption = repayment.get_amount().amount();
    assert!(
        (redemption - 1_300_000.0).abs() < 0.01,
        "redemption must repay outstanding once: got {redemption}"
    );
}

#[test]
fn two_pre_issue_events_on_different_dates_emit_once_each() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let pre_a = Date::from_calendar_date(2024, Month::November, 15).unwrap();
    let pre_b = Date::from_calendar_date(2024, Month::December, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, pre_a, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                pre_a,
                pre_a,
                Money::new(50_000.0, Currency::USD).expect("valid money fixture"),
                Money::new(-50_000.0, Currency::USD).expect("valid money fixture"),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .add_principal_event(
            PrincipalEventSpec::new(
                pre_b,
                pre_b,
                Money::new(75_000.0, Currency::USD).expect("valid money fixture"),
                Money::new(-75_000.0, Currency::USD).expect("valid money fixture"),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");

    let schedule = builder.build(None, None).unwrap();

    assert_eq!(count_flows(&schedule, pre_a, CFKind::Notional), 1);
    assert_eq!(count_flows(&schedule, pre_b, CFKind::Notional), 1);

    let issue_outstanding = schedule.outstanding_at_dates(&[issue]).unwrap()[0].amount();
    assert!(
        (issue_outstanding - 1_125_000.0).abs() < 0.01,
        "outstanding at issue must include both pre-issue draws once: got {issue_outstanding}"
    );
}

#[test]
fn pre_issue_event_with_issue_dated_fixed_fee_emits_fee_once() {
    // Regression for M2: a pre-issue event used to push the issue date into
    // the loop, double-emitting issue-dated fixed fees.
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let pre_issue = Date::from_calendar_date(2024, Month::December, 15).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, pre_issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(
                pre_issue,
                pre_issue,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                Money::new(-100_000.0, Currency::USD).expect("valid money fixture"),
                CFKind::Notional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event")
        .fee(FeeSpec::Fixed {
            date: issue,
            amount: Money::new(5_000.0, Currency::USD).expect("valid money fixture"),
        })
        .expect("valid fee");

    let schedule = builder.build(None, None).unwrap();

    assert_eq!(
        count_flows(&schedule, issue, CFKind::Fee),
        1,
        "issue-dated fixed fee must be emitted exactly once"
    );
}

#[test]
fn fixed_fee_before_issue_emitted_once_at_its_date() {
    // Policy: fixed fees dated strictly before issue are emitted during
    // initialization on their stated date (delayed-funding upfront fees),
    // not silently dropped.
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let fee_date = Date::from_calendar_date(2024, Month::December, 20).unwrap();

    let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(init, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fee(FeeSpec::Fixed {
            date: fee_date,
            amount: Money::new(2_500.0, Currency::USD).expect("valid money fixture"),
        })
        .expect("valid fee");

    let schedule = builder.build(None, None).unwrap();

    assert_eq!(
        count_flows(&schedule, fee_date, CFKind::Fee),
        1,
        "pre-issue fixed fee must be emitted exactly once on its date"
    );
    let fee = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_date() == fee_date && cf.get_kind() == CFKind::Fee)
        .unwrap();
    assert_eq!(fee.get_amount().amount(), 2_500.0);
}

// Maturity Redemption Date Adjustment (M9)

#[test]
fn weekend_maturity_redemption_matches_final_coupon_date() {
    // Maturity 2026-01-17 is a Saturday. With ModifiedFollowing on a
    // weekends-only calendar, the final coupon pays Monday 2026-01-19; the
    // principal redemption must land on the same adjusted date.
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

                business_day_convention: BusinessDayConvention::ModifiedFollowing,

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

    let schedule = builder.build(None, None).unwrap();

    let redemption = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() > 0.0)
        .expect("redemption flow emitted");
    assert_eq!(
        redemption.get_date(),
        adjusted,
        "redemption must pay on the business-day-adjusted maturity"
    );

    let final_coupon_date = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() != CFKind::Notional && cf.get_amount().amount() > 0.0)
        .map(|cf| cf.get_date())
        .max()
        .expect("coupon flows emitted");
    assert_eq!(
        redemption.get_date(),
        final_coupon_date,
        "redemption and final coupon must share the same payment date"
    );

    // No flow may remain on the raw (non-business-day) maturity date.
    assert!(
        schedule
            .get_flows()
            .iter()
            .all(|cf| cf.get_date() != maturity),
        "no flow may be dated on the unadjusted weekend maturity"
    );
}

// Principal Event Sign Conventions

/// 100 is outstanding. Explicit cash includes the premium, independent of principal.
#[test]
fn explicit_repayment_keeps_a_premium() {
    use time::macros::date;

    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let day = date!(2025 - 06 - 15);
    for (repaid, cash) in [(-60, 63), (-100, 103)] {
        let schedule = CashFlowSchedule::builder()
            .principal(
                usd(100),
                date!(2025 - 01 - 15),
                date!(2025 - 01 - 15),
                date!(2026 - 01 - 15),
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(day, day, usd(repaid), usd(cash), CFKind::PrePayment)
                    .expect("valid principal event"),
            )
            .expect("add principal event")
            .build(None, None)
            .unwrap();
        let row = schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_kind() == CFKind::PrePayment)
            .unwrap();
        assert_eq!(row.get_amount(), usd(cash));
        assert_eq!(row.get_principal_delta(), Some(usd(repaid)));
    }
}

#[test]
fn signed_cash_only_exchanges_are_independent_of_noncash_movements() {
    use time::macros::date;

    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let date = date!(2025 - 06 - 15);
    let maturity = date!(2026 - 01 - 15);
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            usd(100),
            date!(2025 - 01 - 15),
            date!(2025 - 01 - 15),
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .add_principal_event(
            PrincipalEventSpec::new(date, date, usd(10), Money::zero(Currency::USD), CFKind::Pik)
                .expect("valid principal event"),
        )
        .expect("add principal event")
        .add_principal_event(
            PrincipalEventSpec::new(
                date,
                date,
                usd(-5),
                Money::zero(Currency::USD),
                CFKind::DefaultedNotional,
            )
            .expect("valid principal event"),
        )
        .expect("add principal event");
    for amount in [-98, 110] {
        let _ = builder
            .add_principal_event(
                PrincipalEventSpec::new(date, date, usd(0), usd(amount), CFKind::Notional)
                    .expect("valid principal event"),
            )
            .expect("add principal event");
    }
    let schedule = builder.build(None, None).unwrap();
    let flows = schedule
        .get_settlements(finstack_quant_core::dates::Date::MIN, true)
        .unwrap();
    assert!(flows.contains(&(date, usd(-98))));
    assert!(flows.contains(&(date, usd(110))));
    assert!(flows.contains(&(maturity, usd(105))));
    assert_eq!(flows.len(), 4);
}

fn order_independence_fixed_spec() -> FixedCouponSpec {
    FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.05),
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
    }
}

fn order_independence_float_spec() -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: dec!(200),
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
        coupon_type: CouponType::Cash,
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
    }
}

fn assert_program_order_independent<F>(
    principal: Money,
    issue: Date,
    maturity: Date,
    mut configure: F,
) where
    F: FnMut(&mut CashFlowBuilder),
{
    let mut first = CashFlowSchedule::builder();
    let _ = first
        .principal(principal, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization");
    configure(&mut first);

    let mut second = CashFlowSchedule::builder();
    configure(&mut second);
    let _ = second
        .principal(principal, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization");

    assert_eq!(
        first
            .build(
                Some(&super::zero_index_market(issue, "USD-SOFR-3M")),
                Some(issue)
            )
            .unwrap()
            .get_flows(),
        second
            .build(
                Some(&super::zero_index_market(issue, "USD-SOFR-3M")),
                Some(issue)
            )
            .unwrap()
            .get_flows()
    );
}

#[test]
fn principal_and_amortization_are_order_independent() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let principal = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let amortization = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: Decimal::new(25, 2),
    };

    let mut principal_first = CashFlowSchedule::builder();
    let _ = principal_first
        .principal(principal, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(amortization.clone())
        .expect("valid amortization")
        .fixed_cf(order_independence_fixed_spec())
        .expect("valid fixed cf");

    let mut amortization_first = CashFlowSchedule::builder();
    let _ = amortization_first
        .amortization(amortization)
        .expect("valid amortization")
        .fixed_cf(order_independence_fixed_spec())
        .expect("valid fixed cf")
        .principal(principal, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange");

    assert_eq!(
        principal_first.build(None, None).unwrap().get_flows(),
        amortization_first.build(None, None).unwrap().get_flows()
    );
}

#[test]
fn full_horizon_coupon_programs_are_order_independent() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let switch = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2027, Month::January, 15).unwrap();
    let principal = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    assert_program_order_independent(principal, issue, maturity, |builder| {
        let _ = builder
            .fixed_cf(order_independence_fixed_spec())
            .expect("valid fixed cf");
    });
    assert_program_order_independent(principal, issue, maturity, |builder| {
        let _ = builder
            .floating_cf(order_independence_float_spec())
            .expect("valid floating cf");
    });

    let step_spec = || StepUpCouponSpec {
        coupon_type: CouponType::Cash,
        initial_rate: dec!(0.04),
        step_schedule: vec![(switch, dec!(0.05))],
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
    assert_program_order_independent(principal, issue, maturity, |builder| {
        let _ = builder.step_up_cf(step_spec()).expect("valid step up cf");
    });
    assert_program_order_independent(principal, issue, maturity, |builder| {
        let _ = builder
            .step_up_cf(StepUpCouponSpec {
                coupon_type: CouponType::Cash,
                initial_rate: dec!(0.04),
                step_schedule: Vec::new(),
                schedule: semiannual_30360(),
            })
            .expect("valid step up cf");
    });
    assert_program_order_independent(principal, issue, maturity, |builder| {
        let _ = builder
            .fixed_cf(order_independence_fixed_spec())
            .expect("valid fixed cf")
            .payment_splits_until(&[(switch, CouponType::Pik)])
            .expect("valid payment split program");
    });

    let fixed_window = || FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.04),
        schedule: semiannual_30360(),
    };
    assert_program_order_independent(principal, issue, maturity, |builder| {
        let _ = builder
            .fixed_to_float(switch, fixed_window(), order_independence_float_spec())
            .expect("valid fixed to float");
    });
    assert_program_order_independent(principal, issue, maturity, |builder| {
        let _ = builder
            .float_margin_steps(&[(switch, dec!(250))], order_independence_float_spec())
            .expect("valid float margin steps");
    });
}

#[test]
fn rejected_step_program_does_not_poison_future_builds() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
    let mut builder = CashFlowSchedule::builder();
    let error = builder
        .step_up_cf(StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: dec!(0.04),
            step_schedule: vec![(issue, dec!(0.05)), (issue, dec!(0.06))],
            schedule: semiannual_30360(),
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("strictly increasing"), "{error}");
    builder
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
        .expect("valid amortization");

    let schedule = builder
        .build(None, None)
        .expect("clean principal-only program");
    assert_eq!(schedule.get_flows().len(), 2);
}

// Floating margin steps are effective-from

/// Float coupon amounts, in date order, for a 1M loan 2025-01-15 → 2026-01-15
/// (quarterly Act/360, unadjusted accrual, a flat zero index curve).
fn margin_step_coupons(steps: &[(Date, Decimal)]) -> finstack_quant_core::Result<Vec<(Date, f64)>> {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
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
        .float_margin_steps(steps, order_independence_float_spec())?;
    let schedule = builder.build(
        Some(&super::zero_index_market(issue, "USD-SOFR-3M")),
        Some(issue),
    )?;
    let flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect();
    Ok(flows)
}

/// Relative tolerance for the hand-computed coupons: the only error is f64
/// rounding of the Decimal rate and the Act/360 fraction.
fn assert_coupons(actual: &[(Date, f64)], expected: &[f64; 4]) {
    use time::macros::date;
    let dates = [
        date!(2025 - 04 - 15),
        date!(2025 - 07 - 15),
        date!(2025 - 10 - 15),
        date!(2026 - 01 - 15),
    ];
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (((day, a), e), payment) in actual.iter().zip(expected).zip(dates) {
        assert_eq!(*day, payment);
        assert!(
            (a - e).abs() <= 1e-12 * e.abs(),
            "{actual:?} vs {expected:?}"
        );
    }
}

#[test]
fn float_margin_steps_apply_base_spread_until_first_step() {
    // Periods: Jan15-Apr15 (90d), Apr15-Jul15 (91d), Jul15-Oct15 (92d),
    // Oct15-Jan15 (92d). Base 200 bp until the 2025-07-15 step, 250 bp from it.
    let step = Date::from_calendar_date(2025, Month::July, 15).unwrap();
    let coupons = margin_step_coupons(&[(step, dec!(250))]).expect("stepped schedule");
    assert_coupons(
        &coupons,
        &[
            5000.0,
            5055.555555555556,
            6388.888888888889,
            6388.888888888889,
        ],
    );
}

#[test]
fn float_margin_steps_without_steps_use_base_spread() {
    let coupons = margin_step_coupons(&[]).expect("stepless schedule");
    assert_coupons(
        &coupons,
        &[
            5000.0,
            5055.555555555556,
            5111.111111111111,
            5111.111111111111,
        ],
    );
}

#[test]
fn float_margin_step_on_issue_replaces_base_spread_from_issue() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let step = Date::from_calendar_date(2025, Month::October, 15).unwrap();
    let coupons =
        margin_step_coupons(&[(issue, dec!(300)), (step, dec!(150))]).expect("stepped schedule");
    assert_coupons(
        &coupons,
        &[
            7500.0,
            7583.333333333333,
            7666.666666666667,
            3833.3333333333335,
        ],
    );
}

#[test]
fn float_margin_steps_reject_non_increasing_dates() {
    let step = Date::from_calendar_date(2025, Month::July, 15).unwrap();
    let error = margin_step_coupons(&[(step, dec!(250)), (step, dec!(300))])
        .expect_err("duplicate step dates must be rejected")
        .to_string();
    assert!(
        error.contains("float_margin_steps dates must be strictly increasing"),
        "{error}"
    );
}

#[test]
fn same_date_principal_batches_use_exact_opening_in_both_orders() {
    use finstack_quant_cashflows::builder::PrincipalExchange;
    use time::macros::date;
    let issue = date!(2025 - 02 - 01);
    let maturity = date!(2025 - 06 - 01);
    let pay = date!(2025 - 01 - 01);
    let usd = |v| Money::from_decimal(v, Currency::USD);
    // CASHFLOWS-003 examples. Neither a negative intraday prefix nor
    // an unrepresentable intermediate net movement invalidates the close.
    for (initial, repayment, draw, closing) in [
        (dec!(50), dec!(-75), dec!(50), dec!(25)),
        (Decimal::MAX, Decimal::MIN, dec!(0.1), dec!(0.1)),
    ] {
        for amounts in [[repayment, draw], [draw, repayment]] {
            let mut builder = CashFlowSchedule::builder();
            builder
                .principal(usd(initial), issue, issue, maturity)
                .unwrap()
                .principal_exchange(PrincipalExchange::None)
                .unwrap()
                .amortization(AmortizationSpec::None)
                .unwrap();
            for delta in amounts {
                builder
                    .add_principal_event(
                        PrincipalEventSpec::new(
                            issue,
                            pay,
                            usd(delta),
                            usd(dec!(0)),
                            CFKind::Notional,
                        )
                        .unwrap(),
                    )
                    .unwrap();
            }
            for _ in 0..2 {
                builder
                    .add_principal_event(
                        PrincipalEventSpec::new(
                            issue,
                            pay,
                            usd(dec!(0)),
                            usd(dec!(0)),
                            CFKind::RevolvingDraw,
                        )
                        .unwrap(),
                    )
                    .unwrap();
            }
            let schedule = builder.build(None, None).unwrap();
            assert_eq!(schedule.get_flows().len(), 4);
            assert_eq!(count_flows(&schedule, pay, CFKind::RevolvingDraw), 2);
            assert_eq!(
                schedule.outstanding_at_dates(&[issue, maturity]).unwrap(),
                vec![usd(closing), usd(closing)]
            );
            assert!(schedule.outstanding_at_dates(&[pay]).is_err());
        }
    }
}

#[test]
fn invalid_principal_rows_fail_before_emission_and_on_restore() {
    use time::macros::date;
    let issue = date!(2025 - 02 - 01);
    let pay = date!(2025 - 02 - 02);
    let usd = |v: i64| Money::from((v, Currency::USD));
    for kind in [CFKind::Pik, CFKind::DefaultedNotional] {
        assert!(PrincipalEventSpec::new(issue, pay, usd(1), usd(0), kind).is_err());
        assert!(PrincipalEventSpec::new(issue, issue, usd(1), usd(1), kind).is_err());
    }
    for kind in [
        CFKind::Fee,
        CFKind::Fixed,
        CFKind::Floating,
        CFKind::Recovery,
    ] {
        assert!(PrincipalEventSpec::new(issue, pay, usd(0), usd(0), kind).is_err());
    }
    let event =
        PrincipalEventSpec::new(issue, pay, usd(-100), usd(102), CFKind::RevolvingRepayment)
            .unwrap();
    let row = serde_json::to_value(&event).unwrap();
    let restored = serde_json::from_value::<PrincipalEventSpec>(row.clone()).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), row);
    for field in ["cash", "payment_date", "date", "delta", "kind"] {
        let mut malformed = row.clone();
        malformed.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<PrincipalEventSpec>(malformed).is_err());
    }
}

#[test]
fn product_sweeps_use_remaining_balance_after_explicit_events() {
    use finstack_quant_cashflows::builder::PrincipalExchange;
    use time::macros::date;
    let issue = date!(2025 - 02 - 01);
    let maturity = date!(2025 - 06 - 01);
    let usd = |v: i64| Money::from((v, Currency::USD));
    let mut builder = CashFlowSchedule::builder();
    builder
        .principal(usd(100), issue, issue, maturity)
        .unwrap()
        .principal_exchange(PrincipalExchange::None)
        .unwrap()
        .amortization(AmortizationSpec::None)
        .unwrap()
        .add_prepayment_sweep(issue, usd(90), None)
        .unwrap()
        .add_principal_event(
            PrincipalEventSpec::new(
                issue,
                maturity,
                usd(-40),
                usd(42),
                CFKind::RevolvingRepayment,
            )
            .unwrap(),
        )
        .unwrap();
    let schedule = builder.build(None, None).unwrap();
    assert_eq!(
        schedule.get_settlements(issue, true).unwrap(),
        vec![(issue, usd(60)), (maturity, usd(42))]
    );
    assert_eq!(
        schedule.outstanding_at_dates(&[issue, maturity]).unwrap(),
        vec![usd(0), usd(0)]
    );
}

#[test]
fn terminal_pik_explicit_repayment_and_installment_precede_redemption() {
    use finstack_quant_cashflows::builder::{PrincipalExchange, ScheduleParamsInput};
    use finstack_quant_core::dates::GridMode;
    use time::macros::date;

    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let issue = date!(2025 - 01 - 15);
    let end = date!(2026 - 01 - 15);
    let paid = date!(2026 - 01 - 16);
    let redemption = date!(2026 - 01 - 19);
    // CASHFLOWS-003 terminal example. One 30/360 year posts 2 of PIK.
    // The 55 repayment earns 57 and the 7 installment leaves exactly 40.
    // Two weekdays after Thursday the 15th is Monday the 19th.
    for (exchange, closing, expected) in [
        (
            PrincipalExchange::InitialAndFinal,
            0,
            vec![
                (
                    issue,
                    CFKind::Notional,
                    usd(-100),
                    Some(issue),
                    Some(usd(0)),
                ),
                (end, CFKind::Pik, usd(0), Some(end), Some(usd(2))),
                (
                    paid,
                    CFKind::RevolvingRepayment,
                    usd(57),
                    Some(end),
                    Some(usd(-55)),
                ),
                (
                    redemption,
                    CFKind::Amortization,
                    usd(7),
                    Some(end),
                    Some(usd(-7)),
                ),
                (
                    redemption,
                    CFKind::Notional,
                    usd(40),
                    Some(end),
                    Some(usd(-40)),
                ),
            ],
        ),
        (
            PrincipalExchange::None,
            40,
            vec![
                (end, CFKind::Pik, usd(0), Some(end), Some(usd(2))),
                (
                    paid,
                    CFKind::RevolvingRepayment,
                    usd(57),
                    Some(end),
                    Some(usd(-55)),
                ),
                (
                    redemption,
                    CFKind::Amortization,
                    usd(7),
                    Some(end),
                    Some(usd(-7)),
                ),
            ],
        ),
    ] {
        let schedule = CashFlowSchedule::builder()
            .principal(usd(100), issue, issue, end)
            .unwrap()
            .principal_exchange(exchange)
            .unwrap()
            .amortization(AmortizationSpec::CustomPrincipal {
                items: vec![(end, usd(7))],
            })
            .unwrap()
            .fixed_cf(FixedCouponSpec {
                rate: dec!(0.02),
                coupon_type: CouponType::Pik,
                schedule: ScheduleParams::new(ScheduleParamsInput {
                    frequency: Tenor::annual(),
                    day_count: DayCount::Thirty360,
                    stub: StubKind::None,
                    grid: GridMode::Natural,
                    calendar_id: Some("weekends_only".into()),
                    business_day_convention: BusinessDayConvention::Following,
                    payment_lag_days: 2,
                    adjust_accrual_dates: false,
                })
                .unwrap(),
            })
            .unwrap()
            .add_principal_event(
                PrincipalEventSpec::new(end, paid, usd(-55), usd(57), CFKind::RevolvingRepayment)
                    .unwrap(),
            )
            .unwrap()
            .build(None, None)
            .unwrap();
        let rows: Vec<_> = schedule
            .get_flows()
            .iter()
            .map(|row| {
                (
                    row.get_date(),
                    row.get_kind(),
                    row.get_amount(),
                    row.get_balance_date(),
                    row.get_principal_delta(),
                )
            })
            .collect();
        assert_eq!(rows, expected);
        assert_eq!(
            schedule.outstanding_at_dates(&[issue, end]).unwrap(),
            vec![usd(100), usd(closing)]
        );
    }
}
