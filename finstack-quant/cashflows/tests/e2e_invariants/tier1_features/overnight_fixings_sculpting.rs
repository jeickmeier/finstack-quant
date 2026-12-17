//! Tier 1 happy-path tests for Areas 6, 7, and 8:
//! 6. Overnight Engine, Floating Replay & Rate Index Conventions
//! 7. Debt Sculpting (`sculpt_debt`, `SculptingRequest`, `SculptedDebtResult`)
//! 8. Fixings (`materialize_fixings`, `project_fixings`, `project_fixing_observations`)

use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CompiledFloatingCoupon, CouponType, FixedCouponSpec,
    FloatingCouponEconomics, FloatingCouponPeriod, FloatingCouponReplayState, FloatingCouponSpec,
    FloatingLegCompounding, FloatingRateObservation, FloatingRateParams, FloatingRateSpec,
    Notional, OvernightIndexConstraintApplication, OvernightObservationSchedule,
    OvernightRateConstraints, RATE_INDEX_CONVENTIONS_JSON, RateSpec, RollRule, ScheduleParams,
    apply_bp_bounds, calculate_floating_rate, observed_index_fixing, overnight_day_count_basis,
    project_floating_rate, project_index_rate, project_overnight_rate, rate_publication_date,
    term_index_interval, term_reset_date, validate_projection_tenor,
};
use finstack_quant_cashflows::fixings::{
    ProjectedFixing, materialize_fixings, project_fixing_observations, project_fixings,
};
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, StubKind, Tenor,
    WEEKENDS_ONLY, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    annual_30360, assert_input_not_found, assert_sculpt_table_matches_periods, d,
    flat_forward_market, quarterly_act360, usd, usd_i,
};

fn build_sofr_schedule(
    issue: Date,
    mat: Date,
    market: &MarketContext,
    as_of: Date,
) -> CashFlowSchedule {
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(1_000_000), issue, mat)
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec::sofr(dec!(100)),
            coupon_type: CouponType::Cash,
            schedule: ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "usny".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    b.build_as_of(market, as_of).expect("build SOFR schedule")
}

// ---------------------------------------------------------------------------
// Area 6: Overnight Engine, Floating Replay & Index Conventions (5 tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_overnight_all_four_methods_incremental_matches_oneshot() {
    let start = d(2025, Month::January, 6); // Monday
    let end = d(2025, Month::January, 20); // Monday (14 days spanning 2 weekends)

    assert_eq!(
        FloatingLegCompounding::sofr_observation_shift(),
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 }
    );
    assert_eq!(
        FloatingLegCompounding::sonia_observation_shift(),
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 }
    );
    assert_eq!(
        FloatingLegCompounding::rate_cutoff(2),
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 }
    );

    let methods = [
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 3 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        FloatingLegCompounding::SimpleAverage,
    ];
    let constraint_sets = [
        OvernightRateConstraints::default(),
        OvernightRateConstraints {
            application: OvernightIndexConstraintApplication::Daily,
            index_floor_bp: Some(350.0),
            index_cap_bp: Some(450.0),
        },
        OvernightRateConstraints {
            application: OvernightIndexConstraintApplication::Period,
            index_floor_bp: Some(350.0),
            index_cap_bp: Some(450.0),
        },
    ];

    let rate_fn = |slice: &finstack_quant_cashflows::builder::OvernightObservationSlice| {
        let day_num = f64::from(slice.observation_date.day());
        Ok(0.030 + 0.0015 * (day_num % 15.0))
    };

    for method in methods {
        let sched = OvernightObservationSchedule::compile(start, end, method, &WEEKENDS_ONLY)
            .expect("compile overnight schedule");
        assert!(!sched.observations().is_empty());
        for constraints in constraint_sets {
            let mut one_acc = sched
                .accumulator(360.0, constraints)
                .expect("one-shot accumulator");
            let oneshot = sched
                .advance(&mut one_acc, end, rate_fn)
                .expect("one-shot replay");
            let mut acc = sched.accumulator(360.0, constraints).expect("accumulator");
            let mut cursor = start;
            let mut incremental = oneshot;
            while cursor < end {
                cursor += Duration::days(1);
                incremental = sched
                    .advance(&mut acc, cursor, rate_fn)
                    .expect("daily incremental advance");
            }
            assert_eq!(incremental.weight_days, oneshot.weight_days);
            assert!(
                (incremental.projected_rate - oneshot.projected_rate).abs() < 1e-13,
                "method {method:?} projected mismatch: {} vs {}",
                incremental.projected_rate,
                oneshot.projected_rate
            );
            assert!(
                (incremental.constrained_rate - oneshot.constrained_rate).abs() < 1e-13,
                "method {method:?} constrained mismatch: {} vs {}",
                incremental.constrained_rate,
                oneshot.constrained_rate
            );
        }
    }
}

#[test]
fn tier1_registered_overnight_indices_publication_lags_and_aliases() {
    // Check the registry size alongside the overnight and term alias lists.
    let raw: serde_json::Value =
        serde_json::from_str(RATE_INDEX_CONVENTIONS_JSON).expect("valid embedded JSON");
    let entries = raw["entries"].as_array().expect("entries array");
    assert_eq!(
        entries.len(),
        19,
        "expected 19 rate index convention entries"
    );

    let t_plus_1_groups: &[(&[&str], &str)] = &[
        (&["USD-SOFR-OIS", "SOFR-OIS", "USD-SOFR", "SOFR"], "sofr"),
        (
            &[
                "USD-FEDFUNDS-OIS",
                "USD-FEDFUNDS",
                "USD-FF-OIS",
                "USD-EFFR-OIS",
                "USD-EFFR",
            ],
            "usny",
        ),
        (&["GBP-SONIA-OIS", "GBP-SONIA", "SONIA-OIS"], "gblo"),
        (
            &[
                "EUR-ESTR-OIS",
                "EUR-ESTR",
                "ESTR-OIS",
                "EUR-EST-OIS",
                "EUR-EST",
                "EST-OIS",
            ],
            "target2",
        ),
        (
            &[
                "JPY-TONA-OIS",
                "JPY-TONA",
                "TONA-OIS",
                "JPY-TONAR-OIS",
                "JPY-TONAR",
                "TONAR-OIS",
            ],
            "jpto",
        ),
        (&["CAD-CORRA", "CAD-CORRA-OIS", "CORRA"], "cato"),
    ];
    let t_plus_0_aliases = [
        "USD-OIS",
        "USD-ISDA-OIS",
        "CHF-SARON-OIS",
        "CHF-SARON",
        "SARON-OIS",
    ];

    let val_date = d(2025, Month::April, 17); // Thursday before Good Friday 2025-04-18
    for (aliases, pub_cal_id) in t_plus_1_groups {
        let cal = calendar_by_id_strict(pub_cal_id).expect("pub cal");
        let expected_pub = val_date
            .add_business_days(1, cal)
            .expect("T+1 publication date");
        for &alias in *aliases {
            let got = rate_publication_date(alias, val_date).expect("rate_publication_date");
            assert_eq!(got, expected_pub, "T+1 mismatch for alias {alias}");
        }
    }
    // Specifically verify USD-SOFR skips Good Friday 2025-04-18 -> Monday 2025-04-21.
    assert_eq!(
        rate_publication_date("USD-SOFR", val_date).expect("SOFR Good Friday"),
        d(2025, Month::April, 21)
    );

    // T+0 publication lag aliases publish on the value date itself.
    for alias in t_plus_0_aliases {
        assert_eq!(
            rate_publication_date(alias, val_date).expect("T+0 pub"),
            val_date,
            "T+0 mismatch for {alias}"
        );
    }

    // Verify observed_index_fixing respects published_today on publication_date.
    let series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(val_date, 0.043)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("series");
    let pub_mon = d(2025, Month::April, 21);
    assert_eq!(
        observed_index_fixing(val_date, Some(&series), "USD-SOFR", pub_mon, false)
            .expect("pre-release"),
        None
    );
    assert_eq!(
        observed_index_fixing(val_date, Some(&series), "USD-SOFR", pub_mon, true)
            .expect("post-release"),
        Some(0.043)
    );
}

#[test]
fn tier1_registered_term_indices_joint_calendars_and_eom_roll() {
    let all_term_aliases = [
        "USD-SOFR-1M",
        "SOFR-1M",
        "USD-SOFR-3M",
        "SOFR-3M",
        "USD-SOFR-6M",
        "SOFR-6M",
        "USD-Standard-Swap",
        "USD-LIBOR-3M",
        "LIBOR-3M",
        "EUR-EURIBOR-3M",
        "EUR-EURIBOR-6M",
        "AUD-BBSW-3M",
        "BBSW-3M",
        "AUD-BBSW-6M",
        "BBSW-6M",
        "USD-Deposit",
        "USD-DEPOSIT",
    ];
    for alias in all_term_aliases {
        let reset = term_reset_date(alias, d(2025, Month::March, 17), 2, None, None)
            .expect("term_reset_date for registered alias");
        assert!(reset < d(2025, Month::March, 17), "reset lag for {alias}");
        let (s, e, alpha) = term_index_interval(
            alias,
            None,
            None,
            reset,
            (d(2025, Month::March, 17), d(2025, Month::June, 17), 0.25),
            &WEEKENDS_ONLY,
        )
        .expect("term_index_interval for registered alias");
        assert!(e > s && alpha > 0.0, "interval for {alias}");
    }

    // Joint calendar "usny+sofr": USD-SOFR-3M with fixing_calendar_id = "usny" skips Good Friday 2025-04-18.
    let reset_sofr_gf = term_reset_date(
        "USD-SOFR-3M",
        d(2025, Month::April, 21),
        1,
        None,
        Some("usny"),
    )
    .expect("joint usny+sofr reset");
    assert_eq!(
        reset_sofr_gf,
        d(2025, Month::April, 17),
        "must skip Good Friday 2025-04-18 on joint usny+sofr calendar"
    );

    // Joint calendar "usny+gblo": USD-LIBOR-3M skips UK Spring Bank Holiday 2025-05-26 AND US Memorial Day.
    // Test May 5, 2025 (Early May Bank Holiday in GBLO, OPEN in USNY!).
    let reset_libor_uk = term_reset_date(
        "USD-LIBOR-3M",
        d(2025, Month::May, 6),
        1,
        None,
        Some("usny"),
    )
    .expect("joint usny+gblo reset");
    assert_eq!(
        reset_libor_uk,
        d(2025, Month::May, 2),
        "must skip UK Early May Bank Holiday 2025-05-05 on joint usny+gblo"
    );

    // AUD-BBSW-3M has index_settlement_days = 0 (spot == fixing) and Act365F.
    let bbsw_fix = d(2025, Month::March, 17);
    let (bs, be, balpha) = term_index_interval(
        "AUD-BBSW-3M",
        None,
        None,
        bbsw_fix,
        (bbsw_fix, d(2025, Month::June, 17), 0.25),
        &WEEKENDS_ONLY,
    )
    .expect("BBSW-3M interval");
    assert_eq!(bs, bbsw_fix);
    assert!((balpha - (be - bs).whole_days() as f64 / 365.0).abs() < 1e-12);

    // index_business_eom: true on EUR-EURIBOR-3M & USD-LIBOR-3M:
    // Fixing 2025-02-26 -> spot T+2 = 2025-02-28 (last business day of Feb) -> 3M rolls to May 30 (last biz day of May)!
    let (es, ee, _) = term_index_interval(
        "EUR-EURIBOR-3M",
        None,
        None,
        d(2025, Month::February, 26),
        (d(2025, Month::February, 28), d(2025, Month::May, 28), 0.25),
        &WEEKENDS_ONLY,
    )
    .expect("EURIBOR EOM roll");
    assert_eq!(es, d(2025, Month::February, 28));
    assert_eq!(ee, d(2025, Month::May, 30));

    let (ls, le, _) = term_index_interval(
        "USD-LIBOR-3M",
        None,
        None,
        d(2025, Month::February, 26),
        (d(2025, Month::February, 28), d(2025, Month::May, 28), 0.25),
        &WEEKENDS_ONLY,
    )
    .expect("LIBOR EOM roll");
    assert_eq!(ls, d(2025, Month::February, 28));
    assert_eq!(le, d(2025, Month::May, 30));
}

#[test]
fn tier1_compiled_floating_coupon_term_and_overnight_lifecycle() {
    let start = d(2025, Month::January, 6);
    let end = d(2025, Month::January, 20);
    let pay = d(2025, Month::January, 22);
    let af = 14.0 / 360.0;

    // 1. Term CompiledFloatingCoupon with Split cash/PIK.
    let term = CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: start,
            accrual_end: end,
            payment_date: pay,
            day_count: DayCount::Act360,
            day_count_context: DayCountContext::default(),
            accrual_factor: af,
        },
        FloatingCouponEconomics {
            cash_fraction: 0.7,
            pik_fraction: 0.3,
            rate_params: FloatingRateParams {
                spread_bp: 100.0,
                gearing: 1.0,
                gearing_includes_spread: true,
                ..Default::default()
            },
        },
        FloatingRateObservation::Term {
            reset_date: d(2025, Month::January, 2),
        },
        Vec::new(),
    )
    .expect("compile term coupon");

    assert_eq!(term.period().accrual_start, start);
    assert!((term.economics().cash_fraction - 0.7).abs() < 1e-15);
    assert!(matches!(
        term.observation(),
        FloatingRateObservation::Term { .. }
    ));

    let mut term_state = FloatingCouponReplayState::default();
    assert!(!term_state.is_live());
    term.observe_term(&mut term_state, 0.04)
        .expect("observe term");
    assert_eq!(term_state.term_index_rate(), Some(0.04));
    term.capture_notional(&mut term_state, 1_000_000.0)
        .expect("capture notional");
    assert!(term_state.is_live());
    assert_eq!(term_state.notional(), Some(1_000_000.0));

    assert_eq!(
        term.accrued_amount(&term_state, start).expect("at start"),
        0.0
    );
    let mid_accr = term
        .accrued_amount(&term_state, d(2025, Month::January, 13))
        .expect("mid accrued");
    let expected_mid = 1_000_000.0 * 0.05 * (7.0 / 360.0);
    assert!((mid_accr - expected_mid).abs() < 1e-9);
    assert_eq!(term.accrued_amount(&term_state, pay).expect("at pay"), 0.0);

    let settlement = term.settle(&term_state).expect("settle term");
    let expected_total = 1_000_000.0 * 0.05 * af;
    assert!((settlement.all_in_rate - 0.05).abs() < 1e-12);
    assert!((settlement.total_amount - expected_total).abs() < 1e-10);
    assert!(
        (settlement.cash_amount + settlement.pik_amount - settlement.total_amount).abs() < 1e-10
    );

    // 2. Overnight CompiledFloatingCoupon with Daily bounds.
    let ov_sched = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("compile overnight");
    let constraints = OvernightRateConstraints {
        application: OvernightIndexConstraintApplication::Daily,
        index_floor_bp: Some(300.0),
        index_cap_bp: Some(500.0),
    };
    let ov = CompiledFloatingCoupon::compile_with_nominal_dates(
        FloatingCouponPeriod {
            accrual_start: start,
            accrual_end: end,
            payment_date: pay,
            day_count: DayCount::Act360,
            day_count_context: DayCountContext::default(),
            accrual_factor: af,
        },
        FloatingCouponEconomics {
            cash_fraction: 1.0,
            pik_fraction: 0.0,
            rate_params: FloatingRateParams {
                spread_bp: 50.0,
                gearing: 1.0,
                gearing_includes_spread: true,
                index_floor_bp: Some(300.0),
                index_cap_bp: Some(500.0),
                ..Default::default()
            },
        },
        FloatingRateObservation::Overnight {
            schedule: ov_sched,
            day_count_basis: 360.0,
            constraints,
        },
        Vec::new(),
    )
    .expect("compile overnight coupon");

    let mut ov_state = FloatingCouponReplayState::default();
    ov.capture_notional(&mut ov_state, 1_000_000.0)
        .expect("capture notional");
    let mid = d(2025, Month::January, 13);
    ov.advance_overnight(&mut ov_state, mid, |_| Ok(0.02))
        .expect("advance to mid");
    // Daily floor 300bp clamps 2% to 3%, + 50bp spread = 3.5%.
    let ov_mid_accr = ov.accrued_amount(&ov_state, mid).expect("ov mid accrued");
    assert!(ov_mid_accr > 1_000_000.0 * 0.034 * (7.0 / 360.0));
    ov.advance_overnight(&mut ov_state, end, |_| Ok(0.02))
        .expect("advance to end");
    let ov_settle = ov.settle(&ov_state).expect("settle overnight");
    assert!(ov_settle.projected_index_rate < ov_settle.all_in_rate);
    assert!(ov_settle.all_in_rate > 0.035);
}

#[test]
fn tier1_rate_helpers_calculate_and_project_conventions() {
    assert_eq!(
        overnight_day_count_basis(DayCount::Act360).expect("360"),
        360.0
    );
    assert_eq!(
        overnight_day_count_basis(DayCount::Act365F).expect("365"),
        365.0
    );

    // apply_bp_bounds floor & cap ordering.
    assert!((apply_bp_bounds(0.01, Some(200.0), Some(500.0)) - 0.02).abs() < 1e-15);
    assert!((apply_bp_bounds(0.08, Some(200.0), Some(500.0)) - 0.05).abs() < 1e-15);
    assert!((apply_bp_bounds(-0.01, None, None) - (-0.01)).abs() < 1e-15);

    // calculate_floating_rate gearing_includes_spread = true vs false.
    let p_inc = FloatingRateParams {
        spread_bp: 150.0,
        gearing: 1.5,
        gearing_includes_spread: true,
        ..Default::default()
    };
    let p_exc = FloatingRateParams {
        gearing_includes_spread: false,
        ..p_inc
    };
    assert!((calculate_floating_rate(0.04, &p_inc) - 0.0825).abs() < 1e-15);
    assert!((calculate_floating_rate(0.04, &p_exc) - 0.075).abs() < 1e-15);

    // project_index_rate, project_floating_rate, project_overnight_rate, validate_projection_tenor.
    let base = d(2025, Month::January, 1);
    let fwd_flat = ForwardCurve::flat("USD-SOFR-3M", base, 0.045, DayCount::Act360).expect("fwd");
    validate_projection_tenor("USD-SOFR-3M", None, &fwd_flat).expect("metadata-free curve passes");

    let fwd_with_tenor = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, (-0.045_f64).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("fwd with tenor");
    validate_projection_tenor("USD-SOFR-3M", None, &fwd_with_tenor).expect("matching tenor");

    let idx_r = project_index_rate(&fwd_flat, base, d(2025, Month::April, 1), 0.25).expect("idx");
    let flt_r = project_floating_rate(&fwd_flat, &p_exc, base, d(2025, Month::April, 1), 0.25)
        .expect("flt");
    let expected_simple = ((0.045_f64 * 0.25).exp() - 1.0) / 0.25;
    assert!((idx_r - expected_simple).abs() < 1e-12);
    assert!((flt_r - (idx_r * 1.5 + 0.015)).abs() < 1e-12);

    let ov_360 =
        project_overnight_rate(&fwd_flat, base, d(2025, Month::January, 2), 360.0).expect("ov 360");
    let ov_365 =
        project_overnight_rate(&fwd_flat, base, d(2025, Month::January, 2), 365.0).expect("ov 365");
    assert!(
        ov_365 > ov_360,
        "same DF over 1/365 vs 1/360 scales rate by 365/360"
    );

    // Verify canonical presets.
    let sofr = FloatingRateSpec::sofr(dec!(125));
    let sonia = FloatingRateSpec::sonia(dec!(75));
    let euribor = FloatingRateSpec::euribor_3m(dec!(50));
    sofr.validate().expect("sofr valid");
    sonia.validate().expect("sonia valid");
    euribor.validate().expect("euribor valid");
    assert!(sofr.compounding.expect("sofr comp").is_overnight());
    assert!(sonia.compounding.expect("sonia comp").is_overnight());
    assert!(!euribor.compounding.unwrap_or_default().is_overnight());
}

// ---------------------------------------------------------------------------
// Area 8: Fixings Materialization & Projection (5 isolated happy-path tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_materialize_fixings_realizes_crossed_overnight_and_term_schedules() {
    let issue = d(2025, Month::January, 15);
    let mat = d(2025, Month::July, 15);
    let old_date = d(2025, Month::January, 10);
    let new_date = d(2025, Month::February, 3);

    let market = flat_forward_market("USD-SOFR", old_date, 0.045, DayCount::Act360)
        .insert(ForwardCurve::flat("USD-SOFR-3M", old_date, 0.048, DayCount::Act360).expect("3m"))
        .expect("insert 3m");

    let s_ov = build_sofr_schedule(issue, mat, &market, old_date);
    let mut b_term = CashFlowSchedule::builder();
    let _ = b_term
        .principal(usd_i(1_000_000), issue, mat)
        .floating_cf(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: dec!(100),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: Default::default(),
                reset_frequency: Tenor::quarterly(),
                index_tenor: Some(Tenor::quarterly()),
                reset_lag_days: 2,
                fixing_calendar_id: Some("usny".into()),
                compounding: None,
                overnight_basis: None,
                index_day_count: None,
            },
            coupon_type: CouponType::Cash,
            schedule: quarterly_act360(),
        });
    let s_term = b_term
        .build_as_of(&market, old_date)
        .expect("build term schedule");

    let rolled =
        materialize_fixings(&market, [&s_ov, &s_term], old_date, new_date).expect("materialize");

    let sofr_series = rolled.get_series("FIXING:USD-SOFR").expect("SOFR series");
    assert_eq!(sofr_series.currency(), None);
    assert_eq!(sofr_series.interpolation(), SeriesInterpolation::Step);
    assert!(!sofr_series.observations().is_empty());
    // Uncrossed future dates (e.g. April) must NOT be inserted.
    assert!(
        sofr_series
            .observations()
            .iter()
            .all(|(dt, _)| *dt < new_date)
    );
    assert!(rolled.get_series("FIXING:USD-SOFR-3M").is_ok());

    // Rebuilding both schedules at new_date reproduces opening coupon amounts!
    let s_ov_rebuilt = build_sofr_schedule(issue, mat, &rolled, new_date);
    let s_term_rebuilt = b_term.build_as_of(&rolled, new_date).expect("rebuild term");
    for (a, b) in s_ov.coupons().zip(s_ov_rebuilt.coupons()) {
        assert!(
            (a.get_amount().amount() - b.get_amount().amount()).abs() < 1e-6,
            "SOFR coupon drift across fixing roll"
        );
    }
    for (a, b) in s_term.coupons().zip(s_term_rebuilt.coupons()) {
        assert!(
            (a.get_amount().amount() - b.get_amount().amount()).abs() < 1e-6,
            "term coupon drift across fixing roll"
        );
    }
}

#[test]
fn tier1_project_fixings_overwrites_unpublished_but_retains_published() {
    let old_date = d(2025, Month::January, 6);
    let new_date = d(2025, Month::January, 15);
    let past_val_date = d(2025, Month::January, 2); // pub Jan 3 < old_date (already published)
    let crossed_val_date = d(2025, Month::January, 8); // pub Jan 9 in (old_date, new_date)

    let market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(past_val_date, 0.041), (crossed_val_date, 0.099)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("seeded series"),
    );

    let sched = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: vec![
                ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: past_val_date,
                    value: Some(0.050),
                },
                ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: crossed_val_date,
                    value: Some(0.052),
                },
            ],
            ..Default::default()
        },
    )
    .expect("schedule");

    // materialize_fixings RETAINS pre-existing unpublished 0.099.
    let mat_ctx =
        materialize_fixings(&market, [&sched], old_date, new_date).expect("materialize_fixings");
    let mat_s = mat_ctx.get_series("FIXING:USD-SOFR").expect("mat series");
    assert_eq!(mat_s.get_value_exact(past_val_date).expect("past"), 0.041);
    assert_eq!(
        mat_s.get_value_exact(crossed_val_date).expect("crossed"),
        0.099
    );

    // project_fixings OVERWRITES unpublished 0.099 with 0.052 while RETAINING published 0.041!
    let proj_ctx = project_fixings(&market, &sched, old_date, new_date).expect("project_fixings");
    let proj_s = proj_ctx.get_series("FIXING:USD-SOFR").expect("proj series");
    assert_eq!(proj_s.get_value_exact(past_val_date).expect("past"), 0.041);
    assert_eq!(
        proj_s.get_value_exact(crossed_val_date).expect("crossed"),
        0.052
    );
}

#[test]
fn tier1_project_fixing_observations_direct_slice_and_series_metadata_preservation() {
    let old_date = d(2025, Month::January, 6);
    let new_date = d(2025, Month::January, 9);

    let market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:EUR-ESTR",
            vec![(d(2025, Month::January, 2), 0.029)],
            Some(Currency::EUR),
            SeriesInterpolation::Linear,
            SeriesExtrapolation::Flat,
        )
        .expect("EUR-ESTR series"),
    );

    let observations = vec![
        // EUR-ESTR T+1 on target2: Jan 7 -> pub Jan 8 < Jan 9 (crossed!)
        ProjectedFixing {
            series_id: "FIXING:EUR-ESTR".into(),
            date: d(2025, Month::January, 7),
            value: Some(0.031),
        },
        // CHF-SARON T+0: Jan 8 -> pub Jan 8 < Jan 9 (crossed!)
        ProjectedFixing {
            series_id: "FIXING:CHF-SARON".into(),
            date: d(2025, Month::January, 8),
            value: Some(0.012),
        },
        // Custom unregistered index T+0: Jan 7 -> pub Jan 7 < Jan 9 (crossed!)
        ProjectedFixing {
            series_id: "FIXING:CUSTOM-IDX".into(),
            date: d(2025, Month::January, 7),
            value: Some(0.065),
        },
    ];

    let rolled = project_fixing_observations(&market, &observations, old_date, new_date)
        .expect("project_fixing_observations");

    let estr = rolled.get_series("FIXING:EUR-ESTR").expect("ESTR");
    assert_eq!(estr.currency(), Some(Currency::EUR));
    assert_eq!(estr.interpolation(), SeriesInterpolation::Linear);
    assert_eq!(estr.extrapolation(), SeriesExtrapolation::Flat);
    assert_eq!(
        estr.get_value_exact(d(2025, Month::January, 7))
            .expect("jan 7"),
        0.031
    );
    assert_eq!(
        rolled
            .get_series("FIXING:CHF-SARON")
            .expect("SARON")
            .get_value_exact(d(2025, Month::January, 8))
            .expect("saron jan 8"),
        0.012
    );
    assert_eq!(
        rolled
            .get_series("FIXING:CUSTOM-IDX")
            .expect("CUSTOM")
            .get_value_exact(d(2025, Month::January, 7))
            .expect("custom jan 7"),
        0.065
    );
}

#[test]
fn tier1_publication_phase_roll_pre_vs_post_release() {
    let fri = d(2025, Month::January, 3);
    let mon = d(2025, Month::January, 6); // SOFR publication date for fri
    let old_date = d(2025, Month::January, 2);

    let sched = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: vec![ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: fri,
                value: Some(0.044),
            }],
            ..Default::default()
        },
    )
    .expect("sched");

    // Pre-release: USD-SOFR NOT published on old_date -> rolling to mon leaves fri unmaterialized.
    let pre_market = MarketContext::new();
    let pre_rolled =
        materialize_fixings(&pre_market, [&sched], old_date, mon).expect("pre-release roll");
    assert!(!pre_rolled.get_fixing_published("USD-SOFR", mon));
    assert_input_not_found(pre_rolled.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");

    // Post-release: USD-SOFR published on old_date -> publication phase rolls to mon -> fri materialized!
    let post_market = MarketContext::new()
        .with_published_fixings(old_date, vec!["USD-SOFR".into()])
        .expect("with_published_fixings");
    let post_rolled =
        materialize_fixings(&post_market, [&sched], old_date, mon).expect("post-release roll");
    assert!(post_rolled.get_fixing_published("USD-SOFR", mon));
    assert_eq!(
        post_rolled
            .get_series("FIXING:USD-SOFR")
            .expect("SOFR")
            .get_value_exact(fri)
            .expect("fri"),
        0.044
    );

    // Dual-series simultaneous publication phase roll:
    // USD-SOFR is published on old_date while EUR-ESTR is NOT published on old_date!
    // Rolling to mon (publication date for Fri Jan 3 on both sofr & target2) MUST materialize
    // USD-SOFR and carry published=true, while leaving EUR-ESTR unpublished and unmaterialized!
    let dual_sched = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: vec![
                ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: fri,
                    value: Some(0.044),
                },
                ProjectedFixing {
                    series_id: "FIXING:EUR-ESTR".into(),
                    date: fri,
                    value: Some(0.031),
                },
            ],
            ..Default::default()
        },
    )
    .expect("dual sched");
    let dual_rolled =
        materialize_fixings(&post_market, [&dual_sched], old_date, mon).expect("dual phase roll");
    assert!(dual_rolled.get_fixing_published("USD-SOFR", mon));
    assert!(!dual_rolled.get_fixing_published("EUR-ESTR", mon));
    assert_eq!(
        dual_rolled
            .get_series("FIXING:USD-SOFR")
            .expect("SOFR materialized")
            .get_value_exact(fri)
            .expect("fri"),
        0.044
    );
    assert_input_not_found(dual_rolled.get_series("FIXING:EUR-ESTR"), "FIXING:EUR-ESTR");
}

#[test]
fn tier1_multi_schedule_roll_deduplicates_consistent_fixings_and_merges_with_history() {
    let d1 = d(2025, Month::January, 2);
    let d2 = d(2025, Month::January, 6);
    let d3 = d(2025, Month::January, 7);

    let market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(d1, 0.040)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("history"),
    );

    let mk = |items: Vec<(Date, Option<f64>)>| {
        CashFlowSchedule::from_flows(
            vec![],
            Notional::par(1.0, Currency::USD).expect("par"),
            DayCount::Act360,
            CashFlowMeta {
                projected_fixings: items
                    .into_iter()
                    .map(|(date, value)| ProjectedFixing {
                        series_id: "FIXING:USD-SOFR".into(),
                        date,
                        value,
                    })
                    .collect(),
                ..Default::default()
            },
        )
        .expect("sched")
    };

    let s1 = mk(vec![(d2, None), (d3, Some(0.046))]);
    let s2 = mk(vec![(d2, Some(0.045)), (d3, None)]);
    let s3 = mk(vec![(d2, Some(0.045)), (d3, Some(0.046))]);

    let rolled = materialize_fixings(
        &market,
        [&s1, &s2, &s3],
        d(2025, Month::January, 3),
        d(2025, Month::January, 10),
    )
    .expect("multi-schedule materialize");
    let obs = rolled
        .get_series("FIXING:USD-SOFR")
        .expect("series")
        .observations();
    assert_eq!(obs, vec![(d1, 0.040), (d2, 0.045), (d3, 0.046)]);

    // Idempotent second roll.
    let rolled_again = materialize_fixings(
        &rolled,
        [&s1, &s2, &s3],
        d(2025, Month::January, 3),
        d(2025, Month::January, 10),
    )
    .expect("idempotent roll");
    assert_eq!(
        rolled_again
            .get_series("FIXING:USD-SOFR")
            .expect("series")
            .observations(),
        obs
    );

    // Interleaved two-pointer sorted merge guard (M5 M6):
    // Existing series holds [Jan 2, Jan 8, Jan 14]; additions supply [Jan 7 (between), Jan 8 (equal), Jan 10 (between)].
    // Trailing Jan 14 MUST be preserved in exact ascending sorted order for BOTH materialize and project!
    let jan2 = d(2025, Month::January, 2);
    let jan7 = d(2025, Month::January, 7);
    let jan8 = d(2025, Month::January, 8);
    let jan10 = d(2025, Month::January, 10);
    let jan14 = d(2025, Month::January, 14);
    let interleaved_market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(jan2, 0.040), (jan8, 0.099), (jan14, 0.055)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("interleaved history"),
    );
    let additions = vec![
        ProjectedFixing {
            series_id: "FIXING:USD-SOFR".into(),
            date: jan10,
            value: Some(0.048),
        },
        ProjectedFixing {
            series_id: "FIXING:USD-SOFR".into(),
            date: jan7,
            value: Some(0.046),
        },
        ProjectedFixing {
            series_id: "FIXING:USD-SOFR".into(),
            date: jan8,
            value: Some(0.047),
        },
    ];
    let add_sched = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: additions.clone(),
            ..Default::default()
        },
    )
    .expect("add sched");
    let roll_old = d(2025, Month::January, 6);
    let roll_new = d(2025, Month::January, 15);

    // materialize_fixings retains existing Jan 8 (0.099) and preserves trailing Jan 14 (0.055)!
    let mat_inter = materialize_fixings(&interleaved_market, [&add_sched], roll_old, roll_new)
        .expect("interleaved materialize");
    assert_eq!(
        mat_inter
            .get_series("FIXING:USD-SOFR")
            .expect("mat series")
            .observations(),
        vec![
            (jan2, 0.040),
            (jan7, 0.046),
            (jan8, 0.099),
            (jan10, 0.048),
            (jan14, 0.055),
        ]
    );

    // project_fixing_observations overwrites unpublished Jan 8 (0.099 -> 0.047) and preserves trailing Jan 14!
    let proj_inter =
        project_fixing_observations(&interleaved_market, &additions, roll_old, roll_new)
            .expect("interleaved project");
    assert_eq!(
        proj_inter
            .get_series("FIXING:USD-SOFR")
            .expect("proj series")
            .observations(),
        vec![
            (jan2, 0.040),
            (jan7, 0.046),
            (jan8, 0.047),
            (jan10, 0.048),
            (jan14, 0.055),
        ]
    );
}

// ---------------------------------------------------------------------------
// Area 7: Debt Sculpting (5 isolated happy-path tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_sculpt_fixed_constant_and_stepped_dscr_closed_form_match() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2029, Month::January, 1);
    let cfads = vec![
        (d(2026, Month::January, 1), usd(130.0)),
        (d(2027, Month::January, 1), usd(156.0)),
        (d(2028, Month::January, 1), usd(182.0)),
        (d(2029, Month::January, 1), usd(140.0)),
    ];

    let req_const = SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads,
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed { rate: 0.08 },
        schedule: annual_30360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let res_const = sculpt_debt(&req_const, None).expect("constant DSCR sculpt");
    assert_eq!(
        res_const.binding_constraint,
        SculptingBindingConstraint::Dscr
    );
    assert!((res_const.dscr_uplift_factor - 1.0).abs() < 1e-12);

    let expected_const = (130.0 / 1.30) / 1.08
        + (156.0 / 1.30) / 1.08_f64.powi(2)
        + (182.0 / 1.30) / 1.08_f64.powi(3)
        + (140.0 / 1.30) / 1.08_f64.powi(4);
    assert!((res_const.sized_principal.amount() - expected_const).abs() < 1e-6);

    // Stepped DSCR with step dates EQUAL to exact accrual_end dates (first period 2026-01-01
    // and interior period 2028-01-01), proving `<=` (NOT `<`) boundary semantics in TargetDscrSpec::at!
    let mut req_exact_boundary = req_const.clone();
    req_exact_boundary.target_dscr = TargetDscrSpec::Stepped {
        schedule: vec![
            (d(2026, Month::January, 1), 1.30),
            (d(2028, Month::January, 1), 1.40),
        ],
    };
    let res_boundary = sculpt_debt(&req_exact_boundary, None).expect("exact-boundary stepped DSCR");
    assert_eq!(res_boundary.periods[0].target_dscr, 1.30);
    assert_eq!(res_boundary.periods[1].target_dscr, 1.30);
    assert_eq!(res_boundary.periods[2].target_dscr, 1.40);
    assert_eq!(res_boundary.periods[3].target_dscr, 1.40);
    let expected_boundary = (130.0 / 1.30) / 1.08
        + (156.0 / 1.30) / 1.08_f64.powi(2)
        + (182.0 / 1.40) / 1.08_f64.powi(3)
        + (140.0 / 1.40) / 1.08_f64.powi(4);
    assert!((res_boundary.sized_principal.amount() - expected_boundary).abs() < 1e-6);

    // Stepped DSCR: 1.30x Y1-Y3, 1.40x Y4.
    let mut req_step = req_const;
    req_step.target_dscr = TargetDscrSpec::Stepped {
        schedule: vec![
            (d(2025, Month::January, 1), 1.30),
            (d(2028, Month::January, 2), 1.40),
        ],
    };
    let res_step = sculpt_debt(&req_step, None).expect("stepped DSCR sculpt");
    let expected_step = 100.0 / 1.08
        + 120.0 / 1.08_f64.powi(2)
        + 140.0 / 1.08_f64.powi(3)
        + 100.0 / 1.08_f64.powi(4);
    assert!((res_step.sized_principal.amount() - expected_step).abs() < 1e-6);

    // Plugging res_step.amortization into CashFlowBuilder reproduces exact schedule (dates, kinds, exact Decimal amounts)!
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(res_step.sized_principal, issue, mat)
        .amortization(res_step.amortization.clone())
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.08),
            schedule: annual_30360(),
        });
    let rebuilt = b.build(None).expect("rebuilt");
    assert_eq!(
        rebuilt.get_flows().len(),
        res_step.schedule.get_flows().len()
    );
    for (got, exp) in rebuilt
        .get_flows()
        .iter()
        .zip(res_step.schedule.get_flows().iter())
    {
        assert_eq!(got.get_date(), exp.get_date());
        assert_eq!(got.get_kind(), exp.get_kind());
        assert_eq!(
            got.get_amount().amount_decimal(),
            exp.get_amount().amount_decimal()
        );
    }
}

#[test]
fn tier1_sculpt_aggregate_by_period_monthly_cfads_into_quarterly_debt() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let monthly_sorted = vec![
        (d(2025, Month::February, 1), usd(10.0)),
        (d(2025, Month::March, 1), usd(15.0)),
        (d(2025, Month::April, 1), usd(20.0)),
        (d(2025, Month::May, 1), usd(12.0)),
        (d(2025, Month::June, 1), usd(18.0)),
        (d(2025, Month::July, 1), usd(25.0)),
        (d(2025, Month::August, 1), usd(20.0)),
        (d(2025, Month::September, 1), usd(20.0)),
        (d(2025, Month::October, 1), usd(20.0)),
        (d(2025, Month::November, 1), usd(30.0)),
        (d(2025, Month::December, 1), usd(30.0)),
        (d(2026, Month::January, 1), usd(30.0)),
    ];
    let monthly_scrambled = vec![
        monthly_sorted[11],
        monthly_sorted[2],
        monthly_sorted[7],
        monthly_sorted[0],
        monthly_sorted[9],
        monthly_sorted[4],
        monthly_sorted[1],
        monthly_sorted[10],
        monthly_sorted[5],
        monthly_sorted[3],
        monthly_sorted[8],
        monthly_sorted[6],
    ];

    let mk_req = |cfads| SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads,
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: quarterly_act360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    };

    let r_sorted = sculpt_debt(&mk_req(monthly_sorted), None).expect("sorted agg");
    let r_scrambled = sculpt_debt(&mk_req(monthly_scrambled), None).expect("scrambled agg");

    assert_eq!(r_sorted.periods.len(), 4);
    assert!((r_sorted.periods[0].cfads.amount() - 45.0).abs() < 1e-9);
    assert!((r_sorted.periods[1].cfads.amount() - 55.0).abs() < 1e-9);
    assert!((r_sorted.periods[2].cfads.amount() - 60.0).abs() < 1e-9);
    assert!((r_sorted.periods[3].cfads.amount() - 90.0).abs() < 1e-9);
    assert_eq!(
        r_sorted.sized_principal.amount_decimal(),
        r_scrambled.sized_principal.amount_decimal()
    );
    for p in &r_scrambled.periods {
        assert!((p.actual_dscr.expect("dscr") - 1.25).abs() < 1e-5);
    }
}

#[test]
fn tier1_sculpt_floating_overnight_sofr_with_seasoned_fixings_and_fees() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let as_of = d(2025, Month::January, 15);

    // Populate daily SOFR fixings across the lookback & seasoned window.
    let sofr_cal = calendar_by_id_strict("sofr").expect("sofr cal");
    let mut fixings = Vec::new();
    let mut cur = d(2024, Month::December, 20);
    while cur <= as_of {
        if sofr_cal.is_business_day(cur).expect("sofr biz day") {
            fixings.push((cur, 0.044));
        }
        cur += Duration::days(1);
    }
    let market = flat_forward_market("USD-SOFR", issue, 0.042, DayCount::Act360).insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            fixings,
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("SOFR fixings"),
    );

    let req = SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads: vec![
            (d(2025, Month::April, 1), usd(120.0)),
            (d(2025, Month::July, 1), usd(125.0)),
            (d(2025, Month::October, 1), usd(130.0)),
            (d(2026, Month::January, 1), usd(135.0)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Floating(FloatingRateSpec::sofr(dec!(200))),
        schedule: quarterly_act360(),
        periodic_fee_bp: dec!(50),
        constraints: SculptingConstraints::default(),
        as_of: Some(as_of),
    };

    let res = sculpt_debt(&req, Some(&market)).expect("overnight SOFR sculpt");
    res.schedule.validate().expect("sculpted schedule valid");
    assert_eq!(res.periods.len(), 4);
    for p in &res.periods {
        assert!(p.fees.amount() > 0.0, "periodic fee must be positive");
        assert!(
            p.effective_rate > 0.06 && p.effective_rate < 0.07,
            "SOFR + 200bp expected near 6.2-6.5%, got {}",
            p.effective_rate
        );
        assert!(
            (p.actual_dscr.expect("dscr") - 1.30).abs() < 1e-5,
            "actual_dscr mismatch on {}: {:?}",
            p.accrual_end,
            p.actual_dscr
        );
    }
}

#[test]
fn tier1_sculpt_llcr_with_external_discount_curve_and_brent_uplift() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2029, Month::January, 1);
    let ois = DiscountCurve::flat("USD-OIS", issue, 0.04, DayCount::Act365F).expect("OIS");
    let market = MarketContext::new().insert(ois).expect("market");

    let req = SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads: vec![
            (d(2026, Month::January, 1), usd(130.0)),
            (d(2027, Month::January, 1), usd(150.0)),
            (d(2028, Month::January, 1), usd(170.0)),
            (d(2029, Month::January, 1), usd(190.0)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.20 },
        rate: RateSpec::Fixed { rate: 0.07 },
        schedule: annual_30360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints {
            grace_end: None,
            target_balloon: Some(usd(50.0)),
            max_debt: None,
            min_llcr: Some(1.80),
            llcr_discount_curve_id: Some(CurveId::new("USD-OIS")),
            non_negative_principal: true,
        },
        as_of: None,
    };

    let res = sculpt_debt(&req, Some(&market)).expect("LLCR external curve sculpt");
    assert_eq!(res.binding_constraint, SculptingBindingConstraint::MinLlcr);
    assert!((res.llcr.expect("llcr") - 1.80).abs() < 1e-6);
    assert!(res.dscr_uplift_factor > 1.0);
    // Because target_balloon == 50.0 > 0, Brent solver adjusts uplift differently from naive unconstrained / sized!
    let naive_ratio = res.unconstrained_principal.amount() / res.sized_principal.amount();
    assert!(
        (res.dscr_uplift_factor - naive_ratio).abs() > 1e-4,
        "target_balloon must trigger non-naive Brent uplift ({} vs naive {naive_ratio})",
        res.dscr_uplift_factor
    );
    assert!((res.periods[3].closing_balance.amount() - 50.0).abs() < 1e-6);
    assert!(res.min_dscr >= 1.20 - 1e-5);
}

#[test]
fn tier1_sculpt_to_table_all_columns_and_conservation() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2029, Month::January, 1);
    let req = SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads: vec![
            (d(2026, Month::January, 1), usd(120.0)),
            (d(2027, Month::January, 1), usd(150.0)),
            (d(2028, Month::January, 1), usd(170.0)),
            (d(2029, Month::January, 1), usd(190.0)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: annual_30360(),
        periodic_fee_bp: dec!(25),
        constraints: SculptingConstraints {
            grace_end: Some(d(2026, Month::January, 1)),
            target_balloon: Some(usd(40.0)),
            max_debt: None,
            min_llcr: None,
            llcr_discount_curve_id: None,
            non_negative_principal: true,
        },
        as_of: None,
    };

    let res = sculpt_debt(&req, None).expect("sculpt with grace + fees + balloon");
    let table = res.to_table().expect("to_table");

    assert_sculpt_table_matches_periods(&table, &res.periods, "USD");
    assert!(res.periods.iter().all(|p| p.fees.amount() > 0.0));

    // Exact balance & debt-service conservation checks.
    assert_eq!(res.periods[0].opening_balance, res.sized_principal);
    assert_eq!(res.periods[0].scheduled_principal.amount_decimal(), dec!(0));
    let mut sum_prin = Decimal::ZERO;
    for i in 0..res.periods.len() {
        let p = &res.periods[i];
        if i > 0 {
            assert_eq!(p.opening_balance, res.periods[i - 1].closing_balance);
        }
        assert_eq!(
            p.total_debt_service.amount_decimal(),
            p.interest.amount_decimal()
                + p.fees.amount_decimal()
                + p.scheduled_principal.amount_decimal()
        );
        sum_prin += p.scheduled_principal.amount_decimal();
    }
    let balloon_dec = res
        .periods
        .last()
        .expect("last")
        .closing_balance
        .amount_decimal();
    assert!((balloon_dec - dec!(40)).abs() < dec!(0.0001));
    assert_eq!(sum_prin + balloon_dec, res.sized_principal.amount_decimal());

    // Lagging settlement leaves contractual coverage and balances unchanged.
    let mut lagged_req = req;
    lagged_req.schedule.payment_lag_days = 2;
    let res_lag = sculpt_debt(&lagged_req, None).expect("lagged sculpt");
    let table_lag = res_lag.to_table().expect("lagged to_table");
    assert_sculpt_table_matches_periods(&table_lag, &res_lag.periods, "USD");
    let mut lag_sum_prin = Decimal::ZERO;
    for (p, unlagged) in res_lag.periods.iter().zip(&res.periods) {
        assert_eq!(p.fees, unlagged.fees);
        assert_eq!(p.total_debt_service, unlagged.total_debt_service);
        assert_eq!(p.closing_balance, unlagged.closing_balance);
        assert_eq!(p.actual_dscr, unlagged.actual_dscr);
        assert!(
            p.payment_date > p.accrual_end,
            "payment_lag_days=2 must produce payment_date > accrual_end ({} vs {})",
            p.payment_date,
            p.accrual_end
        );
        lag_sum_prin += p.scheduled_principal.amount_decimal();
    }
    let lag_balloon = res_lag
        .periods
        .last()
        .expect("last")
        .closing_balance
        .amount_decimal();
    assert!((lag_balloon - dec!(40)).abs() < dec!(0.0001));
    assert_eq!(
        lag_sum_prin + lag_balloon,
        res_lag.sized_principal.amount_decimal()
    );
}
