//! Tier 1 happy-path tests for Areas 6, 7, and 8:
//! 6. Overnight Engine, Floating Replay & Rate Index Conventions
//! 7. Debt Sculpting (`sculpt_debt`, `SculptingRequest`, `SculptedDebtResult`)
//! 8. Fixings (`materialize_fixings`, `project_fixings`)

use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CompiledFloatingCoupon, CouponType, FixedCouponSpec,
    FloatingCouponEconomics, FloatingCouponPeriod, FloatingCouponReplayState, FloatingCouponSpec,
    FloatingLegCompounding, FloatingRateObservation, FloatingRateParams, FloatingRateSpec,
    Notional, OvernightIndexConstraintApplication, OvernightObservationSchedule,
    OvernightRateConstraints, RATE_INDEX_CONVENTIONS_JSON, RateSpec, RollRule, ScheduleParams,
    apply_bp_bounds, calculate_floating_rate, observed_index_fixing, overnight_day_count_basis,
    project_index_rate, project_overnight_rate, rate_publication_date, term_index_interval,
    term_reset_date, validate_projection_tenor,
};
use finstack_quant_cashflows::fixings::{ProjectedFixing, materialize_fixings, project_fixings};
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, StubKind, Tenor, WEEKENDS_ONLY,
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

fn sofr_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: "USD-SOFR".into(),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: OvernightIndexConstraintApplication::default(),
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

fn euribor_3m_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "EUR-EURIBOR-3M".into(),
        forward_curve_id: "EUR-EURIBOR-3M".into(),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: OvernightIndexConstraintApplication::default(),
        reset_frequency: Tenor::quarterly(),
        index_tenor: Some(Tenor::quarterly()),
        reset_lag_days: 2,
        fixing_calendar_id: Some("target2".into()),
        compounding: None,
        overnight_basis: None,
        index_day_count: None,
    }
}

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
            rate_spec: sofr_rate(dec!(100)),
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
    b.build(Some(market), Some(as_of))
        .expect("build SOFR schedule")
}

// ---------------------------------------------------------------------------
// Area 6: Overnight Engine, Floating Replay & Index Conventions (5 tests)
// ---------------------------------------------------------------------------

#[test]
fn tier1_overnight_all_four_methods_incremental_matches_oneshot() {
    let start = d(2025, Month::January, 6); // Monday
    let end = d(2025, Month::January, 20); // Monday (14 days spanning 2 weekends)

    assert_eq!(
        FloatingLegCompounding::rate_cutoff(2),
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 }
    );

    // Offline Decimal replay of the ten business observations through 20 January.
    // The last two columns give the raw annualized ACT/360 rate and daily-bounded
    // rate. None of the raw rates breaches the period limits.
    let methods = [
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            0.040098515857333684,
            0.04038459974606277,
        ),
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 3 },
            0.042351198459972254,
            0.041171230050099,
        ),
        (
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
            0.04052765904023654,
            0.04038459974606277,
        ),
        (
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
            0.03934753540057481,
            0.04038459974606277,
        ),
        (
            FloatingLegCompounding::SimpleAverage,
            0.04007142857142857,
            0.040357142857142855,
        ),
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
        const DAILY_FIXINGS: [f64; 17] = [
            0.0315, 0.033, 0.0345, 0.036, 0.0375, 0.039, 0.0405, 0.042, 0.0435, 0.045, 0.0465,
            0.048, 0.0495, 0.051, 0.03, 0.0315, 0.033,
        ];
        Ok(DAILY_FIXINGS[usize::from(slice.observation_date.day()) - 1])
    };

    for (method, raw, daily) in methods {
        let sched = OvernightObservationSchedule::compile(start, end, method, &WEEKENDS_ONLY)
            .expect("compile overnight schedule");
        assert_eq!(sched.observations().len(), 10);
        for (constraints, bounded) in constraint_sets.into_iter().zip([raw, daily, raw]) {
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
            for result in [oneshot, incremental] {
                assert_eq!(result.weight_days, 14);
                assert!(
                    (result.projected_rate - raw).abs() < 1e-13,
                    "raw {method:?}"
                );
                assert!(
                    (result.constrained_rate - bounded).abs() < 1e-13,
                    "bounded {method:?}"
                );
            }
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
fn tier1_overnight_fixings_show_weights_and_accrued_return() {
    let start = d(2025, Month::January, 6); // Monday
    let end = d(2025, Month::January, 20);
    let history = [
        (6, 0.039),
        (7, 0.0405),
        (8, 0.042),
        (9, 0.0435),
        (10, 0.045),
        (13, 0.0495),
        (14, 0.051),
        (15, 0.03),
        (16, 0.0315),
        (17, 0.033),
    ]
    .map(|(day, rate)| (d(2025, Month::January, day), rate))
    .to_vec();
    let market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:TEST-ON",
            history,
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixing history"),
    );
    let spec = |method, floor_bp: Option<Decimal>, cap_bp: Option<Decimal>| FloatingRateSpec {
        index_id: "TEST-ON".into(),
        forward_curve_id: "TEST-ON".into(),
        fixing_calendar_id: Some("weekends_only".into()),
        compounding: Some(method),
        index_floor_bp: floor_bp,
        index_cap_bp: cap_bp,
        ..sofr_rate(dec!(0))
    };
    let in_arrears = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };

    // Returns come from an offline 40-digit Decimal replay of the same ten fixings.
    for (method, floor_bp, cap_bp, expected) in [
        (in_arrears, None, None, 0.0015593867277851988),
        (
            in_arrears,
            Some(dec!(350)),
            Some(dec!(450)),
            0.0015705122123468855,
        ),
        (
            FloatingLegCompounding::SimpleAverage,
            None,
            None,
            0.0015583333333333333,
        ),
    ] {
        let rows = spec(method, floor_bp, cap_bp)
            .overnight_fixings(start, end, &market, end)
            .expect("published fixings")
            .rows;
        assert_eq!(
            rows.iter().map(|row| row.weight_days).collect::<Vec<_>>(),
            [1, 1, 1, 1, 3, 1, 1, 1, 1, 3]
        );
        assert!(rows.iter().all(|row| row.published));
        let last = rows.last().expect("ten rows");
        assert_eq!(last.weight_end, end);
        assert!((last.accrued_return - expected).abs() < 1e-15, "{method:?}");
    }

    let rows = spec(in_arrears, None, None)
        .overnight_fixings(start, end, &market, end)
        .expect("published fixings")
        .rows;
    let friday = rows[4];
    assert_eq!(friday.observation_date, d(2025, Month::January, 10));
    assert!((friday.growth_factor - 1.000375).abs() < 1e-15);
    assert!((friday.accrued_return - 0.0008335839765070544).abs() < 1e-15);
}

#[test]
fn tier1_overnight_fixings_agree_with_the_built_coupon() {
    let start = d(2025, Month::January, 6);
    let end = d(2025, Month::January, 13);
    let as_of = d(2025, Month::January, 9);
    let history = (1..=8)
        .map(|day| (d(2025, Month::January, day), 0.043))
        .collect();
    let market = flat_forward_market("USD-SOFR", as_of, 0.05, DayCount::Act360).insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            history,
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixing history"),
    );
    let spec = sofr_rate(dec!(0));
    let rows = spec
        .overnight_fixings(start, end, &market, as_of)
        .expect("published and projected fixings")
        .rows;
    assert!(rows.first().is_some_and(|row| row.published));
    assert!(rows.last().is_some_and(|row| !row.published));

    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(usd_i(1_000_000), start, end)
        .floating_cf(FloatingCouponSpec {
            rate_spec: spec,
            coupon_type: CouponType::Cash,
            schedule: ScheduleParams {
                frequency: Tenor::weekly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        });
    let schedule = builder
        .build(Some(&market), Some(as_of))
        .expect("weekly coupon");
    let coupon = schedule
        .coupons()
        .next()
        .expect("one coupon")
        .get_amount()
        .amount();
    let accrued = rows.last().expect("rows").accrued_return;
    assert!((coupon - 1_000_000.0 * accrued).abs() < 0.01);
}

#[test]
fn tier1_overnight_fixings_reject_term_rates_and_missing_history() {
    let start = d(2025, Month::January, 6);
    let end = d(2025, Month::January, 13);
    let market = MarketContext::new();
    euribor_3m_rate(dec!(0))
        .overnight_fixings(start, end, &market, end)
        .expect_err("term rate has no daily fixings");
    sofr_rate(dec!(0))
        .overnight_fixings(start, end, &market, end)
        .expect_err("published fixing is missing");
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

    // QuantLib 1.43 settlement calendars, 17 April 2025 plus one business day.
    // Fedwire and Tokyo open on Good Friday. London and TARGET also close on Easter Monday.
    let t_plus_1_groups: &[(&[&str], Date)] = &[
        (
            &["USD-SOFR-OIS", "SOFR-OIS", "USD-SOFR", "SOFR"],
            d(2025, Month::April, 21),
        ),
        (
            &[
                "USD-FEDFUNDS-OIS",
                "USD-FEDFUNDS",
                "USD-FF-OIS",
                "USD-EFFR-OIS",
                "USD-EFFR",
            ],
            d(2025, Month::April, 18),
        ),
        (
            &["GBP-SONIA-OIS", "GBP-SONIA", "SONIA-OIS"],
            d(2025, Month::April, 22),
        ),
        (
            &[
                "EUR-ESTR-OIS",
                "EUR-ESTR",
                "ESTR-OIS",
                "EUR-EST-OIS",
                "EUR-EST",
                "EST-OIS",
            ],
            d(2025, Month::April, 22),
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
            d(2025, Month::April, 18),
        ),
        (
            &["CAD-CORRA", "CAD-CORRA-OIS", "CORRA"],
            d(2025, Month::April, 21),
        ),
    ];
    let t_plus_0_aliases = [
        "USD-OIS",
        "USD-ISDA-OIS",
        "CHF-SARON-OIS",
        "CHF-SARON",
        "SARON-OIS",
    ];

    let val_date = d(2025, Month::April, 17); // Thursday before Good Friday 2025-04-18
    for &(aliases, expected_pub) in t_plus_1_groups {
        for &alias in aliases {
            let got = rate_publication_date(alias, val_date).expect("rate_publication_date");
            assert_eq!(got, expected_pub, "T+1 mismatch for alias {alias}");
        }
    }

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
    assert_eq!(be, d(2025, Month::June, 17));
    assert!((balpha - 0.25205479452054796).abs() < 1e-12);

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
    let af = 0.03888888888888889;

    // 1. Term CompiledFloatingCoupon with Split cash/PIK.
    let term = CompiledFloatingCoupon::compile(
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
    let expected_mid = 972.2222222222222;
    assert!((mid_accr - expected_mid).abs() < 1e-9);
    assert_eq!(term.accrued_amount(&term_state, pay).expect("at pay"), 0.0);

    let settlement = term.settle(&term_state).expect("settle term");
    let expected_total = 1944.4444444444443;
    assert!((settlement.all_in_rate - 0.05).abs() < 1e-12);
    assert!((settlement.total_amount - expected_total).abs() < 1e-10);
    assert!((settlement.cash_amount - 1361.111111111111).abs() < 1e-10);
    assert!((settlement.pik_amount - 583.3333333333334).abs() < 1e-10);

    // 2. Overnight CompiledFloatingCoupon with Daily bounds.
    let ov_sched = OvernightObservationSchedule::compile(
        start,
        end,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        &WEEKENDS_ONLY,
    )
    .expect("compile overnight");
    let ov = CompiledFloatingCoupon::compile(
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
            application: OvernightIndexConstraintApplication::Daily,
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
    // Four overnight periods and a three-day weekend at the 3% daily floor.
    assert!((ov_mid_accr - 680.680568287664).abs() < 1e-7);
    ov.advance_overnight(&mut ov_state, end, |_| Ok(0.02))
        .expect("advance to end");
    let ov_settle = ov.settle(&ov_state).expect("settle overnight");
    // Two weeks on the same calendar at 2% raw and 3% bounded plus 50 bp.
    assert!((ov_settle.projected_index_rate - 0.020006747337021864).abs() < 1e-13);
    assert!((ov_settle.all_in_rate - 0.03501518297700655).abs() < 1e-13);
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

    // project_index_rate, project_overnight_rate, validate_projection_tenor.
    let base = d(2025, Month::January, 1);
    let fwd_flat = ForwardCurve::flat("USD-SOFR-3M", base, 0.045, DayCount::Act360).expect("fwd");
    validate_projection_tenor("USD-SOFR-3M", None, &fwd_flat).expect("metadata-free curve passes");

    let fwd_with_tenor = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([(0.0, 1.0), (1.0, 0.9559974818331)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("fwd with tenor");
    validate_projection_tenor("USD-SOFR-3M", None, &fwd_with_tenor).expect("matching tenor");

    let idx_r = project_index_rate(&fwd_flat, base, d(2025, Month::April, 1), 0.25).expect("idx");
    let flt_r = calculate_floating_rate(idx_r, &p_exc);
    let expected_simple = 0.04525407689444579;
    assert!((idx_r - expected_simple).abs() < 1e-12);
    assert!((flt_r - 0.08288111534166868).abs() < 1e-12);

    let ov_360 =
        project_overnight_rate(&fwd_flat, base, d(2025, Month::January, 2), 360.0).expect("ov 360");
    let ov_365 =
        project_overnight_rate(&fwd_flat, base, d(2025, Month::January, 2), 365.0).expect("ov 365");
    // Offline Decimal evaluation of the one-day 4.5% ACT/360 projection.
    // Allow for the loss of precision from the short accrual interval.
    assert!((ov_360 - 0.045_002_812_617_191_16).abs() < 1e-12);
    assert!((ov_365 - 0.045_627_851_681_318_82).abs() < 1e-12);
    assert!(ov_365 > ov_360);

    // Verify canonical presets.
    let sofr = sofr_rate(dec!(125));
    let sonia = FloatingRateSpec {
        index_id: "GBP-SONIA".into(),
        forward_curve_id: "GBP-SONIA".into(),
        spread_bp: dec!(75),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: OvernightIndexConstraintApplication::default(),
        reset_frequency: Tenor::annual(),
        index_tenor: None,
        reset_lag_days: 0,
        fixing_calendar_id: Some("gblo".into()),
        compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
        overnight_basis: Some(DayCount::Act365F),
        index_day_count: None,
    };
    let euribor = euribor_3m_rate(dec!(50));
    sofr.validate().expect("sofr valid");
    sonia.validate().expect("sonia valid");
    euribor.validate().expect("euribor valid");
    assert!(sofr.compounding.expect("sofr comp").is_overnight());
    assert!(sonia.compounding.expect("sonia comp").is_overnight());
    assert_eq!(euribor.compounding, None);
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
        .build(Some(&market), Some(old_date))
        .expect("build term schedule");

    let rolled = materialize_fixings(
        &market,
        [&s_ov, &s_term]
            .into_iter()
            .flat_map(|s| &s.get_meta().projected_fixings),
        old_date,
        new_date,
    )
    .expect("materialize");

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
    let s_term_rebuilt = b_term
        .build(Some(&rolled), Some(new_date))
        .expect("rebuild term");
    let dates = [d(2025, Month::April, 15), d(2025, Month::July, 15)];
    for schedule in [&s_ov, &s_term, &s_ov_rebuilt, &s_term_rebuilt] {
        assert_eq!(
            schedule.coupons().map(|c| c.get_date()).collect::<Vec<_>>(),
            dates
        );
    }
    // Independent 90- and 91-day ACT/360 settlements, using continuous
    // 4.5% SOFR and 4.8% three-month projection curves plus 100 bp.
    for (opening, rebuilt, amounts) in [
        (
            &s_ov,
            &s_ov_rebuilt,
            [13813.519223611447, 13967.71909250826],
        ),
        (
            &s_term,
            &s_term_rebuilt,
            [14572.288866077753, 14735.01861230231],
        ),
    ] {
        for schedule in [opening, rebuilt] {
            for (coupon, expected) in schedule.coupons().zip(amounts) {
                assert!(
                    (coupon.get_amount().amount() - expected).abs() < 1e-6,
                    "{coupon:?} vs {expected}"
                );
            }
        }
    }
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
    let mat_ctx = materialize_fixings(
        &market,
        &sched.get_meta().projected_fixings,
        old_date,
        new_date,
    )
    .expect("materialize_fixings");
    let mat_s = mat_ctx.get_series("FIXING:USD-SOFR").expect("mat series");
    assert_eq!(mat_s.get_value_exact(past_val_date).expect("past"), 0.041);
    assert_eq!(
        mat_s.get_value_exact(crossed_val_date).expect("crossed"),
        0.099
    );

    // project_fixings OVERWRITES unpublished 0.099 with 0.052 while RETAINING published 0.041!
    let proj_ctx = project_fixings(
        &market,
        &sched.get_meta().projected_fixings,
        old_date,
        new_date,
    )
    .expect("project_fixings");
    let proj_s = proj_ctx.get_series("FIXING:USD-SOFR").expect("proj series");
    assert_eq!(proj_s.get_value_exact(past_val_date).expect("past"), 0.041);
    assert_eq!(
        proj_s.get_value_exact(crossed_val_date).expect("crossed"),
        0.052
    );
}

#[test]
fn tier1_project_fixings_direct_slice_and_series_metadata_preservation() {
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

    let rolled =
        project_fixings(&market, &observations, old_date, new_date).expect("project_fixings");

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
    let pre_rolled = materialize_fixings(
        &pre_market,
        &sched.get_meta().projected_fixings,
        old_date,
        mon,
    )
    .expect("pre-release roll");
    assert!(!pre_rolled.get_fixing_published("USD-SOFR", mon));
    assert_input_not_found(pre_rolled.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");

    // Post-release: USD-SOFR published on old_date -> publication phase rolls to mon -> fri materialized!
    let post_market = MarketContext::new()
        .with_published_fixings(old_date, vec!["USD-SOFR".into()])
        .expect("with_published_fixings");
    let post_rolled = materialize_fixings(
        &post_market,
        &sched.get_meta().projected_fixings,
        old_date,
        mon,
    )
    .expect("post-release roll");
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
    let dual_rolled = materialize_fixings(
        &post_market,
        &dual_sched.get_meta().projected_fixings,
        old_date,
        mon,
    )
    .expect("dual phase roll");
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
        [&s1, &s2, &s3]
            .into_iter()
            .flat_map(|s| &s.get_meta().projected_fixings),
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
        [&s1, &s2, &s3]
            .into_iter()
            .flat_map(|s| &s.get_meta().projected_fixings),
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
    let mat_inter = materialize_fixings(
        &interleaved_market,
        &add_sched.get_meta().projected_fixings,
        roll_old,
        roll_new,
    )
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

    // project_fixings overwrites unpublished Jan 8 (0.099 -> 0.047) and preserves trailing Jan 14!
    let proj_inter = project_fixings(&interleaved_market, &additions, roll_old, roll_new)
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

    let expected_const = 385.7668258420176;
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
    let expected_boundary = 372.174427641074;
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
    let expected_step = 380.11275005127567;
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
    let rebuilt = b.build(None, None).expect("rebuilt");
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

    // SOFR value dates from the QuantLib 1.43 calendar, including 9 January.
    let fixings = vec![
        (d(2024, Month::December, 20), 0.044),
        (d(2024, Month::December, 23), 0.044),
        (d(2024, Month::December, 24), 0.044),
        (d(2024, Month::December, 26), 0.044),
        (d(2024, Month::December, 27), 0.044),
        (d(2024, Month::December, 30), 0.044),
        (d(2024, Month::December, 31), 0.044),
        (d(2025, Month::January, 2), 0.044),
        (d(2025, Month::January, 3), 0.044),
        (d(2025, Month::January, 6), 0.044),
        (d(2025, Month::January, 7), 0.044),
        (d(2025, Month::January, 8), 0.044),
        (d(2025, Month::January, 9), 0.044),
        (d(2025, Month::January, 10), 0.044),
        (d(2025, Month::January, 13), 0.044),
        (d(2025, Month::January, 14), 0.044),
        (d(2025, Month::January, 15), 0.044),
    ];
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
        rate: RateSpec::Floating(sofr_rate(dec!(200))),
        schedule: quarterly_act360(),
        periodic_fee_bp: dec!(50),
        constraints: SculptingConstraints::default(),
        as_of: Some(as_of),
    };

    let res = sculpt_debt(&req, Some(&market)).expect("overnight SOFR sculpt");
    res.schedule.validate().expect("sculpted schedule valid");
    assert_eq!(res.periods.len(), 4);
    // Offline Decimal service ledger, 4.4% published fixings, 4.2% flat
    // continuous forwards and 50 bp on each quarterly opening balance.
    assert!((res.sized_principal.amount() - 375.8701698699897).abs() < 1e-6);
    for (p, (rate, fee)) in res.periods.iter().zip([
        (0.06251246782378056, 0.4698377123374871),
        (0.06222374109385715, 0.36640955139881776),
        (0.06222620859968814, 0.2538674785535219),
        (0.06222623551749576, 0.13045115194916707),
    ]) {
        assert!((p.fees.amount() - fee).abs() < 1e-9);
        assert!(
            (p.effective_rate - rate).abs() < 1e-12,
            "rate on {}: {} vs {rate}",
            p.accrual_end,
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
    // ACT/365F OIS discounting, annual 30/360 debt service and USD 50 balloon.
    assert!((res.sized_principal.amount() - 320.0200727208656).abs() < 1e-6);
    assert!((res.dscr_uplift_factor - 1.5853104861451686).abs() < 1e-6);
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
    // USD 40 balloon, first year interest-only and 25 bp annual fees.
    let ledger = [
        (
            393.48341135762263,
            393.48341135762263,
            23.609004681457357,
            0.9837085283940565,
            0.0,
            0.0,
            24.592713209851414,
        ),
        (
            393.48341135762263,
            298.07612456747404,
            23.609004681457357,
            0.9837085283940565,
            0.0,
            95.40728679014859,
            120.0,
        ),
        (
            298.07612456747404,
            180.7058823529412,
            17.884567474048442,
            0.7451903114186851,
            0.0,
            117.37024221453287,
            136.0,
        ),
        (
            180.7058823529412,
            40.0,
            10.84235294117647,
            0.45176470588235296,
            0.0,
            140.7058823529412,
            152.0,
        ),
    ];
    assert_eq!(res.periods.len(), ledger.len());
    for (p, (open, close, cash, fees, pik, principal, total)) in res.periods.iter().zip(ledger) {
        for (actual, expected) in [
            (p.opening_balance, open),
            (p.closing_balance, close),
            (p.interest, cash),
            (p.fees, fees),
            (p.capitalized_interest, pik),
            (p.scheduled_principal, principal),
            (p.total_debt_service, total),
        ] {
            assert!((actual.amount() - expected).abs() < 1e-9);
        }
    }

    // Lagging settlement leaves contractual coverage and balances unchanged.
    let mut lagged_req = req;
    lagged_req.schedule.payment_lag_days = 2;
    let res_lag = sculpt_debt(&lagged_req, None).expect("lagged sculpt");
    let table_lag = res_lag.to_table().expect("lagged to_table");
    assert_sculpt_table_matches_periods(&table_lag, &res_lag.periods, "USD");
    assert_eq!(res_lag.periods.len(), ledger.len());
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
        assert_eq!(p.scheduled_principal, unlagged.scheduled_principal);
    }
    let lag_balloon = res_lag
        .periods
        .last()
        .expect("last")
        .closing_balance
        .amount_decimal();
    assert!((lag_balloon - dec!(40)).abs() < dec!(0.0001));
    assert_eq!(res_lag.sized_principal, res.sized_principal);
}
