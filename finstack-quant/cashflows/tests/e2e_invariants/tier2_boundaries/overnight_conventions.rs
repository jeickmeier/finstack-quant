//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Area 6:
//! Overnight Engine, Floating Replay & Rate Index Conventions.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CompiledFloatingCoupon, CouponType, FloatingCouponSpec,
    FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication,
    OvernightObservationSchedule, OvernightRateConstraints, PrincipalEventSpec,
    overnight_day_count_basis, project_overnight_rate, term_index_interval, term_reset_date,
    validate_projection_tenor,
};
use finstack_quant_core::Error;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, Tenor, WEEKENDS_ONLY, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use proptest::prelude::*;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    assert_input_err_contains, assert_validation_err_contains, d, quarterly_act360, usd_i,
};

#[test]
fn tier2_overnight_advance_atomic_rollback_on_all_error_modes() {
    let start = d(2025, Month::January, 6);
    let mid = d(2025, Month::January, 10);
    let end = d(2025, Month::January, 17);
    let sched = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("compile");
    let other_sched = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("separate schedule with identical args");

    let mut acc = sched
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("accumulator");
    let snap = sched
        .advance(&mut acc, mid, |_| Ok(0.04))
        .expect("initial advance");
    assert!(snap.get_weight_days() > 0);

    let assert_unchanged =
        |s: &OvernightObservationSchedule,
         acc: &mut finstack_quant_cashflows::builder::OvernightRateAccumulator,
         at: Date,
         expected: &finstack_quant_cashflows::builder::OvernightRateReplay,
         label: &str| {
            let cur = s
                .advance(acc, at, |_| {
                    unreachable!("unexpected callback at same date")
                })
                .expect("snapshot readable");
            assert_eq!(
                cur.get_raw_rate().expect("positive weight").to_bits(),
                expected.get_raw_rate().expect("positive weight").to_bits(),
                "{label}: projected_rate mutated on error"
            );
            assert_eq!(
                cur.get_base_rate().expect("positive prefix").to_bits(),
                expected.get_base_rate().expect("positive prefix").to_bits(),
                "{label}: constrained_rate mutated on error"
            );
            assert_eq!(
                cur.get_weight_days(),
                expected.get_weight_days(),
                "{label}: weight_days mutated"
            );
        };

    // (a) Callback returns Err on first slice AND mid-batch (slice 0 succeeds on Jan 10, slice 2 fails on Jan 14!).
    assert_validation_err_contains(
        sched.advance(&mut acc, end, |_| Err(Error::Validation("boom".into()))),
        "boom",
    );
    assert_unchanged(&sched, &mut acc, mid, &snap, "callback Err slice 0");

    assert_validation_err_contains(
        sched.advance(&mut acc, end, |sl| {
            if sl.observation_date == d(2025, Month::January, 14) {
                Err(Error::Validation("boom-mid-batch".into()))
            } else {
                Ok(0.05)
            }
        }),
        "boom-mid-batch",
    );
    assert_unchanged(
        &sched,
        &mut acc,
        mid,
        &snap,
        "callback Err mid-batch slice 2",
    );

    // (b) Callback returns NaN (slice 0 and mid-batch slice 2).
    assert_validation_err_contains(sched.advance(&mut acc, end, |_| Ok(f64::NAN)), "finite");
    assert_unchanged(&sched, &mut acc, mid, &snap, "callback NaN slice 0");
    assert_validation_err_contains(
        sched.advance(&mut acc, end, |sl| {
            if sl.observation_date == d(2025, Month::January, 14) {
                Ok(f64::NAN)
            } else {
                Ok(0.05)
            }
        }),
        "finite",
    );
    assert_unchanged(&sched, &mut acc, mid, &snap, "callback NaN mid-batch");

    // (c) Negative compounded factor (1 + r * d / B <= 0) — slice 0 and mid-batch slice 2.
    assert_validation_err_contains(sched.advance(&mut acc, end, |_| Ok(-400.0)), "factor");
    assert_unchanged(&sched, &mut acc, mid, &snap, "negative factor slice 0");
    assert_validation_err_contains(
        sched.advance(&mut acc, end, |sl| {
            if sl.observation_date == d(2025, Month::January, 14) {
                Ok(-400.0)
            } else {
                Ok(0.05)
            }
        }),
        "factor",
    );
    assert_unchanged(&sched, &mut acc, mid, &snap, "negative factor mid-batch");

    // (d) Annualized overflow rate (1e308) — slice 0 and mid-batch (Jan 14 & Jan 15 -> product overflows +inf!).
    assert_validation_err_contains(sched.advance(&mut acc, end, |_| Ok(1e308)), "finite");
    assert_unchanged(&sched, &mut acc, mid, &snap, "overflow rate slice 0");
    assert_validation_err_contains(
        sched.advance(&mut acc, end, |sl| {
            if sl.observation_date >= d(2025, Month::January, 14) {
                Ok(1e308)
            } else {
                Ok(0.05)
            }
        }),
        "finite",
    );
    assert_unchanged(&sched, &mut acc, mid, &snap, "overflow rate mid-batch");

    // (e) Backward date < accrued_through.
    assert_validation_err_contains(
        sched.advance(&mut acc, d(2025, Month::January, 8), |_| Ok(0.04)),
        "must lie in",
    );
    assert_unchanged(&sched, &mut acc, mid, &snap, "backward date");

    // (f) Date > contractual_end.
    assert_validation_err_contains(
        sched.advance(&mut acc, d(2025, Month::January, 20), |_| Ok(0.04)),
        "must lie in",
    );
    assert_unchanged(&sched, &mut acc, mid, &snap, "past end");

    // (g) Separately compiled identical schedule (Arc::ptr_eq mismatch).
    assert_validation_err_contains(
        other_sched.advance(&mut acc, end, |_| Ok(0.04)),
        "different",
    );
    assert_unchanged(&sched, &mut acc, mid, &snap, "different schedule Arc");

    // (h) Continuing carry-slice rollback: advance to Sat Jan 11 (clipping Friday's 3-day slice),
    //     then advance to Tue Jan 14 failing on Mon Jan 13 -> MUST roll back cleanly to Sat Jan 11!
    let mut carry_acc = acc.clone();
    let snap_sat = sched
        .advance(&mut carry_acc, d(2025, Month::January, 11), |_| Ok(0.045))
        .expect("advance to Sat Jan 11");
    assert_validation_err_contains(
        sched.advance(&mut carry_acc, d(2025, Month::January, 14), |sl| {
            if sl.observation_date == d(2025, Month::January, 13) {
                Err(Error::Validation("fail-after-carry".into()))
            } else {
                Ok(0.045)
            }
        }),
        "fail-after-carry",
    );
    assert_unchanged(
        &sched,
        &mut carry_acc,
        d(2025, Month::January, 11),
        &snap_sat,
        "continuing carry-slice rollback",
    );
    // Advancing past carry failure succeeds and matches one-shot replay!
    let carry_final = sched
        .advance(&mut carry_acc, end, |_| Ok(0.045))
        .expect("advance after carry rollback");
    let mut carry_oneshot_acc = sched
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("carry oneshot acc");
    let carry_oneshot = sched
        .advance(&mut carry_oneshot_acc, end, |sl| {
            Ok(if sl.observation_date < d(2025, Month::January, 10) {
                0.04
            } else {
                0.045
            })
        })
        .expect("carry oneshot");
    assert!(
        (carry_final.get_raw_rate().expect("positive weight")
            - carry_oneshot.get_raw_rate().expect("positive weight"))
        .abs()
            < 1e-13
    );

    // Clone of the SAME schedule shares the Arc and succeeds validly to end, matching one-shot advance!
    let cloned_sched = sched.clone();
    let final_res = cloned_sched
        .advance(&mut acc, end, |_| Ok(0.04))
        .expect("valid advance after rollbacks");
    let mut oneshot_acc = sched
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("oneshot acc");
    let oneshot = sched
        .advance(&mut oneshot_acc, end, |_| Ok(0.04))
        .expect("oneshot");
    assert!(
        (final_res.get_raw_rate().expect("positive weight")
            - oneshot.get_raw_rate().expect("positive weight"))
        .abs()
            < 1e-13
    );

    // (i) Shifted empty window: Sat..Mon fails at compile. Sat..Tue compiles, and through
    //     Sunday its window [Jan 2, Jan 2) is still empty: no fixing, weight or growth yet.
    assert_validation_err_contains(
        OvernightObservationSchedule::compile(
            d(2025, Month::January, 4),
            d(2025, Month::January, 6),
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
            &WEEKENDS_ONLY,
        ),
        "empty",
    );
    let shift_sched = OvernightObservationSchedule::compile(
        d(2025, Month::January, 4),
        d(2025, Month::January, 7),
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        &WEEKENDS_ONLY,
    )
    .expect("shifted weekend-to-tuesday schedule");
    let mut shift_acc = shift_sched
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("shift acc");
    let opening = shift_sched
        .advance(&mut shift_acc, d(2025, Month::January, 5), |_| {
            unreachable!("no fixing before Monday")
        })
        .expect("empty prefix");
    assert_eq!(
        (opening.get_weight_days(), opening.get_raw_rate()),
        (0, None)
    );
}

#[test]
fn tier2_overnight_compile_and_accumulator_validation_boundaries() {
    let start = d(2025, Month::January, 6);
    let end = d(2025, Month::January, 13);

    // Compile error boundaries.
    assert_validation_err_contains(
        OvernightObservationSchedule::compile(
            end,
            start,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            &WEEKENDS_ONLY,
        ),
        "precedes",
    );
    assert_validation_err_contains(
        OvernightObservationSchedule::compile(
            start,
            end,
            FloatingLegCompounding::Simple,
            &WEEKENDS_ONLY,
        ),
        "overnight",
    );
    assert_validation_err_contains(
        OvernightObservationSchedule::compile(
            start,
            end,
            FloatingLegCompounding::CompoundedWithObservationShift {
                shift_days: u32::MAX,
            },
            &WEEKENDS_ONLY,
        ),
        "exceeds",
    );
    assert_validation_err_contains(
        OvernightObservationSchedule::compile(
            start,
            end,
            FloatingLegCompounding::CompoundedInArrears {
                lookback_days: u32::MAX,
            },
            &WEEKENDS_ONLY,
        ),
        "exceeds",
    );
    // 5 business observations in Jan 6..13 -> cutoff_days == 5 fails, cutoff_days == 0 succeeds!
    assert_validation_err_contains(
        OvernightObservationSchedule::compile(
            start,
            end,
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 5 },
            &WEEKENDS_ONLY,
        ),
        "lockout must leave",
    );
    let cut0 = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("cutoff 0 succeeds");
    assert_eq!(cut0.get_observations().len(), 5);

    OvernightObservationSchedule::compile(
        start,
        start,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect_err("empty complete parent");

    // overnight_day_count_basis rejects non-Act360/Act365F.
    for dc in [
        DayCount::Thirty360,
        DayCount::ActAct,
        DayCount::ActActIsma,
        DayCount::Act365L,
        DayCount::Bus252,
    ] {
        assert_validation_err_contains(overnight_day_count_basis(dc), "overnight");
    }

    // accumulator rejects invalid basis / floor > cap.
    for bad_basis in [366.0, 0.0, -360.0, f64::NAN, f64::INFINITY] {
        assert_validation_err_contains(
            cut0.accumulator(
                bad_basis,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            ),
            "day_count_basis",
        );
    }
    assert_validation_err_contains(
        cut0.accumulator(
            360.0,
            OvernightRateConstraints {
                application: OvernightIndexConstraintApplication::Daily,
                index_floor_bp: Some(rust_decimal::Decimal::from(500)),
                index_cap_bp: Some(rust_decimal::Decimal::from(400)),
            },
        ),
        "floor",
    );
    // Idempotent same-date advance does NOT invoke callback; AND carry-slice across
    // Sat Jan 11 -> Sun Jan 12 -> Mon Jan 13 invokes observation_rate ONCE for Friday Jan 10!
    let mut acc = cut0
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("acc");
    let mid = d(2025, Month::January, 9);
    let r1 = cut0.advance(&mut acc, mid, |_| Ok(0.04)).expect("first");
    let mut second_calls = 0usize;
    let r2 = cut0
        .advance(&mut acc, mid, |_| {
            second_calls += 1;
            Ok(0.99)
        })
        .expect("idempotent second");
    assert_eq!(second_calls, 0);
    assert_eq!(
        r1.get_raw_rate().expect("positive weight").to_bits(),
        r2.get_raw_rate().expect("positive weight").to_bits()
    );

    // Advance through Fri Jan 10 (Thu slice completes), then Sat -> Sun -> Mon:
    // Friday's observation_date (2025-01-10) MUST be queried ONCE on Sat and NEVER re-queried on Sun/Mon!
    let _ = cut0
        .advance(&mut acc, d(2025, Month::January, 10), |_| Ok(0.04))
        .expect("to Fri");
    let mut fri_calls = 0usize;
    for day in [
        d(2025, Month::January, 11),
        d(2025, Month::January, 12),
        d(2025, Month::January, 13),
    ] {
        let _ = cut0
            .advance(&mut acc, day, |sl| {
                if sl.observation_date == d(2025, Month::January, 10) {
                    fri_calls += 1;
                }
                Ok(0.042)
            })
            .expect("carry advance");
    }
    assert_eq!(
        fri_calls, 1,
        "clipped carry slice Sat -> Sun -> Mon MUST invoke observation_rate exactly ONCE for Friday"
    );
}

#[test]
fn tier2_overnight_sofr_holiday_observation_end_shift_and_multisegment_constraints() {
    let sofr_cal = calendar_by_id_strict("sofr").expect("sofr calendar");
    let good_friday = d(2025, Month::April, 18);

    // 1. "sofr" holiday calendar spanning Good Friday 2025-04-18 (lookback = 0):
    //    Thu 2025-04-17 carries 4 calendar days across Good Friday + weekend to Mon 2025-04-21!
    let span_gf = OvernightObservationSchedule::compile(
        d(2025, Month::April, 14),
        d(2025, Month::April, 22),
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        sofr_cal,
    )
    .expect("compile across Good Friday");
    assert!(
        span_gf
            .get_observations()
            .iter()
            .all(|s| s.observation_date != good_friday),
        "Good Friday must not be an observation date on sofr calendar"
    );
    let thu_slice = span_gf
        .get_observations()
        .iter()
        .find(|s| s.observation_date == d(2025, Month::April, 17))
        .expect("Thu Apr 17 slice");
    assert_eq!(thu_slice.observation_end, d(2025, Month::April, 21));
    assert_eq!(thu_slice.weight_days, 4);

    // 2. Final slice boundary when window_end == Good Friday 2025-04-18 (a holiday!):
    //    Final slice (Thu 2025-04-17) MUST still have observation_end == 2025-04-21 (NOT out-of-bounds panic or Apr 18)!
    let end_on_gf = OvernightObservationSchedule::compile(
        d(2025, Month::April, 14),
        good_friday,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        sofr_cal,
    )
    .expect("compile ending on Good Friday");
    let last_slice = end_on_gf.get_observations().last().expect("last slice");
    assert_eq!(last_slice.observation_date, d(2025, Month::April, 17));
    assert_eq!(last_slice.observation_end, d(2025, Month::April, 21));
    assert_eq!(last_slice.weight_days, 1);

    // 3. ObservationShift (shift_days: 2) across Good Friday on "sofr":
    //    Daily incremental advance() matches one-shot replay() across every single day!
    let shift_start = d(2025, Month::April, 14);
    let shift_end = d(2025, Month::April, 24);
    let shift_gf = OvernightObservationSchedule::compile(
        shift_start,
        shift_end,
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        sofr_cal,
    )
    .expect("compile shift=2 across Good Friday");
    // Dated SOFR inputs across Good Friday. April 17 carries through April 21.
    let quotes = [
        (d(2025, Month::April, 10), 1, 0.038),
        (d(2025, Month::April, 11), 3, 0.0385),
        (d(2025, Month::April, 14), 1, 0.04),
        (d(2025, Month::April, 15), 1, 0.0405),
        (d(2025, Month::April, 16), 1, 0.041),
        (d(2025, Month::April, 17), 4, 0.0415),
        (d(2025, Month::April, 21), 1, 0.0385),
    ];
    let observed = shift_gf.get_observations();
    assert_eq!(observed.len(), quotes.len());
    for (slice, (date, weight, _)) in observed.iter().zip(quotes) {
        assert_eq!(slice.observation_date, date);
        assert_eq!(slice.weight_days, weight);
    }
    let rate_fn = |sl: &finstack_quant_cashflows::builder::OvernightObservationSlice| {
        Ok(quotes
            .iter()
            .find(|(date, _, _)| *date == sl.observation_date)
            .expect("dated fixing")
            .2)
    };
    let mut acc = shift_gf
        .accumulator(
            360.0,
            OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
        )
        .expect("shift acc");
    for (cur, weight, expected) in [
        (d(2025, Month::April, 15), 1, 0.038),
        (d(2025, Month::April, 16), 4, 0.038378047916666665),
        (d(2025, Month::April, 17), 5, 0.03870584971537037),
        (d(2025, Month::April, 18), 6, 0.039008503436219456),
        (d(2025, Month::April, 19), 6, 0.039008503436219456),
        (d(2025, Month::April, 20), 6, 0.039008503436219456),
        (d(2025, Month::April, 21), 6, 0.039008503436219456),
        (d(2025, Month::April, 22), 7, 0.03929681091828545),
        (d(2025, Month::April, 23), 11, 0.04010950161827434),
        (d(2025, Month::April, 24), 12, 0.0399793085144217),
    ] {
        let inc = shift_gf
            .advance(&mut acc, cur, rate_fn)
            .expect("shift daily advance");
        let mut oneshot_acc = shift_gf
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
            .expect("shift oneshot acc");
        let oneshot = shift_gf
            .advance(&mut oneshot_acc, cur, rate_fn)
            .expect("shift oneshot");
        assert_eq!(inc.get_weight_days(), oneshot.get_weight_days());
        assert!(
            (inc.get_raw_rate().expect("positive weight")
                - oneshot.get_raw_rate().expect("positive weight"))
            .abs()
                < 1e-13,
            "shift=2 Good Friday mismatch on {cur}: {} vs {}",
            inc.get_raw_rate().expect("positive weight"),
            oneshot.get_raw_rate().expect("positive weight")
        );

        assert_eq!(inc.get_weight_days(), weight, "shifted weight at {cur}");
        assert!(
            (inc.get_raw_rate().expect("positive weight") - expected).abs() < 1e-13,
            "rate at {cur}"
        );
    }

    // 4. CashFlowBuilder overnight multi-segment dispatch (mid-period draw splitting period into 2 segments)
    //    + BINDING Daily vs Period cap/floor + independent coupon values + RateCutoff fixing dedup!
    let issue = d(2025, Month::January, 15);
    let draw_date = d(2025, Month::March, 1);
    let mat = d(2025, Month::April, 15);
    // Curve with steep step inside Q1: ~2.0% in Jan-Feb, ~6.5% in Mar-Apr so [350bp, 450bp] binds
    // asymmetrically on Daily (clamps low AND high days) vs Period (clamps full-period compounded avg)!
    let p_mid = 0.9975031223974601;
    let p_end = 0.989431245931904;
    let fwd = ForwardCurve::builder("USD-SOFR")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, p_mid),
            (0.25, p_end),
            (0.5, 0.9734829192842289),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("stepped SOFR curve");
    let market = MarketContext::new().insert(fwd).expect("market");

    let build_2seg = |app: OvernightIndexConstraintApplication, comp: FloatingLegCompounding| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(
                    draw_date,
                    draw_date,
                    usd_i(150_000),
                    usd_i(-150_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: Some(CurveId::new("USD-SOFR")),
                    spread_bp: dec!(100),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: Some(dec!(350)),
                    index_cap_bp: Some(dec!(450)),
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: Some(app),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("sofr".into()),
                    compounding: comp,
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            })
            .expect("valid floating cf");
        b.build(Some(&market), Some(issue))
            .expect("build overnight schedule")
    };

    let s_daily_2seg = build_2seg(
        OvernightIndexConstraintApplication::Daily,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    );
    let s_period_2seg = build_2seg(
        OvernightIndexConstraintApplication::Period,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    );
    // Offline 60-digit Decimal replay of the supplied log-linear knots.
    // March 1 clips the Feb 28 to March 3 carry after its first day.
    // Both balances contribute to a single posting for the original parent.
    for (schedule, units, cash) in [
        (
            &s_daily_2seg,
            [0.005662039759594431, 0.006915051274927893],
            2294.9667946914164,
        ),
        (
            &s_period_2seg,
            [0.003836692355022087, 0.009344953400102345],
            2719.907585527795,
        ),
    ] {
        let coupons = schedule.coupons().collect::<Vec<_>>();
        assert_eq!(coupons.len(), 1);
        assert_eq!(coupons[0].get_date(), mat);
        assert!((coupons[0].get_amount().amount() - cash).abs() < 1e-6);
        let parts = &schedule.get_meta().coupon_calculations[0].contributions;
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].end, draw_date);
        for (part, expected) in parts.iter().zip(units) {
            assert!(
                (part.unit_growth.to_f64().expect("finite unit growth") - expected).abs() < 1e-13
            );
        }
    }

    // 5. CashFlowBuilder SINGLE-SEGMENT overnight fast path (`segments.len() == 1`, `with_draw = false`):
    //    Use a stepped curve whose final 5 days drop from 6.5% to 2.0% so:
    //    - `s_no_cut` (Period, [350bp, 450bp]) averages ~4.00% (unclamped at period level)
    //    - `s_cut3` (Period, RateCutoff(3), [350bp, 450bp]) locks the final 3 bdays at 6.5% -> ~4.25%
    //      (unambiguously != `s_no_cut`, catching both wrong cutoff fixing AND dropped compounding days!)
    //    - `s_daily_1seg` (Daily, [350bp, 450bp]) clamps 2.0%->3.5% and 6.5%->4.5% -> ~3.94% != `s_no_cut`
    //    - A binding period cap changes the final all-in rate. Raw growth
    //      remains observable on the original parent, with no single reset.
    let p_tail_85 = 0.9903248857917801;
    let p_tail_90 = 0.9900498337491681;
    let fwd_tail = ForwardCurve::builder("USD-SOFR")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, p_mid),
            (0.2361111111111111, p_tail_85),
            (0.25, p_tail_90),
            (0.5, 0.9851119396030626),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("stepped-tail SOFR curve");
    let market_tail = MarketContext::new().insert(fwd_tail).expect("market tail");

    let build_1seg = |app: OvernightIndexConstraintApplication,
                      comp: FloatingLegCompounding,
                      floor_bp: Decimal,
                      cap_bp: Decimal| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: Some(CurveId::new("USD-SOFR")),
                    spread_bp: dec!(100),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: Some(floor_bp),
                    index_cap_bp: Some(cap_bp),
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: Some(app),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("sofr".into()),
                    compounding: comp,
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            })
            .expect("valid floating cf");
        b.build(Some(&market_tail), Some(issue))
            .expect("build 1-segment overnight schedule")
    };

    let verify_1seg = |sched: &CashFlowSchedule,
                       exp_raw_growth: f64,
                       exp_all_in: f64,
                       exp_amt: f64,
                       label: &str| {
        let coupons = sched.coupons().collect::<Vec<_>>();
        assert_eq!(coupons.len(), 1);
        let c = coupons[0];
        assert_eq!(c.get_date(), mat);
        let got_amt = c.get_amount().amount();
        let got_rate = c.get_rate().expect("coupon rate");
        assert!(
            c.get_accrual()
                .as_ref()
                .expect("accrual")
                .get_projected_index_rate()
                .is_none()
        );
        let raw_growth = sched.get_meta().overnight_coupons[0]
            .observations
            .last()
            .expect("overnight observation")
            .raw_growth;
        assert!(
            (got_amt - exp_amt).abs() < 1e-6,
            "{label}: coupon amount mismatch: {got_amt} vs {exp_amt}"
        );
        assert!(
            (got_rate - exp_all_in).abs() < 1e-12,
            "{label}: get_rate() mismatch: {got_rate} vs {exp_all_in}"
        );
        assert!(
            (raw_growth - exp_raw_growth).abs() < 1e-13,
            "{label}: raw growth mismatch {raw_growth} vs {exp_raw_growth}"
        );
        got_amt
    };

    let s_daily_1seg = build_1seg(
        OvernightIndexConstraintApplication::Daily,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(350),
        dec!(450),
    );
    let s_no_cut = build_1seg(
        OvernightIndexConstraintApplication::Period,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(350),
        dec!(450),
    );
    let s_cut3 = build_1seg(
        OvernightIndexConstraintApplication::Period,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 3 },
        dec!(350),
        dec!(450),
    );
    let s_no_cut_cap = build_1seg(
        OvernightIndexConstraintApplication::Period,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        dec!(350),
        dec!(380),
    );
    let s_cut3_cap = build_1seg(
        OvernightIndexConstraintApplication::Period,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 3 },
        dec!(350),
        dec!(380),
    );

    let daily_1seg_amt = verify_1seg(
        &s_daily_1seg,
        0.01005016708416801,
        0.04974738627738821,
        1243.6846569347051,
        "daily_1seg",
    );
    let no_cut_amt = verify_1seg(
        &s_no_cut,
        0.01005016708416801,
        0.05020066833667223,
        1255.0167084168058,
        "no_cut",
    );
    let cut3_amt = verify_1seg(
        &s_cut3,
        0.01068154693926377,
        0.052726187757054885,
        1318.1546939263721,
        "cut3",
    );
    verify_1seg(
        &s_no_cut_cap,
        0.01005016708416801,
        0.048,
        1200.0,
        "no_cut_cap",
    );
    verify_1seg(&s_cut3_cap, 0.01068154693926377, 0.048, 1200.0, "cut3_cap");
    assert!(
        (daily_1seg_amt - no_cut_amt).abs() > 1.0,
        "single-segment Daily ({daily_1seg_amt}) MUST diverge from Period ({no_cut_amt})"
    );
    assert!(
        (cut3_amt - no_cut_amt).abs() > 5.0,
        "single-segment RateCutoff(3) ({cut3_amt}) MUST diverge from CompoundedInArrears ({no_cut_amt})"
    );
    assert_eq!(s_cut3.get_meta().projected_fixings.len(), 59);
    assert_eq!(s_no_cut.get_meta().projected_fixings.len(), 62);
}

#[test]
fn tier2_index_conventions_validation_and_custom_fallback_boundaries() {
    let good_friday = d(2025, Month::April, 18);

    // term_reset_date: negative lag, unknown calendar, Unadjusted on Good Friday.
    assert_validation_err_contains(
        term_reset_date("USD-SOFR-3M", d(2025, Month::March, 17), -1, None, None),
        "reset_lag_days",
    );
    assert_input_err_contains(
        term_reset_date(
            "USD-SOFR-3M",
            d(2025, Month::March, 17),
            2,
            None,
            Some("E2E-NO-CAL"),
        ),
        "e2e-no-cal",
    );
    // Registered term benchmark rejects non-publication Unadjusted Good Friday,
    // whereas custom index and overnight index (tenor: null) allow it.
    assert_validation_err_contains(
        term_reset_date(
            "USD-SOFR-3M",
            good_friday,
            0,
            Some(BusinessDayConvention::Unadjusted),
            None,
        ),
        "publication",
    );
    assert_eq!(
        term_reset_date(
            "CUSTOM-TERM",
            good_friday,
            0,
            Some(BusinessDayConvention::Unadjusted),
            None
        )
        .expect("custom allows unadjusted"),
        good_friday
    );
    assert_eq!(
        term_reset_date(
            "USD-SOFR",
            good_friday,
            0,
            Some(BusinessDayConvention::Unadjusted),
            None
        )
        .expect("overnight tenor:null allows unadjusted"),
        good_friday
    );

    // term_index_interval error & custom-fallback checks.
    let p = (d(2025, Month::March, 17), d(2025, Month::June, 17), 0.25);
    assert_validation_err_contains(
        term_index_interval(
            "USD-SOFR-3M",
            None,
            Some(DayCount::Act365F),
            p.0,
            p,
            &WEEKENDS_ONLY,
        ),
        "day count",
    );
    assert_validation_err_contains(
        term_index_interval(
            "USD-SOFR-3M",
            Some(Tenor::semi_annual()),
            None,
            p.0,
            p,
            &WEEKENDS_ONLY,
        ),
        "tenor",
    );
    // Registered overnight index with explicit index_tenor lacks settlement days -> error!
    assert_validation_err_contains(
        term_index_interval(
            "USD-SOFR",
            Some(Tenor::quarterly()),
            None,
            p.0,
            p,
            &WEEKENDS_ONLY,
        ),
        "settlement",
    );
    // Custom index with explicit index_tenor differing from period end requires index_day_count.
    assert_validation_err_contains(
        term_index_interval(
            "CUSTOM-IDX",
            Some(Tenor::semi_annual()),
            None,
            p.0,
            p,
            &WEEKENDS_ONLY,
        ),
        "index_day_count",
    );
    let (cs, ce, ca) = term_index_interval(
        "CUSTOM-IDX",
        Some(Tenor::semi_annual()),
        Some(DayCount::Act360),
        p.0,
        p,
        &WEEKENDS_ONLY,
    )
    .expect("custom index with explicit day count succeeds");
    assert_eq!(cs, p.0);
    assert!(ce > p.1 && ca > 0.4);

    // validate_projection_tenor mismatch & project_overnight_rate invalid basis.
    let fwd_6m = ForwardCurve::builder("USD-FWD-6M")
        .base_date(d(2025, Month::January, 1))
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::semi_annual())
        .knots([(0.0, 1.0), (1.0, 0.9607894391523232)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("fwd 6m");
    assert_validation_err_contains(
        validate_projection_tenor("USD-SOFR-3M", None, &fwd_6m),
        "tenor",
    );
    assert_validation_err_contains(
        validate_projection_tenor("CUSTOM-3M", Some(Tenor::quarterly()), &fwd_6m),
        "tenor",
    );

    for bad_basis in [365.25, 0.0, f64::NAN] {
        assert_validation_err_contains(
            project_overnight_rate(
                &fwd_6m,
                d(2025, Month::January, 2),
                d(2025, Month::January, 3),
                bad_basis,
            ),
            "basis",
        );
    }
}

#[test]
fn tier2_compiled_floating_coupon_error_and_act365l_icma_boundaries() {
    use finstack_quant_cashflows::builder::{
        BuildPeriodsParams, OvernightRateSource, ScheduleParams, build_single_period,
    };
    use finstack_quant_core::currency::Currency;
    let start = d(2024, Month::March, 1);
    let end = d(2024, Month::June, 1);
    let mid = d(2024, Month::April, 1);
    let term = FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: None,
        spread_bp: Decimal::ZERO,
        gearing: Decimal::ONE,
        gearing_includes_spread: false,
        index_floor_bp: None,
        index_cap_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        reset_lag_days: 2,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::Simple,
        overnight_index_constraints: None,
        overnight_basis: None,
        index_day_count: None,
    };
    let overnight = FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        reset_lag_days: 0,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
        overnight_basis: Some(DayCount::Act360),
        ..term.clone()
    };
    let schedule = quarterly_act360();
    assert!(
        build_single_period(BuildPeriodsParams::from_schedule(
            &schedule,
            end,
            start,
            None,
            None,
            Some(true)
        ))
        .is_err()
    );
    assert!(CouponType::split(dec!(1.2)).is_err());
    // Parent construction owns the year fraction and nominal dates. A 92-day
    // quarterly coupon ending in leap year 2024 has ACT/365L denominator 366.
    for (basis, expected) in [
        (DayCount::Act365L, 0.25136612021857924),
        (DayCount::ActActIsma, 0.25),
    ] {
        let mut input = schedule.get_input();
        input.day_count = basis;
        let schedule = ScheduleParams::new(input).expect("daily context");
        let parent = build_single_period(BuildPeriodsParams::from_schedule(
            &schedule,
            start,
            end,
            None,
            None,
            Some(true),
        ))
        .expect("quarter");
        assert!((parent.get_accrual_year_fraction() - expected).abs() < 1e-14);
        let compile = |rate| {
            CompiledFloatingCoupon::compile(parent, rate, CouponType::Cash, Currency::USD, None)
        };
        let mut crossed = overnight.clone();
        crossed.index_cap_bp = Some(dec!(100));
        crossed.index_floor_bp = Some(dec!(200));
        assert!(compile(crossed).is_err());
        let partial = parent.slice(start, mid).expect("valid prefix");
        assert!(
            CompiledFloatingCoupon::compile(
                partial,
                overnight.clone(),
                CouponType::Cash,
                Currency::USD,
                None
            )
            .is_err()
        );
        let term_coupon = compile(term.clone()).expect("term coupon");
        let ov = compile(overnight.clone()).expect("overnight coupon");
        let mut st = term_coupon.new_state();
        assert_validation_err_contains(term_coupon.get_settlement(&st), "notional");
        term_coupon
            .capture_notional(&mut st, usd_i(1000))
            .expect("capture");
        assert_validation_err_contains(
            term_coupon.advance_overnight(&mut st, end, |_| unreachable!()),
            "overnight",
        );
        assert_validation_err_contains(term_coupon.get_settlement(&st), "term observation");
        assert_validation_err_contains(ov.get_settlement(&st), "another parent");
        let mut state = ov.new_state();
        ov.advance_overnight(&mut state, mid, |_| {
            Ok((0.04, OvernightRateSource::Scenario))
        })
        .expect("partial observations before notional");
        assert_validation_err_contains(ov.get_settlement(&state), "notional");
        ov.capture_notional(&mut state, usd_i(1000))
            .expect("capture");
        assert_validation_err_contains(ov.get_settlement(&state), "incomplete");
        assert_eq!(state.get_accrued_through(), Some(mid));
        assert_eq!(
            ov.get_overnight_prefix(&state)
                .expect("valid prefix")
                .get_weight_days(),
            31
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tier2_proptest_overnight_incremental_equals_oneshot_and_monotone_bounds(
        span_days in 7i64..=40,
        mid_frac in 1usize..=9,
        method_idx in 0usize..=4,
        shift_or_lb in 0u32..=3,
        base_rate in -0.015f64..=0.12,
        dated_rates in proptest::collection::vec(-0.02f64..=0.125, 50),
        use_period_bounds in any::<bool>(),
    ) {
        let start = d(2025, Month::January, 6);
        let end = start + Duration::days(span_days);
        let mid = start + Duration::days((span_days * mid_frac as i64 / 10).max(1));

        let method = match method_idx {
            0 => FloatingLegCompounding::CompoundedInArrears { lookback_days: shift_or_lb },
            1 => FloatingLegCompounding::CompoundedWithObservationShift { shift_days: shift_or_lb },
            2 => FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: shift_or_lb.min(2) },
            _ => FloatingLegCompounding::SimpleAverage,
        };
        let sched = OvernightObservationSchedule::compile(start, end, method, &WEEKENDS_ONLY)
            .expect("compile");

        let floor_bp = Some(dec!(100));
        let cap_bp = Some(dec!(700));
        let constraints = OvernightRateConstraints {
            application: if use_period_bounds {
                OvernightIndexConstraintApplication::Period
            } else {
                OvernightIndexConstraintApplication::Daily
            },
            index_floor_bp: floor_bp,
            index_cap_bp: cap_bp,
        };

        let rate_fn = |slice: &finstack_quant_cashflows::builder::OvernightObservationSlice| {
            let offset=usize::try_from((slice.observation_date-d(2024,Month::December,30)).whole_days()).expect("observation in fixing history");
            Ok(dated_rates[offset])
        };

        let mut oneshot_acc = sched.accumulator(360.0, constraints).expect("oneshot acc");
        let oneshot = sched.advance(&mut oneshot_acc, end, rate_fn).expect("oneshot");
        let mut acc = sched.accumulator(360.0, constraints).expect("acc");
        let _ = sched.advance(&mut acc, mid, rate_fn).expect("step 1");
        let two_step = sched.advance(&mut acc, end, rate_fn).expect("step 2");

        prop_assert_eq!(two_step.get_weight_days(), oneshot.get_weight_days());
        prop_assert!((two_step.get_raw_rate().expect("positive weight") - oneshot.get_raw_rate().expect("positive weight")).abs() < 1e-12);
        prop_assert!((two_step.get_bounded_rate().expect("complete parent") - oneshot.get_bounded_rate().expect("complete parent")).abs() < 1e-12);
        if use_period_bounds {
            prop_assert!(two_step.get_bounded_rate().expect("complete parent") >= 0.01 - 1e-12);
            prop_assert!(two_step.get_bounded_rate().expect("complete parent") <= 0.07 + 1e-12);
        }

        // Constant rate identity for SimpleAverage.
        if matches!(method, FloatingLegCompounding::SimpleAverage) {
            let r_const=base_rate;
            let mut rep_acc = sched
                .accumulator(360.0, OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period))
                .expect("const simple avg acc");
            let rep = sched
                .advance(&mut rep_acc, end, |_| Ok(r_const))
                .expect("const simple avg");
            prop_assert!((rep.get_raw_rate().expect("positive weight") - r_const).abs() < 1e-13);
        }
    }
}
