//! Convention tests: cross-currency error handling and day count validation.
//!
//! Covers:
//! - Cross-currency aggregation rejection
//! - Same-currency aggregation success
//! - Currency preservation through schedule building
//! - Bus/252 day count year fraction with calendar context

use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use time::Month;

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

/// Helper to construct dates concisely.
fn d(year: i32, month: u8, day: u8) -> Date {
    let m = Month::try_from(month).expect("valid month");
    Date::from_calendar_date(year, m, day).expect("valid date")
}

// Cross-Currency Aggregation Tests

/// Aggregating flows in different currencies should error.
#[test]
fn test_cross_currency_aggregation_error() {
    use finstack_quant_cashflows::aggregation::cash_total;

    let flows = vec![
        (
            d(2024, 6, 15),
            Money::new(100.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            d(2024, 9, 15),
            Money::new(100.0, Currency::EUR).expect("valid money fixture"),
        ),
    ];

    let result = cash_total(&flows, Currency::USD);
    assert!(result.is_err(), "Cross-currency aggregation should fail");
}

/// Aggregating flows in the same currency should succeed.
#[test]
fn test_single_currency_aggregation() {
    use finstack_quant_cashflows::aggregation::cash_total;

    let flows = vec![
        (
            d(2024, 6, 15),
            Money::new(100.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            d(2024, 9, 15),
            Money::new(200.0, Currency::USD).expect("valid money fixture"),
        ),
    ];

    let result =
        cash_total(&flows, Currency::USD).expect("same-currency aggregation should succeed");
    assert!(
        (result.amount() - 300.0).abs() < 1e-10,
        "Aggregated amount should be 300.0, got {}",
        result.amount()
    );
}

// Currency Preservation Tests

/// Build a USD bond and verify every flow is USD-denominated.
#[test]
fn test_all_flows_preserve_currency() {
    use finstack_quant_cashflows::builder::CashFlowSchedule;
    use finstack_quant_cashflows::builder::CouponType;
    use finstack_quant_cashflows::builder::FixedCouponSpec;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use rust_decimal::Decimal;

    let issue = d(2024, 1, 15);
    let maturity = d(2029, 1, 15);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let fixed = FixedCouponSpec {
        rate: Decimal::try_from(0.05).expect("valid"), // 5%
        coupon_type: CouponType::Cash,
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Thirty360,

                business_day_convention: BusinessDayConvention::ModifiedFollowing,

                calendar_id: Some("weekends_only".into()),

                stub: StubKind::ShortFront,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(notional, issue, issue, maturity)
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(fixed)
        .expect("valid fixed cf");
    let schedule = builder.build(None, None).expect("build should succeed");

    for flow in schedule.get_flows() {
        assert_eq!(
            flow.get_amount().currency(),
            Currency::USD,
            "All flows should be USD, but found {:?} on {:?} flow",
            flow.get_amount().currency(),
            flow.get_kind()
        );
    }
}

// Bus/252 Day Count Validation

/// Bus/252 year fraction for a known date range using TARGET2 calendar.
#[test]
fn test_bus_252_year_fraction() {
    use finstack_quant_core::dates::{DayCount, DayCountContext, calendar_by_id_strict};

    let start = d(2024, 1, 2); // First business day of 2024
    let end = d(2024, 7, 1);

    let calendar = calendar_by_id_strict("target2").expect("target2 calendar");
    let ctx = DayCountContext {
        calendar: Some(calendar),
        frequency: None,
        bus_basis: None,
        coupon_period: None,
        end_is_termination_date: None,
    };

    let yf = DayCount::Bus252
        .year_fraction(start, end, ctx)
        .expect("Bus/252 should work with TARGET2 calendar");

    // QuantLib TARGET counts 126 business days. Allow division roundoff.
    assert!((yf - 0.5).abs() < 1e-14);
}

/// Bus/252 without a calendar should error.
#[test]
fn test_bus_252_requires_calendar() {
    use finstack_quant_core::dates::{DayCount, DayCountContext};

    let start = d(2024, 1, 2);
    let end = d(2024, 7, 1);

    let result = DayCount::Bus252.year_fraction(start, end, DayCountContext::default());
    assert!(
        result.is_err(),
        "Bus/252 should error without a calendar in DayCountContext"
    );
}

#[test]
fn contractual_accrual_boundaries_are_not_business_day_adjusted() {
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let periods = build_periods(BuildPeriodsParams {
        start: d(2024, 8, 31),
        end: d(2025, 8, 31),
        frequency: Tenor::annual(),
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::Following,
        calendar_id: Some("weekends_only"),
        grid: finstack_quant_core::dates::GridMode::Natural,
        day_count: DayCount::Act365F,
        payment_lag_days: 0,
        end_is_termination_date: Some(true),
        fixing_calendar_id: None,
        reset_lag_days: None,
        adjust_accrual_dates: false,
    })
    .expect("schedule should build");

    assert_eq!(periods.len(), 1);
    let period = periods[0];
    assert_eq!(period.get_accrual_start(), d(2024, 8, 31));
    assert_eq!(period.get_accrual_end(), d(2025, 8, 31));
    assert_eq!(period.get_payment_date(), d(2025, 9, 1));
    assert_eq!(
        periods
            .iter()
            .map(|period| period.get_payment_date())
            .collect::<Vec<_>>(),
        vec![d(2025, 9, 1)]
    );
}

/// Swap accruals (ISDA 2006 §4.10 / ARRC conventions): accrual boundaries
/// are business-day adjusted, so a weekend-spanning period end accrues to the
/// rolled date and the day-count fraction reflects the adjusted boundaries.
#[test]
fn swap_accrual_boundaries_follow_the_business_day_roll() {
    use finstack_quant_cashflows::builder::{
        CashFlowSchedule, CouponType, ScheduleParams, StepUpCouponSpec,
    };
    use finstack_quant_core::cashflow::CFKind;
    use rust_decimal_macros::dec;

    // 2025-03-06 (Thu) -> 2025-09-06 (Sat): the second quarterly accrual end
    // falls on a Saturday and rolls to Monday 2025-09-08 under MF/usny.
    let issue = d(2025, 3, 6);
    let maturity = d(2025, 9, 6);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let build = |params: ScheduleParams| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(notional, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .step_up_cf(StepUpCouponSpec {
                coupon_type: CouponType::Cash,
                initial_rate: dec!(0.04),
                step_schedule: Vec::new(),
                schedule: params,
            })
            .expect("valid step up cf");
        b.build(None, None).expect("schedule builds")
    };

    let bond_style = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        calendar_id: Some("usny".into()),
        ..quarterly_act360().get_input()
    })
    .expect("valid schedule conventions");
    let swap = build(
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            adjust_accrual_dates: true,
            ..bond_style.get_input()
        })
        .expect("valid schedule conventions"),
    );
    let bond = build(bond_style);

    let last_coupon_yf = |s: &CashFlowSchedule| {
        s.get_flows()
            .iter()
            .rfind(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
            .expect("coupon present")
            .get_accrual_factor()
    };

    // Adjusted accrual: [2025-06-06, 2025-09-08) = 94 days on Act/360.
    let swap_yf = last_coupon_yf(&swap);
    assert!(
        (swap_yf - 0.2611111111111111).abs() < 1e-12,
        "a swap leg must accrue to the adjusted boundary: got {swap_yf}, want {}",
        0.2611111111111111
    );

    // Unadjusted accrual: [2025-06-06, 2025-09-06) = 92 days on Act/360.
    let bond_yf = last_coupon_yf(&bond);
    assert!(
        (bond_yf - 0.25555555555555554).abs() < 1e-12,
        "unadjusted accrual must use the raw boundary: got {bond_yf}, want {}",
        0.25555555555555554
    );
}

#[test]
fn preceding_adjusted_february_termination_matches_coupon_emission() {
    use finstack_quant_cashflows::builder::{
        BuildPeriodsParams, build_periods, build_single_period, period_accrual,
    };
    use finstack_quant_cashflows::builder::{
        CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
    };
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind};

    let issue = d(2024, 9, 1);
    let maturity = d(2025, 3, 1);
    let schedule = ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::semi_annual(),
        day_count: DayCount::ThirtyE360Isda,
        business_day_convention: BusinessDayConvention::Preceding,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: true,
    })
    .expect("valid schedule conventions");
    let params =
        BuildPeriodsParams::from_schedule(&schedule, issue, maturity, None, None, Some(true));
    let periods = build_periods(params).expect("periods");
    let single = build_single_period(params).expect("single period");
    assert_eq!(periods.len(), 1);
    assert_eq!(single.get_accrual_start(), d(2024, 8, 30));
    assert_eq!(single.get_accrual_end(), d(2025, 2, 28));
    let expected = 0.49444444444444446;
    assert!((single.get_accrual_year_fraction() - expected).abs() < 1e-12);
    assert!((periods[0].get_accrual_year_fraction() - expected).abs() < 1e-12);
    // A partial interval must not inherit the final February exception.
    let partial = period_accrual(&single, single.get_accrual_start(), d(2025, 1, 31))
        .expect("partial accrual");
    assert!((partial - 0.4166666666666667).abs() < 1e-12);

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("money"),
            d(2024, 8, 30),
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::new(5, 2),
            schedule,
        })
        .expect("valid fixed cf");
    let built = builder.build(None, None).expect("cashflows");
    let coupon = built
        .get_flows()
        .iter()
        .find(|flow| flow.get_accrual().is_some())
        .expect("coupon");
    assert!((coupon.get_accrual_factor() - expected).abs() < 1e-12);
    assert!((coupon.get_amount().amount() - 24722.222222222223).abs() < 1e-8);
}

#[test]
fn public_period_builders_reject_negative_lags_without_panicking() {
    use finstack_quant_cashflows::builder::{
        BuildPeriodsParams, build_periods, build_single_period,
    };

    let schedule = quarterly_act360();
    let base = BuildPeriodsParams::from_schedule(
        &schedule,
        d(2025, 1, 15),
        d(2025, 4, 15),
        None,
        None,
        Some(true),
    );
    for lag in [-2, i32::MIN] {
        let reset = BuildPeriodsParams {
            fixing_calendar_id: Some("weekends_only"),
            reset_lag_days: Some(lag),
            ..base
        };
        assert!(build_periods(reset).is_err());
        assert!(build_single_period(reset).is_err());
        let payment = BuildPeriodsParams {
            payment_lag_days: lag,
            ..base
        };
        assert!(build_periods(payment).is_err());
        assert!(build_single_period(payment).is_err());
    }
    for end in [base.start, d(2024, 12, 15)] {
        let invalid = BuildPeriodsParams { end, ..base };
        assert!(build_periods(invalid).is_err());
        assert!(build_single_period(invalid).is_err());
    }
}

#[test]
fn icma_eom_requires_a_month_end_reference_anchor() {
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let mut schedule = quarterly_act360();
    schedule
        .update(|input| input.frequency = Tenor::monthly())
        .expect("valid schedule update");
    schedule
        .update(|input| input.day_count = DayCount::ActActIsma)
        .expect("valid schedule update");
    schedule
        .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
        .expect("valid schedule update");
    schedule
        .update(|input| input.grid = finstack_quant_core::dates::GridMode::EndOfMonth)
        .expect("valid schedule update");
    schedule.set_stub(StubKind::ShortBack);
    let params = BuildPeriodsParams::from_schedule(
        &schedule,
        d(2025, 1, 15),
        d(2025, 5, 15),
        None,
        None,
        Some(true),
    );
    let error = build_periods(params).expect_err("ambiguous EOM grid");
    assert!(error.to_string().contains("month-end"));

    schedule.set_stub(StubKind::ShortFront);
    let params = BuildPeriodsParams::from_schedule(
        &schedule,
        d(2025, 1, 15),
        d(2025, 5, 31),
        None,
        None,
        Some(true),
    );
    let periods = build_periods(params).expect("month-end anchored ICMA front stub");
    assert_eq!(
        periods.first().expect("front stub").get_accrual_start(),
        d(2025, 1, 15)
    );
    assert_eq!(
        periods.last().expect("last coupon").get_accrual_end(),
        d(2025, 5, 31)
    );
    for period in &periods[1..] {
        assert!((period.get_accrual_year_fraction() - 0.08333333333333333).abs() < 1e-12);
    }
}

/// Explicit nominal anchor disambiguates June 30 on a 30th vs 31st roll.
#[test]
fn icma_grid_keeps_the_roll_day_of_the_explicit_anchor() {
    use finstack_quant_cashflows::builder::{IcmaGrid, icma_coupon_period, icma_year_fraction};
    use finstack_quant_core::dates::GridMode;

    let semi_annual = Tenor::semi_annual();
    let quarterly = Tenor::quarterly();
    // Days are counted by hand: 31 March days over twice a 182- or 181-day coupon.
    for (frequency, as_of, first_end, anchor, stub, previous, (start, end), expected) in [
        (
            semi_annual,
            d(2026, 3, 1),
            d(2026, 6, 30),
            d(2026, 12, 30),
            StubKind::ShortFront,
            d(2025, 12, 30),
            (d(2026, 3, 1), d(2026, 4, 1)),
            0.085_164_835_164_835_17,
        ),
        (
            semi_annual,
            d(2026, 3, 1),
            d(2026, 6, 30),
            d(2026, 12, 31),
            StubKind::ShortFront,
            d(2025, 12, 31),
            (d(2026, 3, 1), d(2026, 4, 1)),
            0.085_635_359_116_022_1,
        ),
        // February 28 clamps the 30th.
        (
            semi_annual,
            d(2025, 12, 1),
            d(2026, 2, 28),
            d(2026, 8, 30),
            StubKind::ShortFront,
            d(2025, 8, 30),
            (d(2025, 8, 30), d(2026, 8, 30)),
            1.0,
        ),
        // Both ends of the first coupon are month-ends on a 30th roll.
        (
            quarterly,
            d(2026, 7, 15),
            d(2026, 9, 30),
            d(2026, 12, 30),
            StubKind::ShortFront,
            d(2026, 6, 30),
            (d(2026, 6, 30), d(2026, 12, 30)),
            0.5,
        ),
        // A final short coupon does not set the roll day.
        (
            semi_annual,
            d(2026, 3, 1),
            d(2026, 6, 15),
            d(2026, 12, 15),
            StubKind::ShortFront,
            d(2025, 12, 15),
            (d(2025, 12, 15), d(2026, 12, 15)),
            1.0,
        ),
    ] {
        let coupon_period =
            icma_coupon_period(as_of, first_end, frequency, stub, GridMode::Natural, anchor)
                .expect("coupon period");
        let grid = IcmaGrid {
            coupon_period,
            anchor,
        };
        assert_eq!(grid.coupon_period, (previous, first_end));
        let years = icma_year_fraction(
            DayCount::ActActIsma,
            Some(frequency),
            Some(grid),
            start,
            end,
        )
        .expect("year fraction");
        assert!((years - expected).abs() < 1e-15, "{first_end}: {years}");
    }
}
