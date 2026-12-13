//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Area 6:
//! Overnight Engine, Floating Replay & Rate Index Conventions.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CompiledFloatingCoupon, CouponType, FloatingCouponEconomics,
    FloatingCouponPeriod, FloatingCouponReplayState, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateObservation, FloatingRateParams, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightRateConstraints,
    PrincipalEventSpec, calculate_floating_rate, overnight_day_count_basis, project_overnight_rate,
    term_index_interval, term_reset_date, validate_projection_tenor,
};
use finstack_quant_core::Error;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, Tenor, WEEKENDS_ONLY,
    calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use proptest::prelude::*;
use rust_decimal::Decimal;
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
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("accumulator");
    let snap = sched
        .advance(&mut acc, mid, |_| Ok(0.04))
        .expect("initial advance");
    assert!(snap.weight_days > 0);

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
                cur.projected_rate.to_bits(),
                expected.projected_rate.to_bits(),
                "{label}: projected_rate mutated on error"
            );
            assert_eq!(
                cur.constrained_rate.to_bits(),
                expected.constrained_rate.to_bits(),
                "{label}: constrained_rate mutated on error"
            );
            assert_eq!(
                cur.weight_days, expected.weight_days,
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
        .accumulator(360.0, OvernightRateConstraints::default())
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
    assert!((carry_final.projected_rate - carry_oneshot.projected_rate).abs() < 1e-13);

    // Clone of the SAME schedule shares the Arc and succeeds validly to end, matching one-shot advance!
    let cloned_sched = sched.clone();
    let final_res = cloned_sched
        .advance(&mut acc, end, |_| Ok(0.04))
        .expect("valid advance after rollbacks");
    let mut oneshot_acc = sched
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("oneshot acc");
    let oneshot = sched
        .advance(&mut oneshot_acc, end, |_| Ok(0.04))
        .expect("oneshot");
    assert!((final_res.projected_rate - oneshot.projected_rate).abs() < 1e-13);

    // (i) Shifted empty window: Sat..Mon fails at compile; Sat..Tue compiles cleanly and
    //     advancing partway to Sun 2025-01-05 produces empty shifted partial window [Jan 2, Jan 2) -> rolls back!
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
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("shift acc");
    assert_validation_err_contains(
        shift_sched.advance(&mut shift_acc, d(2025, Month::January, 5), |_| Ok(0.04)),
        "empty",
    );
    assert_eq!(
        shift_sched
            .advance(&mut shift_acc, d(2025, Month::January, 4), |_| {
                unreachable!("rolled back to start")
            })
            .expect("rolled back")
            .weight_days,
        0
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
    assert_eq!(cut0.observations().len(), 5);

    // Zero-length schedule compiles empty and never calls callback.
    let zero_len = OvernightObservationSchedule::compile(
        start,
        start,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("zero-length compiles");
    assert!(zero_len.observations().is_empty());
    let mut called = 0usize;
    let mut zr_acc = zero_len
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("zero-length acc");
    let zr = zero_len
        .advance(&mut zr_acc, start, |_| {
            called += 1;
            Ok(0.05)
        })
        .expect("zero-length replay");
    assert_eq!(called, 0);
    assert_eq!(zr.weight_days, 0);
    assert_eq!(zr.projected_rate, 0.0);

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

    // accumulator rejects invalid basis / floor > cap / non-finite bounds.
    for bad_basis in [0.0, -360.0, f64::NAN, f64::INFINITY] {
        assert_validation_err_contains(
            cut0.accumulator(bad_basis, OvernightRateConstraints::default()),
            "day_count_basis",
        );
    }
    assert_validation_err_contains(
        cut0.accumulator(
            360.0,
            OvernightRateConstraints {
                application: OvernightIndexConstraintApplication::Daily,
                index_floor_bp: Some(500.0),
                index_cap_bp: Some(400.0),
            },
        ),
        "floor",
    );
    assert_validation_err_contains(
        cut0.accumulator(
            360.0,
            OvernightRateConstraints {
                application: OvernightIndexConstraintApplication::Daily,
                index_floor_bp: Some(f64::NAN),
                index_cap_bp: None,
            },
        ),
        "finite",
    );

    // Idempotent same-date advance does NOT invoke callback; AND carry-slice across
    // Sat Jan 11 -> Sun Jan 12 -> Mon Jan 13 invokes observation_rate ONCE for Friday Jan 10!
    let mut acc = cut0
        .accumulator(360.0, OvernightRateConstraints::default())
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
    assert_eq!(r1.projected_rate.to_bits(), r2.projected_rate.to_bits());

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
            .observations()
            .iter()
            .all(|s| s.observation_date != good_friday),
        "Good Friday must not be an observation date on sofr calendar"
    );
    let thu_slice = span_gf
        .observations()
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
    let last_slice = end_on_gf.observations().last().expect("last slice");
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
    let rate_fn = |sl: &finstack_quant_cashflows::builder::OvernightObservationSlice| {
        Ok(0.038 + 0.0005 * f64::from(sl.observation_date.day() % 10))
    };
    let mut acc = shift_gf
        .accumulator(360.0, OvernightRateConstraints::default())
        .expect("shift acc");
    let obs_start = shift_start
        .add_business_days(-2, sofr_cal)
        .expect("shift obs_start");
    let mut cur = shift_start;
    while cur < shift_end {
        cur += Duration::days(1);
        let inc = shift_gf
            .advance(&mut acc, cur, rate_fn)
            .expect("shift daily advance");
        let mut oneshot_acc = shift_gf
            .accumulator(360.0, OvernightRateConstraints::default())
            .expect("shift oneshot acc");
        let oneshot = shift_gf
            .advance(&mut oneshot_acc, cur, rate_fn)
            .expect("shift oneshot");
        assert_eq!(inc.weight_days, oneshot.weight_days);
        assert!(
            (inc.projected_rate - oneshot.projected_rate).abs() < 1e-13,
            "shift=2 Good Friday mismatch on {cur}: {} vs {}",
            inc.projected_rate,
            oneshot.projected_rate
        );

        // Independent cutoff & analytical compounding oracle (guards M5 B3 observation_cutoffs scan
        // against off-by-one holiday/weekend cutoffs that `advance == replay` alone cannot detect!).
        let exp_cut = cur.add_business_days(-2, sofr_cal).expect("exp_cut");
        let exp_weight = (exp_cut - obs_start).whole_days() as u32;
        assert_eq!(
            inc.weight_days, exp_weight,
            "shift=2 independent weight_days mismatch on {cur} (exp_cut={exp_cut})"
        );
        if matches!(cur.day(), 18..=21) {
            assert_eq!(
                inc.weight_days, 6,
                "Good Friday holiday weekend {cur} must have shifted weight_days == 6"
            );
        } else if cur == d(2025, Month::April, 22) {
            assert_eq!(inc.weight_days, 7, "Tue Apr 22 must have weight_days == 7");
        } else if cur == d(2025, Month::April, 23) {
            assert_eq!(
                inc.weight_days, 11,
                "Wed Apr 23 must have weight_days == 11"
            );
        }

        let mut factor = 1.0_f64;
        let mut total_w = 0_u32;
        for sl in shift_gf.observations() {
            if sl.weight_start >= exp_cut {
                break;
            }
            let clipped_end = sl.weight_end.min(exp_cut);
            if clipped_end > sl.weight_start {
                let w = (clipped_end - sl.weight_start).whole_days() as u32;
                let r = rate_fn(sl).expect("oracle slice rate");
                factor *= 1.0 + r * f64::from(w) / 360.0;
                total_w += w;
            }
        }
        assert_eq!(
            total_w, exp_weight,
            "clipped observation weight sum on {cur}"
        );
        let exp_rate = (factor - 1.0) * (360.0 / f64::from(total_w));
        assert!(
            (inc.projected_rate - exp_rate).abs() < 1e-13,
            "shift=2 analytical compounding mismatch on {cur}: {} vs {exp_rate}",
            inc.projected_rate
        );
    }

    // 4. CashFlowBuilder overnight multi-segment dispatch (mid-period draw splitting period into 2 segments)
    //    + BINDING Daily vs Period cap/floor + independent analytical replay oracle + RateCutoff fixing dedup!
    let issue = d(2025, Month::January, 15);
    let draw_date = d(2025, Month::March, 1);
    let mat = d(2025, Month::April, 15);
    // Curve with steep step inside Q1: ~2.0% in Jan-Feb, ~6.5% in Mar-Apr so [350bp, 450bp] binds
    // asymmetrically on Daily (clamps low AND high days) vs Period (clamps full-period compounded avg)!
    let p_mid = (-0.02_f64 * (45.0 / 360.0)).exp();
    let p_end = p_mid * (-0.065_f64 * (45.0 / 360.0)).exp();
    let fwd = ForwardCurve::builder("USD-SOFR")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (45.0 / 360.0, p_mid),
            (90.0 / 360.0, p_end),
            (0.5, p_end * (-0.065 * 0.25_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("stepped SOFR curve");
    let market = MarketContext::new().insert(fwd.clone()).expect("market");

    let build_2seg = |app: OvernightIndexConstraintApplication, comp: FloatingLegCompounding| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), issue, mat)
            .add_principal_event(PrincipalEventSpec::new(
                draw_date,
                draw_date,
                usd_i(150_000),
                CFKind::Notional,
            ))
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: CurveId::new("USD-SOFR"),
                    spread_bp: dec!(100),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: Some(dec!(350)),
                    index_cap_bp: Some(dec!(450)),
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: app,
                    reset_frequency: Tenor::quarterly(),
                    index_tenor: None,
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("sofr".into()),
                    compounding: Some(comp),
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            });
        b.build(Some(&market)).expect("build overnight schedule")
    };

    let s_daily_2seg = build_2seg(
        OvernightIndexConstraintApplication::Daily,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    );
    let s_period_2seg = build_2seg(
        OvernightIndexConstraintApplication::Period,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    );
    let daily_coupons: Vec<_> = s_daily_2seg.coupons().collect();
    let period_coupons: Vec<_> = s_period_2seg.coupons().collect();
    assert_eq!(
        daily_coupons.len(),
        2,
        "mid-period draw splits coupon into 2 segments"
    );
    assert_eq!(period_coupons.len(), 2);

    // Independent analytical 2-segment incremental coupon oracle via OvernightObservationSchedule::advance!
    // Each balance segment earns its own compounded increment over [issue, draw_date) and [draw_date, mat),
    // with Period-level floor/cap adjustment allocated across the period when in Period mode.
    let ov_sched = OvernightObservationSchedule::compile(
        issue,
        mat,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        sofr_cal,
    )
    .expect("oracle ov sched");
    let rate_cb = |sl: &finstack_quant_cashflows::builder::OvernightObservationSlice| {
        project_overnight_rate(&fwd, sl.observation_date, sl.observation_end, 360.0)
    };
    let full_weight: f64 = ov_sched
        .observations()
        .iter()
        .map(|s| f64::from(s.weight_days))
        .sum();
    let parent_yf = (mat - issue).whole_days() as f64 / 360.0;
    let yf1 = (draw_date - issue).whole_days() as f64 / 360.0;
    let yf2 = (mat - draw_date).whole_days() as f64 / 360.0;

    let oracle_two_seg_total = |app: OvernightIndexConstraintApplication| -> (f64, f64) {
        // Daily applies bounds inside observation replay; Period replays unbounded prefixes
        // and allocates the single end-of-period bound adjustment across contractual accrual time.
        let constraints = match app {
            OvernightIndexConstraintApplication::Daily => OvernightRateConstraints {
                application: app,
                index_floor_bp: Some(350.0),
                index_cap_bp: Some(450.0),
            },
            OvernightIndexConstraintApplication::Period => OvernightRateConstraints {
                application: app,
                index_floor_bp: None,
                index_cap_bp: None,
            },
        };
        let mut acc = ov_sched.accumulator(360.0, constraints).expect("acc");
        let rep1 = ov_sched
            .advance(&mut acc, draw_date, rate_cb)
            .expect("seg1");
        let rep2 = ov_sched.advance(&mut acc, mat, rate_cb).expect("seg2");
        let e1 = parent_yf * (f64::from(rep1.weight_days) / full_weight);
        let e2 = parent_yf * (f64::from(rep2.weight_days) / full_weight);
        let c1 = rep1.constrained_rate * e1;
        let c2 = rep2.constrained_rate * e2;
        let adj = match app {
            OvernightIndexConstraintApplication::Daily => 0.0,
            OvernightIndexConstraintApplication::Period => {
                rep2.constrained_rate.clamp(0.035, 0.045) - rep2.constrained_rate
            }
        };
        let r1 = c1 / yf1 + adj;
        let r2 = (c2 - c1) / yf2 + adj;
        let total = 100_000.0 * yf1 * (r1 + 0.01) + 250_000.0 * yf2 * (r2 + 0.01);
        (rep2.constrained_rate + adj, total)
    };

    let (daily_rate, exp_daily_total) =
        oracle_two_seg_total(OvernightIndexConstraintApplication::Daily);
    let (period_rate, exp_period_total) =
        oracle_two_seg_total(OvernightIndexConstraintApplication::Period);
    assert!(
        (daily_rate - period_rate).abs() > 1e-4,
        "Daily vs Period constraints MUST bind differently ({daily_rate} vs {period_rate})"
    );

    let got_daily_total: f64 = daily_coupons.iter().map(|c| c.get_amount().amount()).sum();
    let got_period_total: f64 = period_coupons.iter().map(|c| c.get_amount().amount()).sum();
    assert!(
        (got_daily_total - exp_daily_total).abs() < 1e-4,
        "2-segment Daily coupon mismatch: {got_daily_total} vs {exp_daily_total}"
    );
    assert!(
        (got_period_total - exp_period_total).abs() < 1e-4,
        "2-segment Period coupon mismatch: {got_period_total} vs {exp_period_total}"
    );
    assert!((got_daily_total - got_period_total).abs() > 1.0);

    // 5. CashFlowBuilder SINGLE-SEGMENT overnight fast path (`segments.len() == 1`, `with_draw = false`):
    //    Use a stepped curve whose final 5 days drop from 6.5% to 2.0% so:
    //    - `s_no_cut` (Period, [350bp, 450bp]) averages ~4.00% (unclamped at period level)
    //    - `s_cut3` (Period, RateCutoff(3), [350bp, 450bp]) locks the final 3 bdays at 6.5% -> ~4.25%
    //      (unambiguously != `s_no_cut`, catching both wrong cutoff fixing AND dropped compounding days!)
    //    - `s_daily_1seg` (Daily, [350bp, 450bp]) clamps 2.0%->3.5% and 6.5%->4.5% -> ~3.94% != `s_no_cut`
    //    - `s_no_cut_cap` & `s_cut3_cap` (Period, [350bp, 380bp]) bind the 380bp Period cap so
    //      `get_accrual().get_projected_index_rate()` retains the UNCONSTRAINED index rate while
    //      `get_rate()` reflects the CONSTRAINED all-in rate (`get_rate() != projected_index_rate + spread`)!
    let p_tail_85 = p_mid * (-0.065_f64 * (40.0 / 360.0)).exp();
    let p_tail_90 = p_tail_85 * (-0.02_f64 * (5.0 / 360.0)).exp();
    let fwd_tail = ForwardCurve::builder("USD-SOFR")
        .base_date(issue)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (45.0 / 360.0, p_mid),
            (85.0 / 360.0, p_tail_85),
            (90.0 / 360.0, p_tail_90),
            (0.5, p_tail_90 * (-0.02 * 0.25_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("stepped-tail SOFR curve");
    let market_tail = MarketContext::new()
        .insert(fwd_tail.clone())
        .expect("market tail");

    let build_1seg = |app: OvernightIndexConstraintApplication,
                      comp: FloatingLegCompounding,
                      floor_bp: Decimal,
                      cap_bp: Decimal| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), issue, mat)
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: CurveId::new("USD-SOFR"),
                    spread_bp: dec!(100),
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: Some(floor_bp),
                    index_cap_bp: Some(cap_bp),
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: app,
                    reset_frequency: Tenor::quarterly(),
                    index_tenor: None,
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("sofr".into()),
                    compounding: Some(comp),
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: quarterly_act360(),
            });
        b.build(Some(&market_tail))
            .expect("build 1-segment overnight schedule")
    };

    let verify_1seg = |sched: &CashFlowSchedule,
                       comp: FloatingLegCompounding,
                       app: OvernightIndexConstraintApplication,
                       floor_bp: f64,
                       cap_bp: f64,
                       label: &str|
     -> (f64, f64, f64) {
        let coupons: Vec<_> = sched.coupons().collect();
        assert_eq!(coupons.len(), 1, "{label}: must stay single-segment");
        let c = coupons[0];

        let ov = OvernightObservationSchedule::compile(issue, mat, comp, sofr_cal)
            .expect("oracle compile 1seg");
        let ov_constraints = match app {
            OvernightIndexConstraintApplication::Daily => OvernightRateConstraints {
                application: app,
                index_floor_bp: Some(floor_bp),
                index_cap_bp: Some(cap_bp),
            },
            OvernightIndexConstraintApplication::Period => OvernightRateConstraints {
                application: app,
                index_floor_bp: None,
                index_cap_bp: None,
            },
        };
        let mut rep_acc = ov
            .accumulator(360.0, ov_constraints)
            .expect("oracle acc 1seg");
        let rep = ov
            .advance(&mut rep_acc, mat, |sl| {
                project_overnight_rate(&fwd_tail, sl.observation_date, sl.observation_end, 360.0)
            })
            .expect("oracle replay 1seg");
        assert_eq!(
            rep.weight_days,
            (mat - issue).whole_days() as u32,
            "{label}: replay must span full contractual weight"
        );
        let rate_params = FloatingRateParams {
            spread_bp: 100.0,
            gearing: 1.0,
            gearing_includes_spread: true,
            index_floor_bp: match app {
                OvernightIndexConstraintApplication::Daily => None,
                OvernightIndexConstraintApplication::Period => Some(floor_bp),
            },
            index_cap_bp: match app {
                OvernightIndexConstraintApplication::Daily => None,
                OvernightIndexConstraintApplication::Period => Some(cap_bp),
            },
            all_in_floor_bp: None,
            all_in_cap_bp: None,
        };
        let exp_all_in = calculate_floating_rate(rep.constrained_rate, &rate_params);
        let exp_proj_idx = rep.projected_rate;
        let exp_amt = 100_000.0 * parent_yf * exp_all_in;

        let got_amt = c.get_amount().amount();
        let got_rate = c.get_rate().expect("coupon rate");
        let got_proj_idx = c
            .get_accrual()
            .as_ref()
            .expect("accrual")
            .get_projected_index_rate()
            .expect("projected_index_rate");
        assert!(
            (got_amt - exp_amt).abs() < 1e-6,
            "{label}: coupon amount mismatch: {got_amt} vs {exp_amt}"
        );
        assert!(
            (got_rate - exp_all_in).abs() < 1e-12,
            "{label}: get_rate() mismatch: {got_rate} vs {exp_all_in}"
        );
        assert!(
            (got_proj_idx - exp_proj_idx).abs() < 1e-12,
            "{label}: projected_index_rate mismatch: {got_proj_idx} vs {exp_proj_idx}"
        );
        (got_amt, got_rate, got_proj_idx)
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

    let (daily_1seg_amt, daily_1seg_rate, daily_1seg_proj) = verify_1seg(
        &s_daily_1seg,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        OvernightIndexConstraintApplication::Daily,
        350.0,
        450.0,
        "s_daily_1seg",
    );
    let (no_cut_amt, _, _) = verify_1seg(
        &s_no_cut,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        OvernightIndexConstraintApplication::Period,
        350.0,
        450.0,
        "s_no_cut",
    );
    let (cut3_amt, _, _) = verify_1seg(
        &s_cut3,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 3 },
        OvernightIndexConstraintApplication::Period,
        350.0,
        450.0,
        "s_cut3",
    );
    let (_, no_cut_cap_rate, no_cut_cap_proj) = verify_1seg(
        &s_no_cut_cap,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        OvernightIndexConstraintApplication::Period,
        350.0,
        380.0,
        "s_no_cut_cap",
    );
    let (_, cut3_cap_rate, cut3_cap_proj) = verify_1seg(
        &s_cut3_cap,
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 3 },
        OvernightIndexConstraintApplication::Period,
        350.0,
        380.0,
        "s_cut3_cap",
    );

    assert!(
        (daily_1seg_amt - no_cut_amt).abs() > 1.0,
        "single-segment Daily ({daily_1seg_amt}) MUST diverge from Period ({no_cut_amt})"
    );
    assert!(
        (cut3_amt - no_cut_amt).abs() > 5.0,
        "single-segment RateCutoff(3) ({cut3_amt}) MUST diverge from CompoundedInArrears ({no_cut_amt})"
    );
    assert!(
        (daily_1seg_rate - (daily_1seg_proj + 0.01)).abs() > 3e-4,
        "Daily single-segment get_rate ({daily_1seg_rate}) must reflect bounds while projected_index_rate ({daily_1seg_proj}) stays unconstrained"
    );
    assert!(
        (no_cut_cap_rate - (no_cut_cap_proj + 0.01)).abs() > 1e-3,
        "Period-capped single-segment get_rate ({no_cut_cap_rate}) must reflect 380bp cap while projected_index_rate ({no_cut_cap_proj}) stays unconstrained"
    );
    assert!(
        (cut3_cap_rate - (cut3_cap_proj + 0.01)).abs() > 3e-3,
        "RateCutoff(3) Period-capped get_rate ({cut3_cap_rate}) must reflect 380bp cap while projected_index_rate ({cut3_cap_proj}) stays unconstrained"
    );
    assert_eq!(
        s_cut3.get_meta().projected_fixings.len() + 3,
        s_no_cut.get_meta().projected_fixings.len(),
        "RateCutoff(3) must deduplicate the 3 locked-out fixing dates in projected_fixings"
    );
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
        .knots([(0.0, 1.0), (1.0, (-0.04_f64).exp())])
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
    let start = d(2025, Month::January, 6);
    let end = d(2025, Month::January, 20);
    let pay = d(2025, Month::January, 22);
    let af = 14.0 / 360.0;

    let valid_period = FloatingCouponPeriod {
        accrual_start: start,
        accrual_end: end,
        payment_date: pay,
        day_count: DayCount::Act360,
        day_count_context: DayCountContext::default(),
        accrual_factor: af,
    };
    let valid_econ = FloatingCouponEconomics {
        cash_fraction: 1.0,
        pik_fraction: 0.0,
        rate_params: FloatingRateParams::default(),
    };
    let term_obs = FloatingRateObservation::Term {
        reset_date: d(2025, Month::January, 2),
    };

    // Reversed dates, non-positive accrual_factor, cash+pik != 1, mismatched factor.
    assert_validation_err_contains(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            FloatingCouponPeriod {
                accrual_start: end,
                accrual_end: start,
                ..valid_period
            },
            valid_econ.clone(),
            term_obs.clone(),
            Vec::new(),
        ),
        "must follow start",
    );
    assert_validation_err_contains(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            FloatingCouponPeriod {
                accrual_factor: 0.0,
                ..valid_period
            },
            valid_econ.clone(),
            term_obs.clone(),
            Vec::new(),
        ),
        "accrual factor",
    );
    assert_validation_err_contains(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            valid_period,
            FloatingCouponEconomics {
                cash_fraction: 0.6,
                pik_fraction: 0.6,
                ..valid_econ.clone()
            },
            term_obs.clone(),
            Vec::new(),
        ),
        "must equal 1",
    );
    assert_validation_err_contains(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            FloatingCouponPeriod {
                accrual_factor: 0.5,
                ..valid_period
            },
            valid_econ.clone(),
            term_obs.clone(),
            Vec::new(),
        ),
        "accrual factor",
    );

    // Mismatched overnight schedule dates and contradictory Daily bounds.
    let bad_ov_sched = OvernightObservationSchedule::compile(
        start,
        d(2025, Month::January, 19),
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("short ov sched");
    assert_validation_err_contains(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            valid_period,
            valid_econ.clone(),
            FloatingRateObservation::Overnight {
                schedule: bad_ov_sched,
                day_count_basis: 360.0,
                constraints: OvernightRateConstraints::default(),
            },
            Vec::new(),
        ),
        "match",
    );
    let ok_ov_sched = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("ok ov sched");
    assert_validation_err_contains(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            valid_period,
            FloatingCouponEconomics {
                rate_params: FloatingRateParams {
                    index_floor_bp: Some(200.0),
                    ..Default::default()
                },
                ..valid_econ
            },
            FloatingRateObservation::Overnight {
                schedule: ok_ov_sched.clone(),
                day_count_basis: 360.0,
                constraints: OvernightRateConstraints {
                    application: OvernightIndexConstraintApplication::Daily,
                    index_floor_bp: Some(300.0), // contradicts 200.0!
                    index_cap_bp: None,
                },
            },
            Vec::new(),
        ),
        "index_floor_bp",
    );

    // Lifecycle misuse errors: wrong observation method, missing notional, incomplete settle, stale accrued_amount.
    let term_c = CompiledFloatingCoupon::compile_with_nominal_dates(
        valid_period,
        valid_econ.clone(),
        term_obs,
        Vec::new(),
    )
    .expect("term coupon");
    let ov_c = CompiledFloatingCoupon::compile_with_nominal_dates(
        valid_period,
        valid_econ.clone(),
        FloatingRateObservation::Overnight {
            schedule: ok_ov_sched,
            day_count_basis: 360.0,
            constraints: OvernightRateConstraints::default(),
        },
        Vec::new(),
    )
    .expect("ov coupon");

    let mut st = FloatingCouponReplayState::default();
    assert_validation_err_contains(ov_c.observe_term(&mut st, 0.04), "overnight");
    assert_validation_err_contains(
        ov_c.advance_overnight(&mut st, end, |_| Ok(0.04)),
        "notional",
    );
    assert_validation_err_contains(term_c.settle(&st), "notional");
    term_c.capture_notional(&mut st, 1000.0).expect("capture");
    assert_validation_err_contains(term_c.advance_overnight(&mut st, end, |_| Ok(0.04)), "term");
    assert_validation_err_contains(term_c.settle(&st), "before fixing");

    let mut ov_st = FloatingCouponReplayState::default();
    ov_c.capture_notional(&mut ov_st, 1000.0).expect("ov cap");
    ov_c.advance_overnight(&mut ov_st, d(2025, Month::January, 10), |_| Ok(0.04))
        .expect("partial");
    assert_validation_err_contains(ov_c.settle(&ov_st), "full contractual replay");
    assert_validation_err_contains(
        ov_c.accrued_amount(&ov_st, d(2025, Month::January, 15)),
        "replay through the requested accrual date",
    );

    // Act365L denominator check: 14/366 accepted, 14/364 rejected.
    let act365l_bad = FloatingCouponPeriod {
        day_count: DayCount::Act365L,
        accrual_factor: 14.0 / 364.0,
        ..valid_period
    };
    assert_validation_err_contains(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            act365l_bad,
            valid_econ.clone(),
            FloatingRateObservation::Term {
                reset_date: d(2025, Month::January, 2),
            },
            Vec::new(),
        ),
        "365 or 366",
    );
    let act365l_ok = FloatingCouponPeriod {
        day_count: DayCount::Act365L,
        accrual_factor: 14.0 / 366.0,
        ..valid_period
    };
    assert!(
        CompiledFloatingCoupon::compile_with_nominal_dates(
            act365l_ok,
            valid_econ,
            FloatingRateObservation::Term {
                reset_date: d(2025, Month::January, 2),
            },
            Vec::new(),
        )
        .is_ok()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tier2_proptest_overnight_incremental_equals_oneshot_and_monotone_bounds(
        span_days in 7i64..=40,
        mid_frac in 1usize..=9,
        method_idx in 0usize..=4,
        shift_or_lb in 0u32..=3,
        base_rate_bp in -150i32..=1200,
        slope_bp in -50i32..=50,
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

        let floor_bp = Some(100.0);
        let cap_bp = Some(700.0);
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
            let offset = (slice.observation_date - start).whole_days() as f64;
            Ok(f64::from(base_rate_bp) * 1e-4 + f64::from(slope_bp) * 1e-6 * offset)
        };

        let mut oneshot_acc = sched.accumulator(360.0, constraints).expect("oneshot acc");
        let oneshot = sched.advance(&mut oneshot_acc, end, rate_fn).expect("oneshot");
        let mut acc = sched.accumulator(360.0, constraints).expect("acc");
        let _ = sched.advance(&mut acc, mid, rate_fn).expect("step 1");
        let two_step = sched.advance(&mut acc, end, rate_fn).expect("step 2");

        prop_assert_eq!(two_step.weight_days, oneshot.weight_days);
        prop_assert!((two_step.projected_rate - oneshot.projected_rate).abs() < 1e-12);
        prop_assert!((two_step.constrained_rate - oneshot.constrained_rate).abs() < 1e-12);
        if use_period_bounds {
            prop_assert!(two_step.constrained_rate >= 0.01 - 1e-12);
            prop_assert!(two_step.constrained_rate <= 0.07 + 1e-12);
        }

        // Constant rate identity for SimpleAverage.
        if matches!(method, FloatingLegCompounding::SimpleAverage) {
            let r_const = f64::from(base_rate_bp) * 1e-4;
            let mut rep_acc = sched
                .accumulator(360.0, OvernightRateConstraints::default())
                .expect("const simple avg acc");
            let rep = sched
                .advance(&mut rep_acc, end, |_| Ok(r_const))
                .expect("const simple avg");
            prop_assert!((rep.projected_rate - r_const).abs() < 1e-13);
        }
    }
}
