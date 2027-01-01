//! Schedule controls and IMM grids.
//!
//! `GridMode::QuarterlyImm` selects third Wednesdays of March, June,
//! September and December at the specified leg frequency. The selected
//! stub retains the supplied contractual endpoints. CDS products choose
//! their own date regime (record CALIBRATION-FRAMEWORK-007, O7).
//!
//! Reference: CME IMM date rules.

use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
use finstack_quant_cashflows::builder::{CashFlowSchedule, ScheduleParams};
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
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

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), day)
        .expect("valid test date")
}

fn roll_params(
    start: Date,
    end: Date,
    grid: finstack_quant_core::dates::GridMode,
) -> BuildPeriodsParams<'static> {
    BuildPeriodsParams {
        start,
        end,
        frequency: Tenor::quarterly(),
        stub: StubKind::ShortBack,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only"),
        fixing_calendar_id: None,
        end_is_termination_date: Some(true),
        day_count: DayCount::Act360,
        payment_lag_days: 0,
        reset_lag_days: None,
        adjust_accrual_dates: false,
        grid,
    }
}

#[test]
fn imm_roll_rule_pins_third_wednesday_grid() {
    // 2025 third Wednesdays: Mar-19, Jun-18, Sep-17, Dec-17. A back-stub IMM
    // leg is anchored on its on-cycle start (record CORE-CONVENTIONS-008 #6).
    assert!(
        build_periods(roll_params(
            d(2025, 1, 15),
            d(2025, 12, 31),
            finstack_quant_core::dates::GridMode::QuarterlyImm
        ))
        .is_err(),
        "an off-cycle start cannot anchor the IMM grid"
    );
    let periods = build_periods(roll_params(
        d(2025, 3, 19),
        d(2025, 12, 31),
        finstack_quant_core::dates::GridMode::QuarterlyImm,
    ))
    .expect("IMM schedule builds");

    let starts: Vec<Date> = periods.iter().map(|p| p.get_accrual_start()).collect();
    let ends: Vec<Date> = periods.iter().map(|p| p.get_accrual_end()).collect();
    assert_eq!(
        starts,
        vec![
            d(2025, 3, 19),
            d(2025, 6, 18),
            d(2025, 9, 17),
            d(2025, 12, 17)
        ],
        "IMM grid rolls on third Wednesdays from the on-cycle start"
    );
    assert_eq!(
        ends,
        vec![
            d(2025, 6, 18),
            d(2025, 9, 17),
            d(2025, 12, 17),
            d(2025, 12, 31)
        ]
    );
    for period in &periods {
        assert_eq!(period.get_payment_date(), period.get_accrual_end());
    }
}

fn fixed_schedule(
    start: Date,
    end: Date,
    params: ScheduleParams,
    payment_window: Option<(Date, CouponType)>,
) -> CashFlowSchedule {
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).expect("money"),
            start,
            start,
            end,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::new(5, 2),
            schedule: params,
        })
        .expect("valid fixed cf");
    if let Some((window_start, split)) = payment_window {
        let _ = builder
            .add_payment_window(window_start, end, split)
            .expect("valid add payment window");
    }
    builder.build(None, None).expect("coupon schedule")
}

#[test]
fn imm_coupons_accrue_through_off_grid_maturity() {
    // A back-stub IMM leg starts on the IMM lattice; its maturity may be
    // off-grid (the declared stub side).
    let mut params = quarterly_act360();
    params
        .update(|input| input.grid = finstack_quant_core::dates::GridMode::QuarterlyImm)
        .expect("valid schedule update");
    params.set_stub(StubKind::ShortBack);
    params
        .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
        .expect("valid schedule update");
    // IMM dates bound three 91-day ACT/360 quarters and a 14-day stub.
    // A second horizon contains only the 45-day stub. Both are USD 1m at
    // 5%, with 1e-8 USD for year fraction rounding.
    for (start, end, expected) in [
        (
            d(2025, 3, 19),
            d(2025, 12, 31),
            vec![
                (d(2025, 6, 18), CFKind::Fixed, 12638.888888888889),
                (d(2025, 9, 17), CFKind::Fixed, 12638.888888888889),
                (d(2025, 12, 17), CFKind::Fixed, 12638.888888888889),
                (d(2025, 12, 31), CFKind::Stub, 1944.4444444444443),
            ],
        ),
        (
            d(2025, 9, 17),
            d(2025, 11, 1),
            vec![(d(2025, 11, 1), CFKind::Stub, 6250.0)],
        ),
    ] {
        let schedule = fixed_schedule(start, end, params.clone(), None);
        let coupons: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|flow| matches!(flow.get_kind(), CFKind::Fixed | CFKind::Stub))
            .collect();
        assert_eq!(coupons.len(), expected.len());
        for (coupon, (payment, kind, cash)) in coupons.iter().zip(expected) {
            assert_eq!(coupon.get_date(), payment);
            assert_eq!(coupon.get_kind(), kind);
            assert!((coupon.get_amount().amount() - cash).abs() < 1e-8);
        }
        assert_eq!(
            coupons
                .last()
                .expect("terminal coupon")
                .get_accrual()
                .as_ref()
                .expect("accrual")
                .get_end(),
            end
        );
    }
}

#[test]
fn imm_roll_rule_honours_the_leg_frequency_and_stub() {
    // A semi-annual leg rolled on IMM dates, generated backward from its
    // on-cycle maturity: regular periods run IMM to IMM six months apart and
    // only the declared front stub opens an irregular period.
    let mut params = quarterly_act360();
    params
        .update(|input| input.frequency = Tenor::semi_annual())
        .expect("valid schedule update");
    params.set_stub(StubKind::ShortFront);
    params
        .update(|input| input.grid = finstack_quant_core::dates::GridMode::QuarterlyImm)
        .expect("valid schedule update");
    params
        .update(|input| input.business_day_convention = BusinessDayConvention::Unadjusted)
        .expect("valid schedule update");
    let start = d(2025, 1, 15);
    let end = d(2026, 3, 18);

    let periods = build_periods(BuildPeriodsParams::from_schedule(
        &params,
        start,
        end,
        None,
        None,
        Some(true),
    ))
    .expect("semi-annual IMM periods");
    let bounds: Vec<(Date, Date)> = periods
        .iter()
        .map(|period| (period.get_accrual_start(), period.get_accrual_end()))
        .collect();
    assert_eq!(
        bounds,
        vec![
            (start, d(2025, 3, 19)),
            (d(2025, 3, 19), d(2025, 9, 17)),
            (d(2025, 9, 17), end),
        ]
    );

    let schedule = fixed_schedule(start, end, params, None);
    let kinds: Vec<CFKind> = schedule
        .get_flows()
        .iter()
        .filter(|flow| matches!(flow.get_kind(), CFKind::Fixed | CFKind::Stub))
        .map(|flow| flow.get_kind())
        .collect();
    assert_eq!(kinds, vec![CFKind::Stub, CFKind::Fixed, CFKind::Fixed]);
}

#[test]
fn imm_roll_rule_merges_a_long_front_stub() {
    // The March 2025 IMM date is dropped, so the front stub runs from the start
    // to June: 154 days on ACT/360.
    let mut params = quarterly_act360();
    params.set_stub(StubKind::LongFront);
    params
        .update(|input| {
            input.grid = finstack_quant_core::dates::GridMode::QuarterlyImm;
            input.business_day_convention = BusinessDayConvention::Unadjusted;
        })
        .expect("valid schedule update");
    let start = d(2025, 1, 15);
    let end = d(2025, 12, 17);

    let periods = build_periods(BuildPeriodsParams::from_schedule(
        &params,
        start,
        end,
        None,
        None,
        Some(true),
    ))
    .expect("quarterly IMM periods");
    let bounds: Vec<(Date, Date)> = periods
        .iter()
        .map(|period| (period.get_accrual_start(), period.get_accrual_end()))
        .collect();
    assert_eq!(
        bounds,
        vec![
            (start, d(2025, 6, 18)),
            (d(2025, 6, 18), d(2025, 9, 17)),
            (d(2025, 9, 17), end),
        ]
    );
    assert!((periods[0].get_accrual_year_fraction() - 0.42777777777777776).abs() < 1e-15);

    let schedule = fixed_schedule(start, end, params, None);
    let kinds: Vec<CFKind> = schedule
        .get_flows()
        .iter()
        .filter(|flow| matches!(flow.get_kind(), CFKind::Fixed | CFKind::Stub))
        .map(|flow| flow.get_kind())
        .collect();
    assert_eq!(kinds, vec![CFKind::Stub, CFKind::Fixed, CFKind::Fixed]);
}

#[test]
fn natural_grid_preserves_plain_tenor_dates() {
    let periods = build_periods(roll_params(
        d(2024, 1, 10),
        d(2024, 7, 10),
        finstack_quant_core::dates::GridMode::Natural,
    ))
    .expect("plain schedule builds");
    let ends: Vec<Date> = periods.iter().map(|p| p.get_accrual_end()).collect();
    assert_eq!(ends, vec![d(2024, 4, 10), d(2024, 7, 10)]);
}

#[test]
fn schedule_requires_complete_conventions_and_rejects_retired_fields() {
    let params = quarterly_act360();
    let wire = serde_json::to_value(&params).expect("schedule");
    assert_eq!(wire["grid"], "natural");
    for key in [
        "grid",
        "day_count",
        "stub",
        "business_day_convention",
        "frequency",
        "adjust_accrual_dates",
    ] {
        let mut missing = wire.clone();
        missing
            .as_object_mut()
            .expect("schedule object")
            .remove(key);
        assert!(
            serde_json::from_value::<ScheduleParams>(missing).is_err(),
            "{key}"
        );
    }
    for key in ["roll_rule", "end_of_month", "unknown"] {
        let mut extra = wire.clone();
        extra[key] = serde_json::json!(false);
        assert!(
            serde_json::from_value::<ScheduleParams>(extra).is_err(),
            "{key}"
        );
    }
    let mut invalid = wire;
    invalid["grid"] = serde_json::json!("cds_imm");
    assert!(serde_json::from_value::<ScheduleParams>(invalid).is_err());
}

#[test]
fn invalid_schedule_edits_preserve_all_prior_conventions() {
    let mut schedule = quarterly_act360();
    let error = schedule
        .update(|input| {
            input.frequency = Tenor::monthly();
            input.grid = finstack_quant_core::dates::GridMode::QuarterlyImm;
            input.payment_lag_days = 2;
        })
        .expect_err("monthly frequency cannot follow quarterly IMM");
    assert!(error.to_string().contains("IMM"));
    assert_eq!(schedule.get_frequency(), Tenor::quarterly());
    assert_eq!(
        schedule.get_grid(),
        finstack_quant_core::dates::GridMode::Natural
    );
    assert_eq!(schedule.get_payment_lag_days(), 0);
}
