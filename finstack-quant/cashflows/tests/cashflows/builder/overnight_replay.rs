use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, OvernightIndexConstraintApplication, OvernightObservationSchedule,
    OvernightRateConstraints,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, WEEKENDS_ONLY};
use time::Month;

fn january(day: u8) -> Date {
    Date::from_calendar_date(2025, Month::January, day).expect("valid January 2025 date")
}

fn constant_rate(_: &finstack_quant_cashflows::builder::OvernightObservationSlice) -> Result<f64> {
    Ok(0.05)
}

#[test]
fn leading_weekend_carry_reuses_one_day_fixing_as_weight_grows() {
    let schedule = OvernightObservationSchedule::compile(
        january(4),
        january(7),
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("weekend-start observations");
    assert_eq!(schedule.observations()[0].observation_date, january(3));
    assert_eq!(schedule.observations()[0].weight_days, 2);
    let mut accumulator = schedule
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("accumulator");
    let mut seen = Vec::new();
    let mut replay = None;
    for cutoff in [january(5), january(6), january(7)] {
        replay = Some(
            schedule
                .advance(&mut accumulator, cutoff, |slice| {
                    seen.push(slice.observation_date);
                    Ok(if slice.observation_date == january(3) {
                        0.03
                    } else {
                        0.04
                    })
                })
                .expect("incremental carry replay"),
        );
    }
    assert_eq!(seen, vec![january(3), january(6)]);
    let expected = ((1.0 + 0.03 * 2.0 / 360.0) * (1.0 + 0.04 / 360.0) - 1.0) * 360.0 / 3.0;
    let replay = replay.expect("replayed through the final cutoff");
    assert!((replay.projected_rate - expected).abs() < 1e-12);
}

#[test]
fn in_arrears_compiles_business_observations_with_weekend_weight() {
    let start = january(6); // Monday
    let end = january(13); // Monday
    let schedule = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("in-arrears observations compile");

    let observations = schedule.observations();
    assert_eq!(observations.len(), 5);
    assert_eq!(
        observations
            .iter()
            .map(|slice| slice.observation_date.day())
            .collect::<Vec<_>>(),
        vec![6, 7, 8, 9, 10]
    );
    assert_eq!(
        observations
            .iter()
            .map(|slice| slice.weight_days)
            .collect::<Vec<_>>(),
        vec![1, 1, 1, 1, 3]
    );

    let replay = schedule
        .accumulator(360.0, OvernightRateConstraints::default())
        .and_then(|mut acc| schedule.advance(&mut acc, end, constant_rate))
        .expect("full replay");
    let expected =
        ((1.0_f64 + 0.05 / 360.0).powi(4) * (1.0 + 0.05 * 3.0 / 360.0) - 1.0) * 360.0 / 7.0;
    assert!((replay.projected_rate - expected).abs() < 1e-12);
    assert_eq!(replay.projected_rate, replay.constrained_rate);
    assert_eq!(replay.weight_days, 7);
}

#[test]
fn lookback_moves_observations_and_keeps_accrual_weights() {
    let start = january(6);
    let end = january(13);
    let schedule = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
        &WEEKENDS_ONLY,
    )
    .expect("lookback observations compile");

    assert_eq!(
        schedule
            .observations()
            .iter()
            .map(|slice| slice.observation_date.day())
            .collect::<Vec<_>>(),
        vec![2, 3, 6, 7, 8]
    );
    assert_eq!(
        schedule
            .observations()
            .iter()
            .map(|slice| (slice.weight_start.day(), slice.weight_days))
            .collect::<Vec<_>>(),
        vec![(6, 1), (7, 1), (8, 1), (9, 1), (10, 3)]
    );
}

#[test]
fn lockout_freezes_only_from_the_contractual_cutoff() {
    let start = january(6);
    let end = january(13);
    let schedule = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        &WEEKENDS_ONLY,
    )
    .expect("lockout observations compile");

    assert_eq!(
        schedule
            .observations()
            .iter()
            .map(|slice| slice.observation_date.day())
            .collect::<Vec<_>>(),
        vec![6, 7, 8, 8, 8]
    );

    let mut seen = Vec::new();
    schedule
        .accumulator(360.0, OvernightRateConstraints::default())
        .and_then(|mut acc| {
            schedule.advance(&mut acc, january(9), |slice| {
                seen.push(slice.observation_date.day());
                Ok(0.05)
            })
        })
        .expect("pre-cutoff partial replay");
    assert_eq!(seen, vec![6, 7, 8]);
}

#[test]
fn observation_shift_moves_rates_weights_and_partial_cutoff() {
    let start = january(13); // Monday
    let end = january(20); // Monday
    let shift_days = 2;
    let schedule = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days },
        &WEEKENDS_ONLY,
    )
    .expect("observation-shift schedule compiles");

    assert_eq!(
        schedule.observations()[0].weight_start,
        start
            .add_business_days(-2, &WEEKENDS_ONLY)
            .expect("shift start")
    );
    assert_eq!(
        schedule
            .observations()
            .iter()
            .map(|slice| (slice.observation_date.day(), slice.weight_days))
            .collect::<Vec<_>>(),
        vec![(9, 1), (10, 3), (13, 1), (14, 1), (15, 1)]
    );

    let mut seen = Vec::new();
    let partial = schedule
        .accumulator(360.0, OvernightRateConstraints::default())
        .and_then(|mut acc| {
            schedule.advance(&mut acc, january(15), |slice| {
                seen.push((slice.observation_date.day(), slice.weight_days));
                Ok(0.05)
            })
        })
        .expect("shifted partial replay");
    assert_eq!(seen, vec![(9, 1), (10, 3)]);
    assert_eq!(partial.weight_days, 4);
}

#[test]
fn observation_shift_rejects_a_positive_period_with_an_empty_observation_window() {
    let method = FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 };
    let error = OvernightObservationSchedule::compile(
        january(11), // Saturday
        january(12), // Sunday: both endpoints shift to Thursday January 9.
        method,
        &WEEKENDS_ONLY,
    )
    .expect_err("a positive coupon cannot be annualized over zero observation days");
    assert!(
        error
            .to_string()
            .contains("empty shifted observation window")
    );

    let empty =
        OvernightObservationSchedule::compile(january(11), january(11), method, &WEEKENDS_ONLY)
            .expect("a genuinely empty contractual period remains valid");
    let result = empty
        .accumulator(360.0, OvernightRateConstraints::default())
        .and_then(|mut acc| empty.advance(&mut acc, january(11), constant_rate))
        .expect("empty replay");
    assert_eq!(result.weight_days, 0);
    assert_eq!(result.projected_rate, 0.0);
}

#[test]
fn observation_shift_rejects_an_empty_partial_window_without_advancing_state() {
    let schedule = OvernightObservationSchedule::compile(
        january(11),
        january(14),
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        &WEEKENDS_ONLY,
    )
    .expect("full shifted period has one observation day");
    let mut state = schedule
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("empty accumulator");
    let before = format!("{state:?}");
    let error = schedule
        .advance(&mut state, january(12), constant_rate)
        .expect_err("positive contractual accrual cannot report a zero-weight rate");
    assert!(
        error
            .to_string()
            .contains("empty shifted observation window")
    );
    assert_eq!(
        format!("{state:?}"),
        before,
        "failed advance must preserve state"
    );
    let result = schedule
        .advance(&mut state, january(14), constant_rate)
        .expect("complete replay remains possible after validation failure");
    assert_eq!(result.weight_days, 1);
    assert!((result.projected_rate - 0.05).abs() < 1e-12);
}

#[test]
fn daily_and_period_index_bounds_apply_at_different_levels() {
    let start = january(6);
    let end = january(9);
    let schedule = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::SimpleAverage,
        &WEEKENDS_ONLY,
    )
    .expect("simple-average observations compile");
    let observed_rate = |slice: &finstack_quant_cashflows::builder::OvernightObservationSlice| {
        Ok(match slice.observation_date.day() {
            6 => 0.00,
            7 => 0.04,
            _ => 0.20,
        })
    };
    let bounds = |application| OvernightRateConstraints {
        application,
        index_floor_bp: Some(300.0),
        index_cap_bp: Some(500.0),
    };

    let daily = schedule
        .accumulator(360.0, bounds(OvernightIndexConstraintApplication::Daily))
        .and_then(|mut acc| schedule.advance(&mut acc, end, observed_rate))
        .expect("daily constrained replay");
    let period = schedule
        .accumulator(360.0, bounds(OvernightIndexConstraintApplication::Period))
        .and_then(|mut acc| schedule.advance(&mut acc, end, observed_rate))
        .expect("period constrained replay");

    assert!((daily.projected_rate - 0.08).abs() < 1e-12);
    assert!((period.projected_rate - 0.08).abs() < 1e-12);
    assert!((daily.constrained_rate - 0.04).abs() < 1e-12);
    assert!((period.constrained_rate - 0.05).abs() < 1e-12);
}

#[test]
fn partial_replay_clips_weekend_weight_without_changing_fixing_tenor() {
    let start = january(10); // Friday
    let end = january(14); // Tuesday
    let schedule = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("in-arrears observations compile");
    assert_eq!(schedule.observations()[0].weight_days, 3);

    let mut seen = Vec::new();
    let replay = schedule
        .accumulator(
            // Sunday exercise
            360.0,
            OvernightRateConstraints::default(),
        )
        .and_then(|mut acc| {
            schedule.advance(&mut acc, january(12), |slice| {
                seen.push((slice.observation_date, slice.weight_days));
                Ok(0.05)
            })
        })
        .expect("partial weekend replay");

    assert_eq!(seen, vec![(january(10), 2)]);
    assert_eq!(replay.weight_days, 2);
    assert!((replay.projected_rate - 0.05).abs() < 1e-12);
}

#[test]
fn weekend_only_window_preserves_the_same_fixing_as_a_longer_prefix() {
    for method in [
        FloatingLegCompounding::SimpleAverage,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
    ] {
        let short =
            OvernightObservationSchedule::compile(january(4), january(6), method, &WEEKENDS_ONLY)
                .expect("weekend window");
        let long =
            OvernightObservationSchedule::compile(january(4), january(7), method, &WEEKENDS_ONLY)
                .expect("longer window");
        assert_eq!(short.observations().len(), 1);
        assert_eq!(
            short.observations()[0].observation_date,
            if matches!(
                method,
                FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 }
            ) {
                january(1)
            } else {
                january(3)
            }
        );
        let direct = short
            .accumulator(360.0, OvernightRateConstraints::default())
            .and_then(|mut acc| short.advance(&mut acc, january(6), constant_rate))
            .expect("weekend replay");
        let prefix = long
            .accumulator(360.0, OvernightRateConstraints::default())
            .and_then(|mut acc| long.advance(&mut acc, january(6), constant_rate))
            .expect("prefix replay");
        assert_eq!(direct, prefix);
        assert_eq!(direct.weight_days, 2);
        assert!((direct.projected_rate - 0.05).abs() < 1e-12);
    }
}

#[test]
fn overflow_and_wrong_schedule_fail_without_changing_accumulated_state() {
    for (method, rate) in [
        (FloatingLegCompounding::SimpleAverage, f64::MAX),
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            1e150,
        ),
    ] {
        let schedule =
            OvernightObservationSchedule::compile(january(6), january(13), method, &WEEKENDS_ONLY)
                .expect("schedule");
        let mut state = schedule
            .accumulator(360.0, OvernightRateConstraints::default())
            .expect("accumulator");
        let initial = format!("{state:?}");
        assert!(
            schedule
                .advance(&mut state, january(13), |_| Ok(rate))
                .is_err()
        );
        assert_eq!(
            format!("{state:?}"),
            initial,
            "failed advance must preserve state"
        );
        let different = OvernightObservationSchedule::compile(
            january(6),
            january(13),
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
            &WEEKENDS_ONLY,
        )
        .expect("different schedule");
        assert!(
            different
                .advance(&mut state, january(13), constant_rate)
                .is_err()
        );
        assert_eq!(
            format!("{state:?}"),
            initial,
            "rejected schedule must preserve state"
        );
        schedule
            .clone()
            .advance(&mut state, january(13), constant_rate)
            .expect("cloned original schedule");
    }
}
