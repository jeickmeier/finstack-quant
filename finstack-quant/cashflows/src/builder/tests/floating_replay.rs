//! Fixed references use an independent 60-digit Decimal ledger with contractual
//! calendar dates and a weekends-only business day count. Allow binary rounding
//! of rates and overnight compounding, scaled for the 100-million cases.

use super::*;
use crate::builder::specs::{FloatingLegCompounding, OvernightIndexConstraintApplication};
use finstack_quant_core::dates::WEEKENDS_ONLY;
use time::macros::date;

fn economics() -> FloatingCouponEconomics {
    FloatingCouponEconomics {
        cash_fraction: 0.4,
        pik_fraction: 0.6,
        rate_params: FloatingRateParams {
            spread_bp: 100.0,
            ..Default::default()
        },
    }
}

#[test]
fn term_fixing_precedes_and_does_not_capture_accrual_notional() {
    let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: date!(2025 - 01 - 15),
            accrual_end: date!(2025 - 04 - 15),
            payment_date: date!(2025 - 04 - 15),
            day_count: DayCount::Act360,
            day_count_context: DayCountContext::default(),
            accrual_factor: 0.25,
        },
        economics(),
        FloatingRateObservation::Term {
            reset_date: date!(2025 - 01 - 13),
        },
        Vec::new(),
    )
    .expect("term coupon compiles");
    let mut state = FloatingCouponReplayState::default();
    coupon
        .observe_term(&mut state, 0.03)
        .expect("reset fixes the index");
    assert_eq!(state.notional(), None);

    // Principal has changed from 100 to 108 between reset and accrual
    // start. The locked rate remains 3%, while the new balance is used.
    coupon
        .capture_notional(&mut state, 108.0)
        .expect("accrual start captures balance");
    let replayed = coupon.settle(&state).expect("coupon settles");
    let projected = coupon
        .settle_index_rate(108.0, 0.03, 0.03, coupon.period().accrual_factor)
        .expect("deterministic projection settles");
    assert_eq!(replayed, projected);
    assert!((replayed.all_in_rate - 0.04).abs() < 1.0e-12);
    assert!((replayed.total_amount - 1.08).abs() < 1.0e-12);
    assert!((replayed.cash_amount - 0.432).abs() < 1.0e-12);
    assert!((replayed.pik_amount - 0.648).abs() < 1.0e-12);
}

#[test]
fn adjusted_payment_may_precede_unadjusted_accrual_end() {
    let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: date!(2024 - 01 - 31),
            accrual_end: date!(2024 - 03 - 31),
            payment_date: date!(2024 - 03 - 29),
            day_count: DayCount::Act360,
            day_count_context: DayCountContext::default(),
            accrual_factor: 0.16666666666666666,
        },
        economics(),
        FloatingRateObservation::Term {
            reset_date: date!(2024 - 01 - 29),
        },
        Vec::new(),
    )
    .expect("business-day-adjusted payment compiles");

    let mut state = FloatingCouponReplayState::default();
    coupon
        .observe_term(&mut state, 0.03)
        .expect("term rate fixes");
    coupon
        .capture_notional(&mut state, 100.0)
        .expect("notional is captured");
    let settled = coupon.settle(&state).expect("coupon settles");
    assert!((settled.total_amount - 0.6666666666666666).abs() < 1.0e-12);
    let after_cash_payment = coupon
        .accrued_amount(&state, date!(2024 - 03 - 30))
        .expect("PIK remains accrued until its contractual end");
    assert!((after_cash_payment - 0.6555555555555556).abs() < 1e-12);
    assert_eq!(
        coupon
            .accrued_amount(&state, date!(2024 - 03 - 31))
            .expect("both entitlements settled"),
        0.0,
    );
}

#[test]
fn overnight_incremental_state_matches_one_shot_coupon_settlement() {
    let start = date!(2025 - 01 - 06);
    let middle = date!(2025 - 01 - 09);
    let end = date!(2025 - 01 - 13);
    let observations = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        &WEEKENDS_ONLY,
    )
    .expect("overnight observations compile");
    let constraints = OvernightRateConstraints {
        application: OvernightIndexConstraintApplication::Daily,
        index_floor_bp: Some(100.0),
        index_cap_bp: Some(600.0),
    };
    let mut overnight_economics = economics();
    overnight_economics.rate_params.index_floor_bp = constraints.index_floor_bp;
    overnight_economics.rate_params.index_cap_bp = constraints.index_cap_bp;
    let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: start,
            accrual_end: end,
            payment_date: end,
            day_count: DayCount::Act360,
            day_count_context: DayCountContext::default(),
            accrual_factor: 0.019444444444444445,
        },
        overnight_economics,
        FloatingRateObservation::Overnight {
            schedule: observations.clone(),
            day_count_basis: 360.0,
            constraints,
        },
        Vec::new(),
    )
    .expect("overnight coupon compiles");
    let fixings = std::collections::BTreeMap::from([
        (date!(2025 - 01 - 06), 0.026),
        (date!(2025 - 01 - 07), 0.027),
        (date!(2025 - 01 - 08), 0.028),
        (date!(2025 - 01 - 09), 0.029),
        (date!(2025 - 01 - 10), 0.030),
    ]);
    let observed = |slice: &OvernightObservationSlice| Ok(fixings[&slice.observation_date]);
    let one_shot = observations
        .accumulator(360.0, constraints)
        .and_then(|mut acc| observations.advance(&mut acc, end, observed))
        .expect("one-shot replay");
    let mut state = FloatingCouponReplayState::default();
    coupon
        .capture_notional(&mut state, 108.0)
        .expect("capture notional");
    coupon
        .advance_overnight(&mut state, middle, observed)
        .expect("first replay segment");
    coupon
        .advance_overnight(&mut state, end, observed)
        .expect("second replay segment");
    let replayed = coupon.settle(&state).expect("coupon settles");
    let projected = coupon
        .settle_index_rate(
            108.0,
            one_shot.constrained_rate,
            one_shot.projected_rate,
            coupon.period().accrual_factor,
        )
        .expect("one-shot coupon settles");
    // Two-day cutoff freezes the Wednesday fixing through the weekend.
    for settlement in [&replayed, &projected] {
        assert!((settlement.projected_index_rate - 0.02757682986664506).abs() < 1e-12);
        assert!((settlement.total_amount - 0.07891134271995462).abs() < 1e-12);
    }
    assert!((replayed.projected_index_rate - projected.projected_index_rate).abs() < 1e-12);
    assert!((replayed.total_amount - projected.total_amount).abs() < 1e-12);
}

fn weekly_coupon(
    params: FloatingRateParams,
    application: OvernightIndexConstraintApplication,
) -> CompiledFloatingCoupon {
    CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: date!(2025 - 01 - 06),
            accrual_end: date!(2025 - 01 - 13),
            payment_date: date!(2025 - 01 - 13),
            day_count: DayCount::Act360,
            day_count_context: DayCountContext::default(),
            accrual_factor: 0.019444444444444445,
        },
        FloatingCouponEconomics {
            cash_fraction: 1.0,
            pik_fraction: 0.0,
            rate_params: params.clone(),
        },
        FloatingRateObservation::Overnight {
            schedule: OvernightObservationSchedule::compile(
                date!(2025 - 01 - 06),
                date!(2025 - 01 - 13),
                FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                &WEEKENDS_ONLY,
            )
            .expect("observations"),
            day_count_basis: 360.0,
            constraints: OvernightRateConstraints {
                application,
                index_floor_bp: params.index_floor_bp,
                index_cap_bp: params.index_cap_bp,
            },
        },
        Vec::new(),
    )
    .expect("coupon")
}

#[test]
fn daily_index_caps_preserve_compound_growth_and_all_in_bounds() {
    let params = FloatingRateParams {
        index_cap_bp: Some(500.0),
        ..Default::default()
    };
    let coupon = weekly_coupon(params.clone(), OvernightIndexConstraintApplication::Daily);
    let mut state = FloatingCouponReplayState::default();
    coupon
        .capture_notional(&mut state, 100_000_000.0)
        .expect("notional");
    coupon
        .advance_overnight(&mut state, coupon.period().accrual_end, |_| Ok(0.06))
        .expect("replay");
    let settlement = coupon.settle(&state).expect("settlement");
    assert!((settlement.total_amount - 97256.95033913259).abs() < 1e-7);
    assert!((settlement.all_in_rate - 0.050017860174411045).abs() < 1e-12);
    assert!(settlement.all_in_rate > 0.05);

    for (application, all_in_cap, expected_rate) in [
        (OvernightIndexConstraintApplication::Period, None, 0.05),
        (
            OvernightIndexConstraintApplication::Daily,
            Some(500.0),
            0.05,
        ),
    ] {
        let coupon = weekly_coupon(
            FloatingRateParams {
                all_in_cap_bp: all_in_cap,
                ..params.clone()
            },
            application,
        );
        let mut state = FloatingCouponReplayState::default();
        coupon
            .capture_notional(&mut state, 100.0)
            .expect("notional");
        coupon
            .advance_overnight(&mut state, coupon.period().accrual_end, |_| Ok(0.06))
            .expect("replay");
        assert!(
            (coupon.settle(&state).expect("settlement").all_in_rate - expected_rate).abs() < 1e-12
        );
    }
}

#[test]
fn negative_daily_index_floor_and_all_in_floor_remain_distinct() {
    let coupon = weekly_coupon(
        FloatingRateParams {
            index_floor_bp: Some(-100.0),
            ..Default::default()
        },
        OvernightIndexConstraintApplication::Daily,
    );
    let mut state = FloatingCouponReplayState::default();
    coupon
        .capture_notional(&mut state, 100.0)
        .expect("notional");
    coupon
        .advance_overnight(&mut state, coupon.period().accrual_end, |_| Ok(-0.02))
        .expect("replay");
    let settlement = coupon.settle(&state).expect("settlement");
    assert!((settlement.total_amount - (-0.019443055602708415)).abs() < 1e-12);
    assert!((settlement.all_in_rate - (-0.009999285738535757)).abs() < 1e-12);
    let coupon = weekly_coupon(
        FloatingRateParams {
            index_floor_bp: Some(-100.0),
            all_in_floor_bp: Some(0.0),
            ..Default::default()
        },
        OvernightIndexConstraintApplication::Daily,
    );
    let mut state = FloatingCouponReplayState::default();
    coupon
        .capture_notional(&mut state, 100.0)
        .expect("notional");
    coupon
        .advance_overnight(&mut state, coupon.period().accrual_end, |_| Ok(-0.02))
        .expect("replay");
    assert_eq!(coupon.settle(&state).expect("settlement").total_amount, 0.0);
}

#[test]
fn unfinished_overnight_coupons_cannot_settle() {
    let coupon = weekly_coupon(
        FloatingRateParams {
            spread_bp: 100.0,
            ..Default::default()
        },
        OvernightIndexConstraintApplication::Daily,
    );
    let mut state = FloatingCouponReplayState::default();
    coupon
        .capture_notional(&mut state, 100.0)
        .expect("notional");
    assert!(coupon.settle(&state).is_err());
    coupon
        .advance_overnight(&mut state, date!(2025 - 01 - 07), |_| Ok(0.03))
        .expect("partial replay");
    assert!(coupon.settle(&state).is_err());
    coupon
        .advance_overnight(&mut state, coupon.period().accrual_end, |_| Ok(0.03))
        .expect("full replay");
    assert!(
        (coupon.settle(&state).expect("settlement").total_amount - 0.07779027905098862).abs()
            < 1e-12
    );
}

#[test]
fn overnight_accrued_interest_rejects_stale_and_future_replay_state() {
    let coupon = weekly_coupon(
        Default::default(),
        OvernightIndexConstraintApplication::Daily,
    );
    let mut state = FloatingCouponReplayState::default();
    coupon
        .capture_notional(&mut state, 100.0)
        .expect("notional");
    coupon
        .advance_overnight(&mut state, date!(2025 - 01 - 08), |_| Ok(0.03))
        .expect("partial replay");
    assert!(
        coupon
            .accrued_amount(&state, date!(2025 - 01 - 07))
            .is_err()
    );
    assert!(
        coupon
            .accrued_amount(&state, date!(2025 - 01 - 09))
            .is_err()
    );
    assert!(
        (coupon
            .accrued_amount(&state, date!(2025 - 01 - 08))
            .expect("two fixings")
            - 0.016667361111111112)
            .abs()
            < 1e-12
    );
}

#[test]
fn contradictory_daily_bounds_and_inconsistent_accrual_are_rejected() {
    let coupon = weekly_coupon(
        FloatingRateParams {
            index_cap_bp: Some(500.0),
            ..Default::default()
        },
        OvernightIndexConstraintApplication::Daily,
    );
    let mut economics = coupon.economics().clone();
    economics.rate_params.index_cap_bp = Some(400.0);
    assert!(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            coupon.period(),
            economics,
            coupon.observation().clone(),
            Vec::new(),
        )
        .is_err()
    );
    let mut period = coupon.period();
    period.accrual_factor = 0.03888888888888889; // invalid fortnight for a weekly coupon
    assert!(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            period,
            coupon.economics().clone(),
            coupon.observation().clone(),
            Vec::new(),
        )
        .is_err()
    );
}

#[test]
fn duplicate_fixing_and_notional_errors_preserve_locked_state() {
    let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: date!(2025 - 01 - 06),
            accrual_end: date!(2025 - 01 - 13),
            payment_date: date!(2025 - 01 - 13),
            day_count: DayCount::Act360,
            day_count_context: DayCountContext::default(),
            accrual_factor: 0.019444444444444445,
        },
        economics(),
        FloatingRateObservation::Term {
            reset_date: date!(2025 - 01 - 06),
        },
        Vec::new(),
    )
    .expect("coupon");
    let mut state = FloatingCouponReplayState::default();
    coupon.observe_term(&mut state, 0.03).expect("fixing");
    coupon
        .capture_notional(&mut state, 100.0)
        .expect("notional");
    let before = coupon.settle(&state).expect("settlement");
    assert!((before.total_amount - 0.07777777777777778).abs() < 1e-12);
    assert!(coupon.observe_term(&mut state, 0.09).is_err());
    assert!(coupon.capture_notional(&mut state, 200.0).is_err());
    assert_eq!(coupon.settle(&state).expect("settlement"), before);
    assert_eq!(state.term_index_rate(), Some(0.03));
    assert_eq!(state.notional(), Some(100.0));
}

#[test]
fn act365l_balance_segment_uses_its_stored_contractual_denominator() {
    let period = FloatingCouponPeriod {
        accrual_start: date!(2023 - 12 - 01),
        accrual_end: date!(2023 - 12 - 15),
        payment_date: date!(2024 - 03 - 01),
        day_count: DayCount::Act365L,
        day_count_context: DayCountContext {
            frequency: Some(finstack_quant_core::dates::Tenor::quarterly()),
            ..Default::default()
        },
        // The original coupon ends in leap year 2024, although this
        // balance segment ends before the year boundary.
        accrual_factor: 0.03825136612021858,
    };
    let economics = FloatingCouponEconomics {
        cash_fraction: 1.0,
        pik_fraction: 0.0,
        rate_params: Default::default(),
    };
    let observation = FloatingRateObservation::Term {
        reset_date: period.accrual_start,
    };
    let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
        period,
        economics.clone(),
        observation.clone(),
        Vec::new(),
    )
    .expect("stored contractual leap denominator");
    let mut state = FloatingCouponReplayState::default();
    coupon.observe_term(&mut state, 0.05).expect("fixing");
    coupon
        .capture_notional(&mut state, 100.0)
        .expect("notional");
    assert!(
        (coupon
            .accrued_amount(&state, date!(2023 - 12 - 08))
            .expect("partial accrual")
            - 0.09562841530054644)
            .abs()
            < 1e-12
    );
    let mut invalid_period = period;
    invalid_period.accrual_factor = 0.038461538461538464;
    assert!(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            invalid_period,
            economics,
            observation,
            Vec::new(),
        )
        .is_err()
    );
}

#[test]
fn act365l_accrued_interest_keeps_the_full_coupon_leap_denominator() {
    use finstack_quant_core::dates::Tenor;
    for (start, end, cutoff, frequency, accrual_factor, expected) in [
        (
            date!(2023 - 03 - 01),
            date!(2024 - 03 - 01),
            date!(2023 - 04 - 01),
            Tenor::annual(),
            1.0,
            423497.2677595628,
        ),
        (
            date!(2023 - 12 - 01),
            date!(2024 - 03 - 01),
            date!(2023 - 12 - 15),
            Tenor::quarterly(),
            0.24863387978142076,
            191256.8306010929,
        ),
    ] {
        let context = DayCountContext {
            frequency: Some(frequency),
            coupon_period: Some((start, end)),
            ..Default::default()
        };
        let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
            FloatingCouponPeriod {
                accrual_start: start,
                accrual_end: end,
                payment_date: end,
                day_count: DayCount::Act365L,
                day_count_context: context,
                accrual_factor,
            },
            FloatingCouponEconomics {
                cash_fraction: 1.0,
                pik_fraction: 0.0,
                rate_params: Default::default(),
            },
            FloatingRateObservation::Term { reset_date: start },
            Vec::new(),
        )
        .expect("coupon");
        let mut state = FloatingCouponReplayState::default();
        coupon.observe_term(&mut state, 0.05).expect("fixing");
        coupon
            .capture_notional(&mut state, 100_000_000.0)
            .expect("notional");

        assert!(
            (coupon
                .accrued_amount(&state, cutoff)
                .expect("partial accrual")
                - expected)
                .abs()
                < 1e-7
        );
    }
}

#[test]
fn long_stub_replay_uses_each_explicit_nominal_denominator() {
    let start = date!(2025 - 01 - 15);
    let mid = date!(2025 - 07 - 15);
    let end = date!(2025 - 10 - 15);
    let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: start,
            accrual_end: end,
            payment_date: end,
            day_count: DayCount::ActActIsma,
            day_count_context: DayCountContext {
                frequency: Some(finstack_quant_core::dates::Tenor::semi_annual()),
                ..Default::default()
            },
            accrual_factor: 0.75,
        },
        FloatingCouponEconomics {
            cash_fraction: 1.0,
            pik_fraction: 0.0,
            rate_params: Default::default(),
        },
        FloatingRateObservation::Term { reset_date: start },
        vec![start, mid, date!(2026 - 01 - 15)],
    )
    .expect("explicit ICMA grid");
    let mut incomplete = coupon.period();
    incomplete.day_count_context.coupon_period = Some((start, mid));
    assert!(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            incomplete,
            coupon.economics().clone(),
            coupon.observation().clone(),
            Vec::new(),
        )
        .is_err()
    );
    let mut state = FloatingCouponReplayState::default();
    coupon.observe_term(&mut state, 0.1).expect("rate");
    coupon
        .capture_notional(&mut state, 1_000.)
        .expect("notional");
    for (date, expected) in [(mid, 50.0), (date!(2025 - 09 - 15), 66.84782608695652)] {
        let accrued = coupon
            .accrued_amount(&state, date)
            .expect("partial accrual");
        assert!((accrued - expected).abs() < 1e-12);
    }
}

#[test]
fn accrued_interest_retains_frequency_reference_period_and_calendar() {
    use finstack_quant_core::dates::Tenor;
    let start = date!(2024 - 03 - 01);
    let end = date!(2024 - 06 - 01);
    let cutoff = date!(2024 - 04 - 01);
    let context = DayCountContext {
        calendar: Some(&WEEKENDS_ONLY),
        frequency: Some(Tenor::quarterly()),
        coupon_period: Some((start, end)),
        ..Default::default()
    };
    // The quarter contains 92 calendar or 66 business days. At Apr 1,
    // 31 calendar or 21 business days have elapsed.
    for (day_count, accrual_factor, expected) in [
        (DayCount::Act365L, 0.25136612021857924, 423497.2677595628),
        (DayCount::ActActIsma, 0.25, 421195.652173913),
        (DayCount::Bus252, 0.2619047619047619, 416666.6666666667),
    ] {
        let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
            FloatingCouponPeriod {
                accrual_start: start,
                accrual_end: end,
                payment_date: end,
                day_count,
                day_count_context: context,
                accrual_factor,
            },
            FloatingCouponEconomics {
                cash_fraction: 1.0,
                pik_fraction: 0.0,
                rate_params: Default::default(),
            },
            FloatingRateObservation::Term { reset_date: start },
            Vec::new(),
        )
        .expect("coupon");
        let mut state = FloatingCouponReplayState::default();
        coupon.observe_term(&mut state, 0.05).expect("fixing");
        coupon
            .capture_notional(&mut state, 100_000_000.0)
            .expect("notional");
        assert!(
            (coupon
                .accrued_amount(&state, cutoff)
                .expect("partial accrual")
                - expected)
                .abs()
                < 1e-7
        );
    }
}
