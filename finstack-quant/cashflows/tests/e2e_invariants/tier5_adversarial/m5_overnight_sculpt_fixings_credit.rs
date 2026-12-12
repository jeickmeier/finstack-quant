//! Tier 5 adversarial regression tests for M5 Overnight Curve Cache & Leading Slices,
//! Debt Sculpting Fee and Coupon Attribution, Fixings Safe-Range &
//! Empty Windows, and Credit-Rate 4-Lane SIMD & `ScaledTimingU128` Spill/Subnormal/Ties,
//! closing Challenger 2 `GAP-4`, `GAP-5`, `GAP-6`, and `GAP-7`.

use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CouponType, DefaultModelSpec, FeeAccrualBasis, FeeBase,
    FeeSpec, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    Notional, OvernightIndexConstraintApplication, OvernightObservationSchedule,
    OvernightRateConstraints, PrepaymentModelSpec, PrincipalEventSpec, RateSpec, RecoveryModelSpec,
    RollRule, ScheduleParams, project_overnight_rate,
};
use finstack_quant_cashflows::fixings::{
    ProjectedFixing, materialize_fixings, project_fixing_observations,
};
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptedDebtResult, SculptingConstraints, SculptingRequest, TargetDscrSpec,
    sculpt_debt,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    assert_input_not_found, assert_sculpt_table_matches_periods, assert_validation_err_contains, d,
    exact_timing_cdf_oracle, exact_timing_mdr_oracle, usd, usd_i,
};

// ---------------------------------------------------------------------------
// GAP-4: OvernightCurveCache fallbacks & streaming has_leading == true
// ---------------------------------------------------------------------------

#[test]
fn tier5_m5_gap4_overnight_curve_cache_fallbacks_and_weekend_leading_slices() {
    let start = d(2025, Month::January, 15);
    let end = d(2025, Month::April, 15);
    let usny = calendar_by_id_strict("usny").expect("usny");

    let base_curve = ForwardCurve::flat(
        "USD-SOFR",
        d(2025, Month::January, 10),
        0.045,
        DayCount::Act360,
    )
    .expect("base");
    let conditioned = base_curve.condition(start).expect("conditioned curve");
    let bus252_curve = ForwardCurve::builder("USD-SOFR")
        .base_date(start)
        .day_count(DayCount::Bus252)
        .calendar_id("usny")
        .knots([(0.0, 1.0), (1.0, (-0.045_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("bus252 curve");

    let curves: [(&str, ForwardCurve, Date, StubKind); 7] = [
        (
            "30_360",
            ForwardCurve::flat("USD-SOFR", start, 0.045, DayCount::Thirty360).expect("30/360"),
            end,
            StubKind::None,
        ),
        (
            "30e_360",
            ForwardCurve::flat("USD-SOFR", start, 0.045, DayCount::ThirtyE360).expect("30E/360"),
            end,
            StubKind::None,
        ),
        ("bus_252", bus252_curve, end, StubKind::None),
        (
            "act_act",
            ForwardCurve::flat("USD-SOFR", start, 0.045, DayCount::ActAct).expect("act/act"),
            end,
            StubKind::None,
        ),
        (
            "flat_zero",
            ForwardCurve::flat("USD-SOFR", start, 0.0, DayCount::Act360).expect("flat 0"),
            end,
            StubKind::None,
        ),
        // 95.0 continuous rate over 14-day period (Jan 15..29): over MLK 3-day weekend
        // (Jan 17..21 = 4 days), p1/p2 = exp(95 * 4 / 360) ~ 2.87 > 2.0 (hits line 1027 fallback!),
        // while the 14-day compounded coupon stays well within Decimal::MAX.
        (
            "extreme_q_gt_2",
            ForwardCurve::flat("USD-SOFR", start, 95.0, DayCount::Act360).expect("extreme rate"),
            d(2025, Month::January, 29),
            StubKind::ShortFront,
        ),
        ("conditioned", conditioned, end, StubKind::None),
    ];

    for (label, curve, period_end, stub) in curves {
        let obs_sched = OvernightObservationSchedule::compile(
            start,
            period_end,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            usny,
        )
        .expect("compile obs sched");
        let mut oracle_acc = obs_sched
            .accumulator(360.0, OvernightRateConstraints::default())
            .unwrap_or_else(|err| panic!("oracle accumulator {label} failed: {err}"));
        let oracle = obs_sched
            .advance(&mut oracle_acc, period_end, |slice| {
                project_overnight_rate(&curve, slice.observation_date, slice.observation_end, 360.0)
            })
            .unwrap_or_else(|err| panic!("oracle replay {label} failed: {err}"));

        let market = MarketContext::new().insert(curve).expect("insert curve");
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(1_000), start, period_end)
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: CurveId::new("USD-SOFR"),
                    spread_bp: Decimal::ZERO,
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    index_cap_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                    reset_frequency: Tenor::quarterly(),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("usny".into()),
                    index_tenor: None,
                    compounding: Some(FloatingLegCompounding::CompoundedInArrears {
                        lookback_days: 0,
                    }),
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: ScheduleParams {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::Unadjusted,
                    calendar_id: "usny".into(),
                    stub,
                    end_of_month: false,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                    roll_rule: RollRule::None,
                },
            });
        let sched = b
            .build_as_of(&market, start)
            .unwrap_or_else(|err| panic!("build {label} failed: {err}"));
        let coupon = sched.coupons().next().expect("coupon");
        let got_rate = coupon.get_rate().expect("rate");
        assert!(
            (got_rate - oracle.constrained_rate).abs() < 1e-11
                || (got_rate - oracle.constrained_rate).abs()
                    <= 1e-12 * oracle.constrained_rate.abs(),
            "{label}: got_rate={got_rate} vs oracle={}",
            oracle.constrained_rate
        );
    }

    // 2. Streaming `has_leading == true` (Saturday 2025-03-01 .. Sunday 2025-03-23) across all
    //    4 compounding methods: compare single-segment build vs 2-segment build vs independent replay.
    let sat_start = d(2025, Month::March, 1);
    let sun_end = d(2025, Month::March, 23);
    let mid_draw = d(2025, Month::March, 12);
    let curve_base = d(2025, Month::February, 15);
    let sloping = ForwardCurve::builder("USD-SOFR")
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.05, (-0.0022_f64).exp()),
            (0.15, (-0.0075_f64).exp()),
            (0.50, (-0.0260_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("sloping sofr");
    let market_lead = MarketContext::new()
        .insert(sloping.clone())
        .expect("insert");

    for method in [
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        FloatingLegCompounding::SimpleAverage,
    ] {
        let mk_spec = || FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR".into(),
                forward_curve_id: CurveId::new("USD-SOFR"),
                spread_bp: dec!(50),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                index_cap_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                reset_frequency: Tenor::monthly(),
                reset_lag_days: 0,
                fixing_calendar_id: Some("usny".into()),
                index_tenor: None,
                compounding: Some(method),
                overnight_basis: Some(DayCount::Act360),
                index_day_count: None,
            },
            coupon_type: CouponType::Cash,
            schedule: ScheduleParams {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "usny".into(),
                stub: StubKind::ShortFront,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        };

        let mut b1 = CashFlowSchedule::builder();
        let _ = b1
            .principal(usd_i(100_000), sat_start, sun_end)
            .floating_cf(mk_spec());
        let s1 = b1
            .build_as_of(&market_lead, curve_base)
            .unwrap_or_else(|err| panic!("single-seg leading {method:?} failed: {err}"));

        let mut b2 = CashFlowSchedule::builder();
        let _ = b2
            .principal(usd_i(100_000), sat_start, sun_end)
            .add_principal_event(PrincipalEventSpec::new(
                mid_draw,
                mid_draw,
                usd_i(50_000),
                CFKind::Notional,
            ))
            .floating_cf(mk_spec());
        let s2 = b2
            .build_as_of(&market_lead, curve_base)
            .unwrap_or_else(|err| panic!("two-seg leading {method:?} failed: {err}"));

        let lead_sched = OvernightObservationSchedule::compile(sat_start, sun_end, method, usny)
            .expect("compile leading");
        let mut lead_acc = lead_sched
            .accumulator(360.0, OvernightRateConstraints::default())
            .expect("acc leading");
        let replay = lead_sched
            .advance(&mut lead_acc, sun_end, |slice| {
                project_overnight_rate(
                    &sloping,
                    slice.observation_date,
                    slice.observation_end,
                    360.0,
                )
            })
            .expect("replay leading");

        let c1 = s1.coupons().next().expect("c1");
        let segs2: Vec<_> = s2.coupons().collect();
        assert_eq!(segs2.len(), 2, "two-seg build must emit 2 coupon segments");

        let p1 = c1
            .get_accrual()
            .as_ref()
            .expect("acc")
            .get_projected_index_rate()
            .expect("proj");
        assert!(
            (p1 - replay.projected_rate).abs() < 1e-13,
            "single-seg leading {method:?}: p1={p1} vs replay={}",
            replay.projected_rate
        );
        assert!(
            (c1.get_rate().expect("r1") - (replay.constrained_rate + 0.005)).abs() < 1e-13,
            "single-seg all-in rate mismatch for {method:?}"
        );
        // Multi-segment overnight advances incrementally on the parent observation schedule
        // `[sat_start, sun_end)`: verify exact incremental `advance()` parity on BOTH segments
        // AND exact accrual-weighted conservation `seg0_p * yf0 + seg1_p * yf1 == p1 * full_yf`!
        let parent_sched = OvernightObservationSchedule::compile(sat_start, sun_end, method, usny)
            .expect("compile parent leading");
        let full_w: f64 = parent_sched
            .observations()
            .iter()
            .map(|s| f64::from(s.weight_days))
            .sum();
        let full_yf = (sun_end - sat_start).whole_days() as f64 / 360.0;
        let mut inc_acc = parent_sched
            .accumulator(360.0, OvernightRateConstraints::default())
            .expect("inc acc");
        let r_mid = parent_sched
            .advance(&mut inc_acc, mid_draw, |slice| {
                project_overnight_rate(
                    &sloping,
                    slice.observation_date,
                    slice.observation_end,
                    360.0,
                )
            })
            .expect("advance mid");
        let r_end = parent_sched
            .advance(&mut inc_acc, sun_end, |slice| {
                project_overnight_rate(
                    &sloping,
                    slice.observation_date,
                    slice.observation_end,
                    360.0,
                )
            })
            .expect("advance end");

        let p_mid = r_mid.projected_rate * full_yf * (f64::from(r_mid.weight_days) / full_w);
        let p_end = r_end.projected_rate * full_yf * (f64::from(r_end.weight_days) / full_w);
        let yf0 = segs2[0].get_accrual_factor();
        let yf1 = segs2[1].get_accrual_factor();
        let exp_seg_p = [p_mid / yf0, (p_end - p_mid) / yf1];

        let mut weighted_sum = 0.0;
        for (i, seg) in segs2.iter().enumerate() {
            let p2 = seg
                .get_accrual()
                .as_ref()
                .expect("acc")
                .get_projected_index_rate()
                .expect("proj");
            assert!(
                (p2 - exp_seg_p[i]).abs() < 1e-13,
                "two-seg[{i}] ({method:?}): p2={p2} vs incremental oracle={}",
                exp_seg_p[i]
            );
            weighted_sum += p2 * seg.get_accrual_factor();
        }
        assert!(
            (weighted_sum - p1 * c1.get_accrual_factor()).abs() < 1e-13,
            "two-seg weighted overnight projected rate must conserve single-seg total ({method:?})"
        );
    }
}

// ---------------------------------------------------------------------------
// GAP-5: sculpt_debt non-aligned fee schedules, tied pay dates,
//        and SculptedDebtResult::to_table prev_closing cache-miss
// ---------------------------------------------------------------------------

#[test]
fn tier5_m5_gap5_sculpt_fee_attribution_tied_pay_dates_and_table_cache_miss() {
    fn verify_sculpt_rebuild(
        req: &SculptingRequest,
        market: Option<&MarketContext>,
        label: &str,
    ) -> SculptedDebtResult {
        let res = sculpt_debt(req, market)
            .unwrap_or_else(|err| panic!("sculpt_debt ({label}) failed: {err}"));
        res.schedule.validate().expect("sculpt schedule validates");

        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(res.sized_principal, req.issue_date, req.maturity)
            .amortization(res.amortization.clone());
        match &req.rate {
            RateSpec::Fixed { rate } => {
                let _ = b.fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: Decimal::try_from(*rate).expect("rate dec"),
                    schedule: req.schedule.clone(),
                });
            }
            RateSpec::Floating(spec) => {
                let _ = b.floating_cf(FloatingCouponSpec {
                    rate_spec: spec.clone(),
                    coupon_type: CouponType::Cash,
                    schedule: req.schedule.clone(),
                });
            }
        }
        if !req.periodic_fee_bp.is_zero() {
            let _ = b.fee(FeeSpec::PeriodicBp {
                base: FeeBase::Drawn,
                bp: req.periodic_fee_bp,
                frequency: req.schedule.frequency,
                day_count: req.schedule.day_count,
                business_day_convention: req.schedule.business_day_convention,
                calendar_id: req.schedule.calendar_id.to_string(),
                stub: req.schedule.stub,
                accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
            });
        }
        let rebuilt = match (market, req.as_of) {
            (Some(mkt), Some(as_of)) => b.build_as_of(mkt, as_of),
            _ => b.build(market),
        }
        .unwrap_or_else(|err| panic!("rebuild ({label}) failed: {err}"));

        assert_eq!(
            serde_json::to_string(res.schedule.get_flows()).expect("res json"),
            serde_json::to_string(rebuilt.get_flows()).expect("rebuilt json"),
            "sculpted schedule must match direct builder flow-for-flow ({label})"
        );
        assert!(
            res.sized_principal.amount() > 0.0,
            "{label}: sized_principal must be positive"
        );
        assert_eq!(
            res.periods.last().expect("last").closing_balance,
            usd_i(0),
            "{label}: final balance must reach 0"
        );
        // Reconcile each category independently of which dates are shared.
        let mut reported = [Decimal::ZERO; 3];
        for p in &res.periods {
            let dscr = p.actual_dscr.expect("positive service");
            let expected_dscr = p.cfads.amount() / p.total_debt_service.amount();
            assert!((dscr - expected_dscr).abs() < 1e-12, "{label}");
            if req
                .constraints
                .grace_end
                .is_some_and(|end| end >= p.accrual_end)
            {
                assert!(dscr >= p.target_dscr, "{label}");
            } else {
                assert!((dscr - p.target_dscr).abs() < 1e-9, "{label}");
            }
            reported[0] += p.interest.amount_decimal();
            reported[1] += p.fees.amount_decimal();
            reported[2] += p.scheduled_principal.amount_decimal();
            // The ACT/360 fixtures keep a constant drawn balance within each
            // coupon, even when a contractual fee boundary falls inside it.
            let days = (p.accrual_end - p.accrual_start).whole_days() as f64;
            let exposure = p.opening_balance.amount() * days / 360.0;
            let fee_rate = req.periodic_fee_bp.as_f64() / 10_000.0;
            assert!(
                (p.fees.amount() - exposure * fee_rate).abs() < 1e-9,
                "{label}"
            );
            if let RateSpec::Fixed { rate } = &req.rate {
                assert!(
                    (p.interest.amount() - exposure * rate).abs() < 1e-9,
                    "{label}"
                );
            }
            let on_econ_date_amort: Decimal = res
                .schedule
                .get_flows()
                .iter()
                .filter(|f| {
                    f.get_kind() == CFKind::Amortization
                        && f.get_balance_date().unwrap_or_else(|| f.get_date()) == p.accrual_end
                })
                .map(|f| f.get_amount().amount_decimal())
                .sum();
            assert_eq!(
                p.scheduled_principal.amount_decimal(),
                on_econ_date_amort,
                "{label}: diagnostic scheduled_principal on {} must match amortization",
                p.accrual_end
            );
            assert_eq!(
                p.total_debt_service.amount_decimal(),
                p.interest.amount_decimal()
                    + p.fees.amount_decimal()
                    + p.scheduled_principal.amount_decimal(),
                "{label}: total_debt_service conservation"
            );
        }
        let mut emitted = [Decimal::ZERO; 3];
        for f in rebuilt.get_flows() {
            let amount = f.get_amount().amount_decimal();
            match f.get_kind() {
                CFKind::Fee => emitted[1] += amount,
                CFKind::Amortization => emitted[2] += amount,
                kind if kind.is_coupon() => emitted[0] += amount,
                _ => {}
            }
        }
        assert_eq!(
            reported, emitted,
            "{label}: reconcile coupons, fees, principal"
        );
        res
    }

    // 1a. end_of_month: true
    let req_eom = SculptingRequest {
        issue_date: d(2025, Month::January, 31),
        maturity: d(2026, Month::January, 31),
        currency: Currency::USD,
        cfads: vec![
            (d(2025, Month::April, 30), usd_i(40_000)),
            (d(2025, Month::July, 31), usd_i(40_000)),
            (d(2025, Month::October, 31), usd_i(40_000)),
            (d(2026, Month::January, 31), usd_i(40_000)),
        ],
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: true,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let _ = verify_sculpt_rebuild(&req_eom, None, "eom_fee");

    // 1b. payment_lag_days: 2
    let req_lag = SculptingRequest {
        issue_date: d(2025, Month::January, 15),
        maturity: d(2026, Month::January, 15),
        currency: Currency::USD,
        cfads: vec![
            (d(2025, Month::April, 15), usd_i(40_000)),
            (d(2025, Month::July, 15), usd_i(40_000)),
            (d(2025, Month::October, 15), usd_i(40_000)),
            (d(2026, Month::January, 15), usd_i(40_000)),
        ],
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 2,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let lagged = verify_sculpt_rebuild(&req_lag, None, "lag_fee");
    let fees: Decimal = lagged.periods.iter().map(|p| p.fees.amount_decimal()).sum();
    assert_eq!(fees.round_dp(2), dec!(273.96));
    assert_eq!(
        lagged.periods[0].fees.amount_decimal().round_dp(2),
        dec!(107.65)
    );
    let fee_dates: Vec<_> = lagged
        .schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Fee)
        .map(|f| f.get_date())
        .collect();
    assert_eq!(
        fee_dates,
        req_lag
            .cfads
            .iter()
            .map(|(date, _)| *date)
            .collect::<Vec<_>>()
    );

    // 1c. adjust_accrual_dates: true on weekday maturity
    let req_adj = SculptingRequest {
        issue_date: d(2025, Month::January, 30),
        maturity: d(2026, Month::January, 30),
        currency: Currency::USD,
        cfads: vec![
            (d(2025, Month::April, 30), usd_i(40_000)),
            (d(2025, Month::July, 30), usd_i(40_000)),
            (d(2025, Month::October, 30), usd_i(40_000)),
            (d(2026, Month::January, 30), usd_i(40_000)),
        ],
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: true,
            roll_rule: RollRule::None,
        },
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let _ = verify_sculpt_rebuild(&req_adj, None, "adj_accrual_fee");

    // 1d & 1e. RollRule::Imm fixed & RollRule::Imm floating (USD-SOFR-3M)
    let imm_schedule = ScheduleParams {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "usny".into(),
        stub: StubKind::ShortBack,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::Imm,
    };
    let imm_cfads = vec![
        (d(2025, Month::June, 18), usd_i(50_000)),
        (d(2025, Month::September, 17), usd_i(50_000)),
        (d(2025, Month::December, 17), usd_i(50_000)),
        (d(2026, Month::March, 18), usd_i(50_000)),
    ];
    let req_imm_fix = SculptingRequest {
        issue_date: d(2025, Month::March, 19),
        maturity: d(2026, Month::March, 18),
        currency: Currency::USD,
        cfads: imm_cfads.clone(),
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed { rate: 0.055 },
        schedule: imm_schedule.clone(),
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let _ = verify_sculpt_rebuild(&req_imm_fix, None, "imm_fixed_fee");

    // With no June repayment the same fee row earns on both sides of
    // the June IMM boundary. Coverage must allocate the extra day to Q3.
    let mut imm_grace = req_imm_fix;
    let june = imm_cfads[0].0;
    imm_grace.constraints.grace_end = Some(june);
    let grace = verify_sculpt_rebuild(&imm_grace, None, "imm_fee_spans_coupons");
    assert!(grace.schedule.get_flows().iter().any(|f| {
        f.get_kind() == CFKind::Fee
            && f.get_accrual()
                .as_ref()
                .is_some_and(|a| a.get_start() < june && june < a.get_end())
    }));

    let fwd_3m = ForwardCurve::flat(
        "USD-SOFR-3M",
        d(2025, Month::March, 10),
        0.045,
        DayCount::Act360,
    )
    .expect("fwd 3m");
    let mkt_imm = MarketContext::new().insert(fwd_3m).expect("insert 3m");
    let req_imm_flt = SculptingRequest {
        issue_date: d(2025, Month::March, 19),
        maturity: d(2026, Month::March, 18),
        currency: Currency::USD,
        cfads: imm_cfads,
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            spread_bp: dec!(125),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::quarterly(),
            reset_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            index_tenor: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        }),
        schedule: imm_schedule,
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: Some(d(2025, Month::March, 10)),
    };
    let _ = verify_sculpt_rebuild(&req_imm_flt, Some(&mkt_imm), "imm_float_fee");

    // 2. The regular period and the short stub settle on the same Friday.
    let req_tied = SculptingRequest {
        issue_date: d(2025, Month::January, 4),
        maturity: d(2025, Month::April, 5),
        currency: Currency::USD,
        cfads: vec![
            (d(2025, Month::April, 4), usd_i(80_000)),
            (d(2025, Month::April, 5), usd_i(20_000)),
        ],
        cfads_alignment: CfadsAlignment::AggregateByPeriod,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Preceding,
            calendar_id: "weekends_only".into(),
            stub: StubKind::ShortBack,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
        periodic_fee_bp: dec!(25),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let res_tied = verify_sculpt_rebuild(&req_tied, None, "tied_pay_dates");
    assert_eq!(res_tied.periods.len(), 2);
    assert_eq!(
        res_tied.periods[0].payment_date, res_tied.periods[1].payment_date,
        "both periods must share tied payment date 2025-04-04"
    );

    // 3. `SculptedDebtResult::to_table` cache-miss path.
    let req_grace = SculptingRequest {
        issue_date: d(2025, Month::January, 15),
        maturity: d(2026, Month::January, 15),
        currency: Currency::USD,
        cfads: vec![
            (d(2025, Month::April, 15), usd_i(40_000)),
            (d(2025, Month::July, 15), usd_i(40_000)),
            (d(2025, Month::October, 15), usd_i(40_000)),
            (d(2026, Month::January, 15), usd_i(40_000)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints {
            grace_end: Some(d(2025, Month::July, 15)),
            ..Default::default()
        },
        as_of: None,
    };
    let mut res_grace = sculpt_debt(&req_grace, None).expect("grace sculpt");
    assert_eq!(
        res_grace.periods[0].opening_balance,
        res_grace.periods[0].closing_balance
    );
    assert_eq!(
        res_grace.periods[0].total_debt_service,
        res_grace.periods[0].interest
    );
    res_grace.periods[2].opening_balance = usd(123_456.78);
    let table = res_grace.to_table().expect("sculpt to_table");
    assert_sculpt_table_matches_periods(&table, &res_grace.periods, "USD");
}

// ---------------------------------------------------------------------------
// GAP-6: fixings.rs safe_value_range fallback, PublicationWindow::Empty,
//        pre-marked new_date release, and SkippedExisting duplicate-NaN
// ---------------------------------------------------------------------------

#[test]
fn tier5_m5_gap6_fixings_safe_range_empty_windows_premarked_new_date_and_skipped_dup_nan() {
    let old_dt = d(2025, Month::January, 6);
    let new_dt = d(2025, Month::January, 10);
    let base_mkt = MarketContext::new();

    let pf = |date: Date| ProjectedFixing {
        series_id: "FIXING:USD-SOFR".into(),
        date,
        value: Some(0.04),
    };

    // 1. Out-of-`safe_value_range` fallback (`in_fast_range == false -> is_crossed_exact`) on USD-SOFR:
    //    `sofr` calendar supported_periods starts on 2018-04-02 (no upper bound), so
    //    `safe_value_range = (2018-04-02, 2149-12-01)`.
    let sofr_cal = calendar_by_id_strict("sofr").expect("sofr");
    let (sofr_from, _sofr_through) = sofr_cal.supported_periods()[0];
    let safe_lo = sofr_from.expect("sofr start 2018-04-02");
    assert_eq!(safe_lo, d(2018, Month::April, 2));

    // Strictly before `safe_lo` -> `in_fast_range == false -> is_crossed_exact` -> calendar error!
    assert_validation_err_contains(
        project_fixing_observations(&base_mkt, &[pf(d(2018, Month::March, 20))], old_dt, new_dt),
        "does not support",
    );
    // Exact `safe_lo` (in fast range), plus `2149-12-15` & `2150-01-05` (> safe_hi = 2149-12-01,
    // forcing `in_fast_range == false -> is_crossed_exact`) -> all Ok (uncrossed)!
    for valid_boundary in [
        safe_lo,
        d(2149, Month::December, 15),
        d(2150, Month::January, 5),
    ] {
        let out = project_fixing_observations(&base_mkt, &[pf(valid_boundary)], old_dt, new_dt)
            .unwrap_or_else(|err| panic!("boundary {valid_boundary} should succeed: {err}"));
        assert_input_not_found(out.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");
    }
    // `Date::MAX` (> safe_hi, `add_business_days(1)` overflows) -> `is_crossed_exact` error!
    match project_fixing_observations(&base_mkt, &[pf(Date::MAX)], old_dt, new_dt) {
        Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::InvalidDateRange,
        )) => {}
        Err(finstack_quant_core::Error::Validation(msg))
            if msg.to_lowercase().contains("support")
                || msg.to_lowercase().contains("range")
                || msg.to_lowercase().contains("overflow") => {}
        other => panic!("expected calendar/date-range error on Date::MAX, got: {other:?}"),
    }

    // 2a. `PublicationWindow::Empty` via `b_first > b_last`:
    let mkt_fri_pub = MarketContext::new()
        .with_published_fixings(d(2025, Month::January, 3), vec!["USD-SOFR".into()])
        .expect("fri pub");
    let window_span: Vec<ProjectedFixing> = (0..=8_i64)
        .map(|off| pf(d(2024, Month::December, 30) + Duration::days(off)))
        .collect();
    let out_wknd = project_fixing_observations(
        &mkt_fri_pub,
        &window_span,
        d(2025, Month::January, 3),
        d(2025, Month::January, 5),
    )
    .expect("weekend empty window succeeds");
    assert_input_not_found(out_wknd.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");

    // 2b. `PublicationWindow::Empty` across unpublished Sat -> Sun weekend (`b_first > b_last`)
    //     and equal-date identity roll (`old_date == new_date` early return).
    let out_sat_sun = project_fixing_observations(
        &base_mkt,
        &window_span,
        d(2025, Month::January, 4),
        d(2025, Month::January, 5),
    )
    .expect("unpublished Sat->Sun empty window succeeds");
    assert_input_not_found(out_sat_sun.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");

    let out_same_day = project_fixing_observations(
        &base_mkt,
        &window_span,
        d(2025, Month::January, 6),
        d(2025, Month::January, 6),
    )
    .expect("equal-date identity roll succeeds");
    assert_input_not_found(
        out_same_day.get_series("FIXING:USD-SOFR"),
        "FIXING:USD-SOFR",
    );
    // Note: `pub_min > pub_max` inside private `compute_publication_window` is mathematically
    // unreachable via `project_fixing_observations` because `new_date > old_date` and
    // `roll_fixing_publications` guarantees `published_old => published_new`.

    // 2c. Pre-marked `new_date` published (`published_old == false && published_new == true`)
    //     with rich metadata preservation across head, middle, overwrite, and tail merges!
    let existing_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![
            (d(2025, Month::January, 6), 0.040),
            (d(2025, Month::January, 8), 0.041),
        ],
        Some(Currency::USD),
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Flat,
    )
    .expect("existing series");
    let mkt_premarked = MarketContext::new()
        .insert_series(existing_series)
        .with_published_fixings(new_dt, vec!["USD-SOFR".into()])
        .expect("premark new_date published");
    let rolled = project_fixing_observations(
        &mkt_premarked,
        &[
            ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 3),
                value: Some(0.039),
            },
            ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 6),
                value: Some(0.0405),
            },
            ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 7),
                value: Some(0.0415),
            },
            ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 8),
                value: Some(0.0425),
            },
            ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 9),
                value: Some(0.0435),
            },
        ],
        old_dt,
        new_dt,
    )
    .expect("premarked new_date roll succeeds");
    let merged_series = rolled.get_series("FIXING:USD-SOFR").expect("series");
    assert_eq!(merged_series.currency(), Some(Currency::USD));
    assert_eq!(merged_series.interpolation(), SeriesInterpolation::Linear);
    assert_eq!(merged_series.extrapolation(), SeriesExtrapolation::Flat);
    assert_eq!(
        merged_series.observations(),
        &[
            (d(2025, Month::January, 3), 0.039),
            (d(2025, Month::January, 6), 0.0405),
            (d(2025, Month::January, 7), 0.0415),
            (d(2025, Month::January, 8), 0.0425),
            (d(2025, Month::January, 9), 0.0435),
        ]
    );

    // 3. `CrossedSlot::SkippedExisting` fast skip on subsequent conflicting & NaN entries
    //    under `materialize_fixings`.
    let mkt_existing = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(d(2025, Month::January, 7), 0.041)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("existing"),
    );
    let sched_dup_nan = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: vec![
                ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: d(2025, Month::January, 7),
                    value: Some(0.05),
                },
                ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: d(2025, Month::January, 7),
                    value: Some(f64::NAN),
                },
                ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: d(2025, Month::January, 8),
                    value: Some(0.042),
                },
            ],
            ..Default::default()
        },
    )
    .expect("sched with dup nan");
    let mat_res = materialize_fixings(&mkt_existing, [&sched_dup_nan], old_dt, new_dt)
        .expect("SkippedExisting must skip conflicting & NaN duplicates on existing date");
    let mat_series = mat_res.get_series("FIXING:USD-SOFR").expect("mat series");
    assert_eq!(
        mat_series
            .get_value_exact(d(2025, Month::January, 7))
            .expect("jan7"),
        0.041
    );
    assert_eq!(
        mat_series
            .get_value_exact(d(2025, Month::January, 8))
            .expect("jan8"),
        0.042
    );
}

// ---------------------------------------------------------------------------
// GAP-7: 4-lane SIMD validation (len 4..=9) & ScaledTimingU128 spill,
//        representable subnormals, shift_l spill, and half-ULP ties-to-even
// ---------------------------------------------------------------------------

#[test]
fn tier5_m5_gap7_credit_simd_4lane_validation_and_timing_spill_subnormal_ties() {
    let bad_vals = [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    for len in 4..=9_usize {
        for bad_idx in 0..len {
            for &bad_val in &bad_vals {
                let mut v = vec![0.25_f64; len];
                v[bad_idx] = bad_val;

                let d_vec = DefaultModelSpec::vector(v.clone());
                assert_validation_err_contains(d_vec.validate(), "monthly_cdr");
                assert_validation_err_contains(d_vec.mdr(1), "monthly_cdr");

                let p_vec = PrepaymentModelSpec::vector(v.clone());
                assert_validation_err_contains(p_vec.validate(), "monthly_cpr");
                match p_vec.smm(bad_idx as u32 + 1) {
                    Err(finstack_quant_core::Error::Validation(msg)) => {
                        let lower = msg.to_lowercase();
                        assert!(
                            lower.contains("monthly_cpr") || lower.contains("annual"),
                            "unexpected PrepaymentModelSpec::smm error: {msg}"
                        );
                    }
                    other => panic!(
                        "expected Validation error for PrepaymentModelSpec::smm, got: {other:?}"
                    ),
                }

                let r_vec = RecoveryModelSpec::with_lag(0.4, 6).with_severity_vector(v);
                assert_validation_err_contains(r_vec.validate(), "severity_vector");
                assert_validation_err_contains(r_vec.recovery_rate(1), "severity_vector");

                // CumulativeLoss requires finite, non-negative, non-decreasing losses
                // (values > 1.0 are valid at the last index if non-decreasing; test negative/non-finite
                // at every index, plus decreasing steps below).
                if bad_val != 1.01 {
                    let mut cl: Vec<f64> = (0..len).map(|i| (i as f64 + 1.0) * 0.05).collect();
                    cl[bad_idx] = bad_val;
                    let cl_spec = DefaultModelSpec::cumulative_loss(cl, 0.5);
                    assert_validation_err_contains(cl_spec.validate(), "cumulative_net_loss_pct");
                    assert_validation_err_contains(cl_spec.mdr(1), "cumulative_net_loss_pct");
                    assert_validation_err_contains(
                        cl_spec.cumulative_default_fraction(1),
                        "cumulative_net_loss_pct",
                    );
                }
            }

            if bad_idx >= 1 {
                let mut dec_cl: Vec<f64> = (0..len).map(|i| (i as f64 + 1.0) * 0.08).collect();
                dec_cl[bad_idx] = dec_cl[bad_idx - 1] - 0.01;
                let dec_spec = DefaultModelSpec::cumulative_loss(dec_cl, 0.5);
                assert_validation_err_contains(dec_spec.validate(), "non-decreasing");
                assert_validation_err_contains(dec_spec.mdr(1), "non-decreasing");
            }
        }
    }

    // 2. Full-slice validation error precedence AFTER a `u128` spill in `validate_and_accumulate_timing`.
    for bad_weights in [
        vec![1e40, 1.0, -1.0],
        vec![1.0, 1e40, f64::NAN],
        vec![1e40, 1.0, f64::INFINITY],
        vec![f64::MAX, f64::MAX, f64::MAX, -0.001],
    ] {
        let spec = DefaultModelSpec::timing(0.5, bad_weights);
        assert_validation_err_contains(spec.validate(), "nonnegative");
        assert_validation_err_contains(spec.cumulative_default_fraction(0), "nonnegative");
        assert_validation_err_contains(spec.cumulative_default_fraction(1), "nonnegative");
        assert_validation_err_contains(spec.cumulative_default_fraction(13), "nonnegative");
        assert_validation_err_contains(spec.mdr(1), "nonnegative");
        assert_validation_err_contains(spec.mdr(13), "nonnegative");
    }

    // 3a. Representable subnormal from `bigint_ratio_pow2_to_f64`:
    let sub_lt = f64::from_bits(24);
    let sub_spec = DefaultModelSpec::timing(sub_lt, vec![1.0]);
    let sub_cdf = sub_spec
        .cumulative_default_fraction(1)
        .expect("subnormal cdf Ok")
        .expect("Some");
    assert_eq!(
        sub_cdf.to_bits(),
        f64::from_bits(2).to_bits(),
        "representable subnormal CDF must equal exact 2 * 2^-1074"
    );
    assert_eq!(
        sub_cdf.to_bits(),
        exact_timing_cdf_oracle(sub_lt, &[1.0], 1).to_bits()
    );

    // 3b. `eval_timing_mdr` `shift_l > total12.leading_zeros()` spill (`lifetime = 2^-130`):
    let tiny_lt = 2.0_f64.powi(-130);
    let tiny_spec = DefaultModelSpec::timing(tiny_lt, vec![1.0, 1.0]);
    let tiny_mdr = tiny_spec.mdr(1).expect("2^-130 mdr Ok");
    assert_eq!(
        tiny_mdr.to_bits(),
        exact_timing_mdr_oracle(tiny_lt, &[1.0, 1.0], 1, None).to_bits(),
        "shift_l spill mdr must match exact BigRational oracle bit-for-bit"
    );

    // 3c. Half-ULP ties-to-even & rounding carry (`rounded_sig == 1 << 53`).
    let tie_cases = [
        (1.0 - 2.0_f64.powi(-53), vec![1.0, 2.0_f64.powi(-54)]),
        (
            0.5,
            vec![((1_u64 << 52) + 1) as f64, ((1_u64 << 52) - 1) as f64],
        ),
        (0.5, vec![1.0, 1e40, 1e-40]),
        (0.5, vec![1e40, 1.0, 1e-40]),
    ];
    for (lt, weights) in &tie_cases {
        let spec = DefaultModelSpec::timing(*lt, weights.clone());
        for month in [1_u32, 6, 12, 13, 18, 24] {
            let got_cdf = spec
                .cumulative_default_fraction(month)
                .expect("cdf")
                .expect("some");
            let exp_cdf = exact_timing_cdf_oracle(*lt, weights, month);
            assert_eq!(
                got_cdf.to_bits(),
                exp_cdf.to_bits(),
                "CDF bit mismatch for lt={lt}, weights={weights:?}, month={month}"
            );
            let got_mdr = spec.mdr(month).expect("mdr");
            let exp_mdr = exact_timing_mdr_oracle(*lt, weights, month, None);
            assert_eq!(
                got_mdr.to_bits(),
                exp_mdr.to_bits(),
                "MDR bit mismatch for lt={lt}, weights={weights:?}, month={month}"
            );
        }
    }

    // 3d. `mdr_with_survival` `ratio_pow2_gt_one` extremes (`exp2 > 0` and `exp2 < 0`):
    let high_spec = DefaultModelSpec::timing(0.5, vec![1.0, 1.0]);
    assert_validation_err_contains(
        high_spec.mdr_with_survival(1, 2.0_f64.powi(-200)),
        "exceeds",
    );
    let low_lt = 2.0_f64.powi(-200);
    let low_surv = 2.0_f64.powi(-190);
    let low_spec = DefaultModelSpec::timing(low_lt, vec![1.0, 1.0]);
    let got_low = low_spec
        .mdr_with_survival(1, low_surv)
        .expect("low_lt / low_surv Ok");
    assert_eq!(
        got_low.to_bits(),
        exact_timing_mdr_oracle(low_lt, &[1.0, 1.0], 1, Some(low_surv)).to_bits(),
        "mdr_with_survival extreme negative exponent must match exact oracle bit-for-bit"
    );
}
