use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, OvernightIndexConstraintApplication, OvernightObservationSchedule,
    OvernightRateConstraints,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, WEEKENDS_ONLY};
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
    assert_eq!(schedule.get_observations()[0].observation_date, january(3));
    assert_eq!(schedule.get_observations()[0].weight_days, 2);
    let mut accumulator = schedule
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("accumulator");
    let mut seen = Vec::new();
    let mut replay = None;
    for cutoff in [january(5), january(6), january(7)] {
        replay = Some(
            schedule
                .advance(&mut accumulator, cutoff, |slice| {
                    seen.push(slice.observation_date);
                    Ok(match slice.observation_date.day() {
                        3 => 0.03,
                        6 => 0.04,
                        other => unreachable!("unexpected fixing date {other}"),
                    })
                })
                .expect("incremental carry replay"),
        );
    }
    assert_eq!(seen, vec![january(3), january(6)]);
    // Independent 2-day 3% and 1-day 4% deposits on ACT/360.
    let expected = 0.03333555555555556;
    let replay = replay.expect("replayed through the final cutoff");
    assert!((replay.get_raw_rate().expect("positive weight") - expected).abs() < 1e-12);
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

    let observations = schedule.get_observations();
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
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .and_then(|mut acc| schedule.advance(&mut acc, end, constant_rate))
        .expect("full replay");
    // Four 1-day deposits and one 3-day deposit. Allow 1e-12 for
    // cancellation when annualizing the compounded weekly return.
    let expected = 0.05001786017441105;
    assert!((replay.get_raw_rate().expect("positive weight") - expected).abs() < 1e-12);
    assert_eq!(
        replay.get_raw_rate().expect("positive weight"),
        replay.get_bounded_rate().expect("complete parent")
    );
    assert_eq!(replay.get_weight_days(), 7);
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
            .get_observations()
            .iter()
            .map(|slice| slice.observation_date.day())
            .collect::<Vec<_>>(),
        vec![2, 3, 6, 7, 8]
    );
    assert_eq!(
        schedule
            .get_observations()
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
            .get_observations()
            .iter()
            .map(|slice| slice.observation_date.day())
            .collect::<Vec<_>>(),
        vec![6, 7, 8, 8, 8]
    );

    let mut seen = Vec::new();
    schedule
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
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

    assert_eq!(schedule.get_observations()[0].weight_start, january(9));
    assert_eq!(
        schedule
            .get_observations()
            .iter()
            .map(|slice| (slice.observation_date.day(), slice.weight_days))
            .collect::<Vec<_>>(),
        vec![(9, 1), (10, 3), (13, 1), (14, 1), (15, 1)]
    );

    let mut seen = Vec::new();
    let partial = schedule
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .and_then(|mut acc| {
            schedule.advance(&mut acc, january(15), |slice| {
                seen.push((slice.observation_date.day(), slice.weight_days));
                Ok(0.05)
            })
        })
        .expect("shifted partial replay");
    assert_eq!(seen, vec![(9, 1), (10, 3)]);
    assert_eq!(partial.get_weight_days(), 4);
}

/// Each accrual endpoint is counted back on its own, as ISDA defines the
/// observation period, so a weekend start and the Monday after it open the same
/// window.
#[test]
fn observation_shift_counts_each_endpoint_back_on_its_own() {
    let method = FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 };
    // Saturday January 11 less two business days is Thursday the 9th. Tuesday
    // the 14th less two is Friday the 10th.
    let schedule =
        OvernightObservationSchedule::compile(january(11), january(14), method, &WEEKENDS_ONLY)
            .expect("Saturday to Tuesday");
    let [only] = schedule.get_observations() else {
        panic!("one observation, got {:?}", schedule.get_observations())
    };
    assert_eq!(
        (only.observation_date, only.weight_start, only.weight_end),
        (january(9), january(9), january(10))
    );
    assert_eq!(
        (only.accrual_start, only.accrual_end),
        (january(13), january(14))
    );
    assert_eq!(only.weight_days, 1);

    let mut state = schedule
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("empty accumulator");
    let mut seen = Vec::new();
    for (cutoff, weight, rate) in [(11, 0, 0.0), (12, 0, 0.0), (13, 0, 0.0), (14, 1, 0.05)] {
        let replay = schedule
            .advance(&mut state, january(cutoff), |slice| {
                seen.push(slice.observation_date);
                Ok(0.05)
            })
            .expect("prefix replay");
        assert_eq!(replay.get_weight_days(), weight, "through January {cutoff}");
        if weight == 0 {
            assert_eq!(replay.get_raw_rate(), None);
            assert_eq!(replay.get_base_rate(), None);
            assert_eq!(replay.get_raw_growth(), 0.0);
            continue;
        }
        assert!((replay.get_raw_rate().expect("positive weight") - rate).abs() < 1e-13);
    }
    assert_eq!(seen, vec![january(9)]);

    // Friday the 10th less two is Wednesday the 8th. Saturday, Sunday and Monday
    // each less two are Thursday, so all three ends take one whole day.
    for end in [11, 12, 13] {
        let schedule = OvernightObservationSchedule::compile(
            january(10),
            january(end),
            method,
            &WEEKENDS_ONLY,
        )
        .expect("Friday start");
        assert_eq!(
            schedule
                .get_observations()
                .iter()
                .map(|slice| (slice.observation_date, slice.weight_days))
                .collect::<Vec<_>>(),
            vec![(january(8), 1)]
        );
    }

    for end in [12, 13] {
        let error = OvernightObservationSchedule::compile(
            january(11),
            january(end),
            method,
            &WEEKENDS_ONLY,
        )
        .expect_err("both endpoints count back to January 9");
        assert!(
            error.to_string().contains("empty observation window"),
            "{error}"
        );
    }

    OvernightObservationSchedule::compile(january(11), january(11), method, &WEEKENDS_ONLY)
        .expect_err("a complete overnight period must have positive length");
}

/// Five-day shift from Saturday February 15, 2025, before Presidents' Day.
#[test]
fn observation_shift_starts_after_a_long_weekend() {
    let day = |month, day| Date::from_calendar_date(2025, month, day).expect("2025 date");
    let sofr = finstack_quant_core::dates::calendar_by_id_strict("sofr").expect("SOFR calendar");
    let schedule = OvernightObservationSchedule::compile(
        day(Month::February, 15),
        day(Month::May, 15),
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 },
        sofr,
    )
    .expect("quarter from a long weekend");
    let mut state = schedule
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("empty accumulator");
    // February 15 to 18 all count back to Monday the 10th, and the 19th to the
    // 11th. May 15 counts back to May 8, 87 days after February 10.
    for (cutoff, weight, rate) in [(16, 0, 0.0), (18, 0, 0.0), (19, 1, 0.0403)] {
        let replay = schedule
            .advance(&mut state, day(Month::February, cutoff), |slice| {
                assert_eq!(slice.observation_date, day(Month::February, 10));
                Ok(0.0403)
            })
            .expect("prefix replay");
        assert_eq!(replay.get_weight_days(), weight);
        if weight == 0 {
            assert_eq!(replay.get_raw_rate(), None);
            assert_eq!(replay.get_base_rate(), None);
            assert_eq!(replay.get_raw_growth(), 0.0);
            continue;
        }
        assert!(
            (replay.get_raw_rate().expect("positive weight") - rate).abs() < 1e-13,
            "{cutoff}"
        );
    }
    let days: u32 = schedule
        .get_observations()
        .iter()
        .map(|slice| slice.weight_days)
        .sum();
    assert_eq!(days, 87);
}

/// Stopping a coupon early gives what a coupon ending there would earn, for
/// starts and stops across a weekend and the July 4 closure.
#[test]
fn replay_to_a_date_matches_a_period_ending_on_that_date() {
    let sofr = finstack_quant_core::dates::calendar_by_id_strict("sofr").expect("SOFR calendar");
    let day = |offset: i64| {
        Date::from_calendar_date(2025, Month::June, 27).expect("June 27, 2025")
            + time::Duration::days(offset)
    };
    let rate = |slice: &finstack_quant_cashflows::builder::OvernightObservationSlice| {
        Ok(0.04 + f64::from(slice.observation_date.day()) * 1e-4)
    };
    for method in [
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 0 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 1 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 },
    ] {
        for start in 0..12 {
            let coupon = OvernightObservationSchedule::compile(day(start), day(18), method, sofr)
                .expect("coupon");
            let mut state = coupon
                .accumulator(
                    360.0,
                    OvernightRateConstraints::unbounded(
                        OvernightIndexConstraintApplication::Period,
                    ),
                )
                .expect("accumulator");
            for end in start + 1..=18 {
                let replay = coupon
                    .advance(&mut state, day(end), rate)
                    .expect("prefix replay");
                let context = format!("{method:?} {} to {}", day(start), day(end));
                match OvernightObservationSchedule::compile(day(start), day(end), method, sofr) {
                    Ok(period) => {
                        let whole = period
                            .accumulator(
                                360.0,
                                OvernightRateConstraints::unbounded(
                                    OvernightIndexConstraintApplication::Period,
                                ),
                            )
                            .and_then(|mut acc| period.advance(&mut acc, day(end), rate))
                            .expect("whole period");
                        assert_eq!(
                            replay.get_weight_days(),
                            whole.get_weight_days(),
                            "{context}"
                        );
                        assert!(
                            (replay.get_raw_rate().expect("positive weight")
                                - whole.get_raw_rate().expect("positive weight"))
                            .abs()
                                < 1e-13,
                            "{context}"
                        );
                    }
                    Err(_) => assert_eq!(replay.get_weight_days(), 0, "{context}"),
                }
            }
        }
    }
}

/// ARRC SOFR floating-rate note matrix appendix, July 2 to 5, 2019: a five-day
/// observation shift reads 2.41% on June 25 and 2.43% on June 26, and annualizes
/// `(1 + 2.41%/360)(1 + 2.43%/360) - 1` over the two-day window.
#[test]
fn observation_shift_reproduces_the_arrc_holiday_example() {
    let day = |month, day| Date::from_calendar_date(2019, month, day).expect("2019 date");
    let usny = finstack_quant_core::dates::calendar_by_id_strict("usny").expect("calendar");
    let end = day(Month::July, 5);
    let schedule = OvernightObservationSchedule::compile(
        day(Month::July, 2),
        end,
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 },
        usny,
    )
    .expect("July 4 coupon");
    let replay = schedule
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .and_then(|mut acc| {
            schedule.advance(&mut acc, end, |slice| {
                Ok(
                    match (slice.observation_date.month(), slice.observation_date.day()) {
                        (Month::June, 25) => 0.0241,
                        (Month::June, 26) => 0.0243,
                        other => unreachable!("unexpected fixing date {other:?}"),
                    },
                )
            })
        })
        .expect("holiday coupon");
    assert_eq!(replay.get_weight_days(), 2);
    assert!((replay.get_raw_rate().expect("positive weight") - 0.024_200_813_375).abs() < 1e-13);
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
            8 => 0.20,
            other => unreachable!("unexpected fixing date {other}"),
        })
    };
    let bounds = |application| OvernightRateConstraints {
        application,
        index_floor_bp: Some(rust_decimal::Decimal::from(300)),
        index_cap_bp: Some(rust_decimal::Decimal::from(500)),
    };

    let daily = schedule
        .accumulator(360.0, bounds(OvernightIndexConstraintApplication::Daily))
        .and_then(|mut acc| schedule.advance(&mut acc, end, observed_rate))
        .expect("daily constrained replay");
    let period = schedule
        .accumulator(360.0, bounds(OvernightIndexConstraintApplication::Period))
        .and_then(|mut acc| schedule.advance(&mut acc, end, observed_rate))
        .expect("period constrained replay");

    assert!((daily.get_raw_rate().expect("positive weight") - 0.08).abs() < 1e-12);
    assert!((period.get_raw_rate().expect("positive weight") - 0.08).abs() < 1e-12);
    assert!((daily.get_bounded_rate().expect("complete parent") - 0.04).abs() < 1e-12);
    assert!((period.get_bounded_rate().expect("complete parent") - 0.05).abs() < 1e-12);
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
    assert_eq!(schedule.get_observations()[0].weight_days, 3);

    let mut seen = Vec::new();
    let replay = schedule
        .accumulator(
            // Sunday exercise
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .and_then(|mut acc| {
            schedule.advance(&mut acc, january(12), |slice| {
                seen.push((slice.observation_date, slice.weight_days));
                Ok(0.05)
            })
        })
        .expect("partial weekend replay");

    assert_eq!(seen, vec![(january(10), 3)]);
    assert_eq!(replay.get_weight_days(), 2);
    assert!((replay.get_raw_rate().expect("positive weight") - 0.05).abs() < 1e-12);
}

#[test]
fn weekend_only_window_preserves_the_same_fixing_as_a_longer_prefix() {
    for (method, expected_date) in [
        (FloatingLegCompounding::SimpleAverage, january(3)),
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            january(3),
        ),
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
            january(1),
        ),
    ] {
        let short =
            OvernightObservationSchedule::compile(january(4), january(6), method, &WEEKENDS_ONLY)
                .expect("weekend window");
        let long =
            OvernightObservationSchedule::compile(january(4), january(7), method, &WEEKENDS_ONLY)
                .expect("longer window");
        assert_eq!(short.get_observations().len(), 1);
        assert_eq!(short.get_observations()[0].observation_date, expected_date);
        let direct = short
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
            .and_then(|mut acc| short.advance(&mut acc, january(6), constant_rate))
            .expect("weekend replay");
        let prefix = long
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
            .and_then(|mut acc| long.advance(&mut acc, january(6), constant_rate))
            .expect("prefix replay");
        assert_eq!(direct.get_raw_growth(), prefix.get_raw_growth());
        assert_eq!(direct.get_base_rate(), prefix.get_base_rate());
        assert_eq!(direct.get_weight_days(), 2);
        assert!((direct.get_raw_rate().expect("positive weight") - 0.05).abs() < 1e-12);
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
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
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

#[test]
fn cutoff_freezes_one_quote_and_keeps_two_individual_factors() {
    // Two one-day increments of 0.1. Separate factors give H=0.21.
    let schedule = OvernightObservationSchedule::compile(
        january(6),
        january(8),
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
        &WEEKENDS_ONLY,
    )
    .expect("schedule");
    let mut state = schedule
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("state");
    let first = schedule
        .advance(&mut state, january(7), |block| {
            assert_eq!(block.observation_end, january(7));
            Ok(36.0)
        })
        .expect("first day");
    assert_eq!(first.get_raw_growth(), 0.1);
    assert_eq!(first.get_bounded_rate(), None);
    let mut cloned = state.clone();
    for checkpoint in [&mut state, &mut cloned] {
        let full = schedule
            .advance(checkpoint, january(8), |_| unreachable!("frozen quote"))
            .expect("cutoff");
        assert!((full.get_raw_growth() - 0.21).abs() < 1e-16);
        assert_eq!(full.get_weight_days(), 2);
    }
}

#[test]
fn model_growth_preserves_sub_decimal_increments_and_refuses_unresolved_updates() {
    for method in [
        FloatingLegCompounding::SimpleAverage,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    ] {
        let schedule =
            OvernightObservationSchedule::compile(january(6), january(8), method, &WEEKENDS_ONLY)
                .expect("schedule");
        let mut state = schedule
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Daily),
            )
            .expect("state");
        let tiny = schedule
            .advance(&mut state.clone(), january(7), |_| Ok(1e-28))
            .expect("native growth");
        // A single day at 1e-28 ACT/360 fits binary64, below Decimal scale 28.
        assert!((tiny.get_base_growth() - 2.777777777777778e-31).abs() < 1e-46);
        assert!(tiny.get_monetary_growth().is_err());
        let normal = schedule
            .advance(&mut state, january(7), |_| Ok(0.036))
            .expect("normal prefix");
        assert!(matches!(
            schedule.advance(&mut state, january(8), |_| Ok(1e-28)),
            Err(finstack_quant_core::Error::Computation(_))
        ));
        assert_eq!(
            schedule
                .advance(&mut state, january(7), |_| unreachable!())
                .expect("unchanged"),
            normal
        );
    }
}

#[test]
fn clipped_friday_quote_must_be_valid_on_its_full_benchmark_interval() {
    let schedule = OvernightObservationSchedule::compile(
        january(10),
        january(11),
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("clipped coupon");
    let mut state = schedule
        .accumulator(
            360.0,
            OvernightRateConstraints {
                application: OvernightIndexConstraintApplication::Daily,
                index_floor_bp: Some(rust_decimal::Decimal::ZERO),
                index_cap_bp: None,
            },
        )
        .expect("state");
    schedule
        .advance(&mut state, january(11), |block| {
            assert_eq!(block.observation_end, january(13));
            assert_eq!(block.weight_days, 1);
            Ok(-120.0)
        })
        .expect_err("three-day raw benchmark gross is zero");
}

#[test]
fn observation_block_limit_is_inclusive() {
    // Exactly 20,000 complete weeks on a weekends-only calendar.
    let last = Date::from_calendar_date(2408, Month::April, 28).expect("Monday");
    let overflow = Date::from_calendar_date(2408, Month::April, 29).expect("Tuesday");
    let compile = |end| {
        OvernightObservationSchedule::compile(
            january(6),
            end,
            FloatingLegCompounding::SimpleAverage,
            &WEEKENDS_ONLY,
        )
    };
    assert_eq!(
        compile(last)
            .expect("100,000 blocks")
            .get_observations()
            .len(),
        100_000
    );
    assert!(
        compile(overflow)
            .expect_err("excess block")
            .to_string()
            .contains("100000")
    );
}
