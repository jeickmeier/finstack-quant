//! Tier 5 adversarial regression tests for M5 Overnight Coupon & Leading Slices,
//! Debt Sculpting Fee and Coupon Attribution, Fixings Safe-Range &
//! Empty Windows, and Credit-Rate 4-Lane SIMD & `ScaledTimingU128` Spill/Subnormal/Ties,
//! closing Challenger 2 `GAP-4`, `GAP-5`, `GAP-6`, and `GAP-7`.

use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, DefaultModelSpec, FeeAccrualBasis, FeeBase, FeeSpec,
    FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightRateConstraints,
    PrepaymentModelSpec, PrincipalEventSpec, RateSpec, RecoveryModelSpec, ScheduleParams,
    project_overnight_rate,
};
use finstack_quant_cashflows::fixings::{ProjectedFixing, materialize_fixings, roll_fixings};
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
    aggregate_usd, assert_input_not_found, assert_sculpt_table_matches_periods,
    assert_validation_err_contains, d, usd, usd_i,
};

// ---------------------------------------------------------------------------
// GAP-4: overnight projection across curve shapes and a leading weekend
// ---------------------------------------------------------------------------

#[test]
fn tier5_m5_gap4_overnight_curve_shapes_and_weekend_leading_slices() {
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
        .knots([(0.0, 1.0), (1.0, 0.9559974818331)])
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

    let expected_rates = [
        0.04525407689444579,
        0.04525407689444579,
        0.04453177458819708,
        0.04463071248553894,
        0.0,
        1008.5970894716678,
        0.04525407689444579,
    ];
    for ((label, curve, period_end, stub), expected) in curves.into_iter().zip(expected_rates) {
        let obs_sched = OvernightObservationSchedule::compile(
            start,
            period_end,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            usny,
        )
        .expect("compile obs sched");
        let mut projection = obs_sched
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
            .unwrap_or_else(|err| panic!("projection accumulator {label} failed: {err}"));
        let replay = obs_sched
            .advance(&mut projection, period_end, |slice| {
                project_overnight_rate(&curve, slice.observation_date, slice.observation_end, 360.0)
            })
            .unwrap_or_else(|err| panic!("production replay {label} failed: {err}"));

        let market = MarketContext::new().insert(curve).expect("insert curve");
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(1_000), start, start, period_end)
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
                    spread_bp: Decimal::ZERO,
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    index_cap_bp: None,
                    all_in_cap_bp: None,
                    overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("usny".into()),
                    compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: ScheduleParams::new(
                    finstack_quant_cashflows::builder::ScheduleParamsInput {
                        frequency: Tenor::quarterly(),
                        day_count: DayCount::Act360,
                        business_day_convention: BusinessDayConvention::Unadjusted,
                        calendar_id: Some("usny".into()),
                        stub,
                        grid: finstack_quant_core::dates::GridMode::Natural,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                    },
                )
                .expect("valid schedule conventions"),
            })
            .expect("valid floating cf");
        let sched = b
            .build(Some(&market), Some(start))
            .unwrap_or_else(|err| panic!("build {label} failed: {err}"));
        let coupon = sched.coupons().next().expect("coupon");
        let got_rate = coupon.get_rate().expect("rate");
        for rate in [
            got_rate,
            replay.get_raw_rate().expect("positive weight"),
            replay.get_bounded_rate().expect("complete parent"),
        ] {
            assert!(
                (rate - expected).abs() < 1e-11
                    || (rate - expected).abs() <= 1e-12 * expected.abs(),
                "{label} {rate} vs {expected}"
            );
        }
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
            (0.05, 0.997802418226309),
            (0.15, 0.9925280548191384),
            (0.50, 0.9743350896087494),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("sloping sofr");
    let market_lead = MarketContext::new()
        .insert(sloping.clone())
        .expect("insert");

    // Independent decimal references for the 11-day balance slices, including 50 bp
    // spread and the full-parent 22/21 bridge in the observation-shift case.
    let projections = [
        (
            0.050621821437899145,
            0.05562182143789914,
            0.04812483972808183,
            0.0016232589916913893,
            0.0017758523184024474,
            428.703746929506,
            11,
            22,
        ),
        (
            0.05050281623568915,
            0.05550281623568915,
            0.048126259863716755,
            0.0016933273660078643,
            0.0016985114039509171,
            424.109447193424,
            11,
            21,
        ),
        (
            0.05144422261660352,
            0.05644422261660353,
            0.049765560395352015,
            0.0016733921231913116,
            0.001775977036712237,
            433.7357678259667,
            11,
            22,
        ),
        (
            0.05137064437388809,
            0.056370644373888085,
            0.049733839753960736,
            0.0016724228813710225,
            0.0017724498303665826,
            433.10976269208964,
            11,
            22,
        ),
    ];
    for (method, (full, all_in, mid, first, last, cash, mid_weight, full_weight)) in [
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        FloatingLegCompounding::SimpleAverage,
    ]
    .into_iter()
    .zip(projections)
    {
        let mk_spec = || FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR".into(),
                forward_curve_id: Some(CurveId::new("USD-SOFR")),
                spread_bp: dec!(50),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_floor_bp: None,
                index_cap_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
                reset_lag_days: 0,
                fixing_calendar_id: Some("usny".into()),
                compounding: method,
                overnight_basis: Some(DayCount::Act360),
                index_day_count: None,
            },
            coupon_type: CouponType::Cash,
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        };

        let mut b1 = CashFlowSchedule::builder();
        let _ = b1
            .principal(usd_i(100_000), sat_start, sat_start, sun_end)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(mk_spec())
            .expect("valid floating cf");
        let s1 = b1
            .build(Some(&market_lead), Some(curve_base))
            .unwrap_or_else(|err| panic!("single-seg leading {method:?} failed: {err}"));

        let mut b2 = CashFlowSchedule::builder();
        let _ = b2
            .principal(usd_i(100_000), sat_start, sat_start, sun_end)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .add_principal_event(
                PrincipalEventSpec::new(
                    mid_draw,
                    mid_draw,
                    usd_i(50_000),
                    usd_i(-50_000),
                    CFKind::Notional,
                )
                .expect("valid principal event"),
            )
            .expect("add principal event")
            .floating_cf(mk_spec())
            .expect("valid floating cf");
        let s2 = b2
            .build(Some(&market_lead), Some(curve_base))
            .unwrap_or_else(|err| panic!("two-seg leading {method:?} failed: {err}"));

        let lead_sched = OvernightObservationSchedule::compile(sat_start, sun_end, method, usny)
            .expect("compile leading");
        let mut lead_acc = lead_sched
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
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
        let coupons = s2.coupons().collect::<Vec<_>>();
        assert_eq!(
            coupons.len(),
            1,
            "both balances contribute to one parent posting"
        );
        assert!((coupons[0].get_amount().amount() - cash).abs() < 1e-7);
        assert_eq!(coupons[0].get_rate(), None);
        assert_eq!(s1.coupons().count(), 1);
        assert!(
            c1.get_accrual()
                .as_ref()
                .expect("accrual")
                .get_projected_index_rate()
                .is_none()
        );
        assert!((replay.get_raw_rate().expect("positive weight") - full).abs() < 1e-13);
        assert!((c1.get_rate().expect("all-in") - all_in).abs() < 1e-13);
        let parent_sched = lead_sched;
        let mut inc_acc = parent_sched
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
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

        assert_eq!(r_mid.get_weight_days(), mid_weight);
        assert_eq!(r_end.get_weight_days(), full_weight);
        assert!((r_mid.get_raw_rate().expect("positive weight") - mid).abs() < 1e-13);
        assert!((r_end.get_raw_rate().expect("positive weight") - full).abs() < 1e-13);
        use rust_decimal::prelude::ToPrimitive;
        let parts = &s2.get_meta().coupon_calculations[0].contributions;
        assert_eq!(parts.len(), 2);
        for (part, expected) in parts.iter().zip([first, last]) {
            assert!((part.unit_growth.to_f64().expect("unit growth") - expected).abs() < 1e-14);
        }
    }
}

// ---------------------------------------------------------------------------
// GAP-5: sculpt_debt non-aligned fee schedules, tied pay dates,
//        and SculptedDebtResult::to_table prev_closing cache-miss
// ---------------------------------------------------------------------------

#[test]
fn tier5_m5_gap5_sculpt_fee_attribution_tied_pay_dates_and_table_cache_miss() {
    // End, opening, closing, cash interest, fee, principal, service and DSCR.
    type ServiceRow = (Date, f64, f64, f64, f64, f64, f64, f64);
    fn verify_sculpt_rebuild(
        req: &SculptingRequest,
        market: Option<&MarketContext>,
        label: &str,
        expected: &[ServiceRow],
        fee_ledger: &[(Date, Date, f64)],
    ) -> SculptedDebtResult {
        let res = sculpt_debt(req, market)
            .unwrap_or_else(|err| panic!("sculpt_debt ({label}) failed: {err}"));
        res.schedule.validate().expect("sculpt schedule validates");

        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(
                res.sized_principal,
                req.issue_date,
                req.issue_date,
                req.maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(res.amortization.clone())
            .expect("valid amortization");
        match &req.rate {
            RateSpec::Fixed { rate } => {
                let _ = b
                    .fixed_cf(FixedCouponSpec {
                        coupon_type: CouponType::Cash,
                        rate: *rate,
                        schedule: req.schedule.clone(),
                    })
                    .expect("valid fixed cf");
            }
            RateSpec::Floating(spec) => {
                let _ = b
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: spec.clone(),
                        coupon_type: CouponType::Cash,
                        schedule: req.schedule.clone(),
                    })
                    .expect("valid floating cf");
            }
        }
        if !req.periodic_fee_bp.is_zero() {
            let _ = b
                .fee(FeeSpec::PeriodicBp {
                    base: FeeBase::Drawn,
                    bp: req.periodic_fee_bp,
                    frequency: req.schedule.get_frequency(),
                    day_count: req.schedule.get_day_count(),
                    business_day_convention: req.schedule.get_business_day_convention(),
                    calendar_id: req
                        .schedule
                        .get_calendar_id()
                        .expect("calendar")
                        .to_string(),
                    stub: req.schedule.get_stub(),
                    accrual_basis: FeeAccrualBasis::Integrated,
                })
                .expect("valid fee");
        }
        let rebuilt = b
            .build(market, req.as_of)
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
        // Independent ACT/360 term sheets. Dollar amounts include all sub-cent digits.
        assert_eq!(res.periods.len(), expected.len());
        for (p, &(end, opening, closing, interest, fees, principal, service, dscr)) in
            res.periods.iter().zip(expected)
        {
            assert_eq!(p.accrual_end, end, "{label}");
            assert!(
                (p.opening_balance.amount() - opening).abs() < 1e-9,
                "{label} {end} opening {:?} vs {opening}",
                p.opening_balance
            );
            assert!(
                (p.closing_balance.amount() - closing).abs() < 1e-9,
                "{label} {end}"
            );
            assert!(
                (p.interest.amount() - interest).abs() < 1e-9,
                "{label} {end}"
            );
            assert!((p.fees.amount() - fees).abs() < 1e-9, "{label} {end}");
            assert!(
                (p.scheduled_principal.amount() - principal).abs() < 1e-9,
                "{label} {end}"
            );
            assert!(
                (p.total_debt_service.amount() - service).abs() < 1e-9,
                "{label} {end}"
            );
            assert!(
                (p.actual_dscr.expect("positive debt service") - dscr).abs() < 1e-12,
                "{label} {end}"
            );
            let posted = aggregate_usd(
                rebuilt
                    .get_flows()
                    .iter()
                    .filter(|f| {
                        f.get_kind() == CFKind::Amortization
                            && f.get_balance_date().expect("principal date") == end
                    })
                    .map(|f| (f.get_date(), f.get_amount())),
            );
            assert_eq!(
                p.scheduled_principal.amount_decimal(),
                posted,
                "{label} {end}"
            );
        }
        let coupons = rebuilt.coupons().collect::<Vec<_>>();
        assert_eq!(coupons.len(), expected.len());
        for p in &res.periods {
            // The final short stub can settle on the preceding coupon date.
            let coupon = coupons
                .iter()
                .find(|c| {
                    let a = c.get_accrual().as_ref().expect("coupon period");
                    (a.get_start(), a.get_end()) == (p.accrual_start, p.accrual_end)
                })
                .expect("coupon for contractual accrual interval");
            assert_eq!(coupon.get_date(), p.payment_date);
            assert_eq!(coupon.get_amount(), p.interest);
        }
        let postings = rebuilt
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fee)
            .collect::<Vec<_>>();
        assert_eq!(postings.len(), fee_ledger.len(), "{label} fee count");
        for &(start, end, fee) in fee_ledger {
            let cash = postings
                .iter()
                .find(|f| {
                    let a = f.get_accrual().as_ref().expect("fee period");
                    (a.get_start(), a.get_end()) == (start, end)
                })
                .unwrap_or_else(|| panic!("{label} missing fee interval {start} through {end}"));
            let accrual = cash.get_accrual().as_ref().expect("fee period");
            assert_eq!(
                (accrual.get_start(), accrual.get_end()),
                (start, end),
                "{label} fee interval"
            );
            assert!(
                (cash.get_amount().amount() - fee).abs() < 1e-9,
                "{label} {start} posted {:?}",
                cash.get_amount()
            );
        }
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
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::EndOfMonth,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let _ = verify_sculpt_rebuild(
        &req_eom,
        None,
        "eom_fee",
        &[
            (
                d(2025, Month::April, 30),
                123035.05066548425,
                92966.53007891754,
                1825.0199182046829,
                106.4594952286065,
                30068.520586566712,
                32000.0,
                1.25,
            ),
            (
                d(2025, Month::July, 31),
                92966.53007891754,
                62475.1702698093,
                1425.486794543402,
                83.15339634836512,
                30491.35980910823,
                32000.0,
                1.25,
            ),
            (
                d(2025, Month::October, 31),
                62475.1702698093,
                31489.003449576594,
                957.9526108037426,
                55.88056896355165,
                30986.166820232706,
                32000.0,
                1.25,
            ),
            (
                d(2026, Month::January, 31),
                31489.003449576594,
                0.0,
                482.8313862268411,
                28.16516419656573,
                31489.003449576594,
                32000.0,
                1.25,
            ),
        ],
        &[
            (
                d(2025, Month::January, 31),
                d(2025, Month::April, 30),
                106.4594952286065,
            ),
            (
                d(2025, Month::April, 30),
                d(2025, Month::July, 31),
                83.15339634836512,
            ),
            (
                d(2025, Month::July, 31),
                d(2025, Month::October, 31),
                55.88056896355165,
            ),
            (
                d(2025, Month::October, 31),
                d(2026, Month::January, 31),
                28.16516419656573,
            ),
        ],
    );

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
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 2,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let lagged = verify_sculpt_rebuild(
        &req_lag,
        None,
        "lag_fee",
        &[
            (
                d(2025, Month::April, 15),
                123029.57478546655,
                92982.66928518584,
                1845.4436217819982,
                107.65087793728324,
                30046.905500280718,
                32000.0,
                1.25,
            ),
            (
                d(2025, Month::July, 15),
                92982.66928518584,
                62475.1702698093,
                1410.2371508253186,
                82.26383379814358,
                30507.49901537654,
                32000.0,
                1.25,
            ),
            (
                d(2025, Month::October, 15),
                62475.1702698093,
                31489.003449576594,
                957.9526108037426,
                55.88056896355165,
                30986.166820232706,
                32000.0,
                1.25,
            ),
            (
                d(2026, Month::January, 15),
                31489.003449576594,
                0.0,
                482.8313862268411,
                28.16516419656573,
                31489.003449576594,
                32000.0,
                1.25,
            ),
        ],
        &[
            (
                d(2025, Month::January, 15),
                d(2025, Month::April, 15),
                107.65087793728324,
            ),
            (
                d(2025, Month::April, 15),
                d(2025, Month::July, 15),
                82.26383379814358,
            ),
            (
                d(2025, Month::July, 15),
                d(2025, Month::October, 15),
                55.88056896355165,
            ),
            (
                d(2025, Month::October, 15),
                d(2026, Month::January, 15),
                28.16516419656573,
            ),
        ],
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
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: true,
        })
        .expect("valid schedule conventions"),
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let _ = verify_sculpt_rebuild(
        &req_adj,
        None,
        "adj_accrual_fee",
        &[
            (
                d(2025, Month::April, 30),
                123029.57478546655,
                92982.66928518584,
                1845.4436217819982,
                107.65087793728324,
                30046.905500280718,
                32000.0,
                1.25,
            ),
            (
                d(2025, Month::July, 30),
                92982.66928518584,
                62475.1702698093,
                1410.2371508253186,
                82.26383379814358,
                30507.49901537654,
                32000.0,
                1.25,
            ),
            (
                d(2025, Month::October, 30),
                62475.1702698093,
                31489.003449576594,
                957.9526108037426,
                55.88056896355165,
                30986.166820232706,
                32000.0,
                1.25,
            ),
            (
                d(2026, Month::January, 30),
                31489.003449576594,
                0.0,
                482.8313862268411,
                28.16516419656573,
                31489.003449576594,
                32000.0,
                1.25,
            ),
        ],
        &[
            (
                d(2025, Month::January, 30),
                d(2025, Month::April, 30),
                107.65087793728324,
            ),
            (
                d(2025, Month::April, 30),
                d(2025, Month::July, 30),
                82.26383379814358,
            ),
            (
                d(2025, Month::July, 30),
                d(2025, Month::October, 30),
                55.88056896355165,
            ),
            (
                d(2025, Month::October, 30),
                d(2026, Month::January, 30),
                28.16516419656573,
            ),
        ],
    );

    // 1d & 1e. finstack_quant_core::dates::GridMode::QuarterlyImm fixed & finstack_quant_core::dates::GridMode::QuarterlyImm floating (USD-SOFR-3M)
    let imm_schedule =
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::ShortBack,
            grid: finstack_quant_core::dates::GridMode::QuarterlyImm,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions");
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
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(55, 3),
        },
        schedule: imm_schedule.clone(),
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let _ = verify_sculpt_rebuild(
        &req_imm_fix,
        None,
        "imm_fixed_fee",
        &[
            (
                d(2025, Month::June, 18),
                148322.6095083929,
                112054.39163495979,
                2062.0962794152956,
                131.22430869006425,
                36268.2178734331,
                38461.53846153846,
                1.3,
            ),
            (
                d(2025, Month::September, 17),
                112054.39163495979,
                75249.85748972329,
                1557.867305924927,
                99.13701037704081,
                36804.534145236496,
                38461.53846153846,
                1.3,
            ),
            (
                d(2025, Month::December, 17),
                75249.85748972329,
                37901.07629581411,
                1046.1820464890695,
                66.57522114021351,
                37348.78119390918,
                38461.53846153846,
                1.3,
            ),
            (
                d(2026, Month::March, 18),
                37901.07629581411,
                0.0,
                526.9302412793045,
                33.53192444504665,
                37901.07629581411,
                38461.53846153846,
                1.3,
            ),
        ],
        &[
            (
                d(2025, Month::March, 19),
                d(2025, Month::June, 19),
                132.31372638651524,
            ),
            (
                d(2025, Month::June, 19),
                d(2025, Month::September, 19),
                99.5107843540011,
            ),
            (
                d(2025, Month::September, 19),
                d(2025, Month::December, 19),
                65.84899483922085,
            ),
            (
                d(2025, Month::December, 19),
                d(2026, Month::March, 18),
                32.794959072628046,
            ),
        ],
    );

    // With no June repayment the same fee row earns on both sides of
    // the June IMM boundary. Coverage must allocate the extra day to Q3.
    let mut imm_grace = req_imm_fix;
    let june = imm_cfads[0].0;
    imm_grace.constraints.grace_end = Some(june);
    let grace = verify_sculpt_rebuild(
        &imm_grace,
        None,
        "imm_fee_spans_coupons",
        &[
            (
                d(2025, Month::June, 18),
                112054.39163495979,
                112054.39163495979,
                1557.867305924927,
                99.13701037704081,
                0.0,
                1657.0043163019677,
                30.174936485131123,
            ),
            (
                d(2025, Month::September, 17),
                112054.39163495979,
                75249.85748972329,
                1557.867305924927,
                99.13701037704081,
                36804.534145236496,
                38461.53846153846,
                1.3,
            ),
            (
                d(2025, Month::December, 17),
                75249.85748972329,
                37901.07629581411,
                1046.1820464890695,
                66.57522114021351,
                37348.78119390918,
                38461.53846153846,
                1.3,
            ),
            (
                d(2026, Month::March, 18),
                37901.07629581411,
                0.0,
                526.9302412793045,
                33.53192444504665,
                37901.07629581411,
                38461.53846153846,
                1.3,
            ),
        ],
        &[
            (
                d(2025, Month::March, 19),
                d(2025, Month::June, 19),
                100.2264280734918,
            ),
            (
                d(2025, Month::June, 19),
                d(2025, Month::September, 19),
                99.5107843540011,
            ),
            (
                d(2025, Month::September, 19),
                d(2025, Month::December, 19),
                65.84899483922085,
            ),
            (
                d(2025, Month::December, 19),
                d(2026, Month::March, 18),
                32.794959072628046,
            ),
        ],
    );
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
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: dec!(125),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }),
        schedule: imm_schedule,
        periodic_fee_bp: dec!(35),
        constraints: SculptingConstraints::default(),
        as_of: Some(d(2025, Month::March, 10)),
    };
    let _ = verify_sculpt_rebuild(
        &req_imm_flt,
        Some(&mkt_imm),
        "imm_float_fee",
        &[
            (
                d(2025, Month::June, 18),
                148069.91848656005,
                111901.36392021131,
                2161.9831478620404,
                131.0007473276927,
                36168.55456634873,
                38461.53846153846,
                1.3,
            ),
            (
                d(2025, Month::September, 17),
                111901.36392021131,
                75172.62950868282,
                1633.8024266527761,
                99.00162335718696,
                36728.7344115285,
                38461.53846153846,
                1.3,
            ),
            (
                d(2025, Month::December, 17),
                75172.62950868282,
                37875.09304098834,
                1097.4950980147714,
                66.50689582920965,
                37297.53646769448,
                38461.53846153846,
                1.3,
            ),
            (
                d(2026, Month::March, 18),
                37875.09304098834,
                0.0,
                552.936484068031,
                33.50893648209662,
                37875.09304098834,
                38461.53846153846,
                1.3,
            ),
        ],
        &[
            (
                d(2025, Month::March, 19),
                d(2025, Month::June, 19),
                132.08867725469474,
            ),
            (
                d(2025, Month::June, 19),
                d(2025, Month::September, 19),
                99.37538344840928,
            ),
            (
                d(2025, Month::September, 19),
                d(2025, Month::December, 19),
                65.78166595344894,
            ),
            (
                d(2025, Month::December, 19),
                d(2026, Month::March, 18),
                32.77247633963296,
            ),
        ],
    );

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
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Preceding,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortBack,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
        periodic_fee_bp: dec!(25),
        constraints: SculptingConstraints::default(),
        as_of: None,
    };
    let res_tied = verify_sculpt_rebuild(
        &req_tied,
        None,
        "tied_pay_dates",
        &[
            (
                d(2025, Month::April, 4),
                78766.49620124711,
                15997.2227043916,
                1181.4974430187067,
                49.22906012577945,
                62769.273496855516,
                64000.0,
                1.25,
            ),
            (
                d(2025, Month::April, 5),
                15997.2227043916,
                0.0,
                2.6662037840652664,
                0.11109182433605277,
                15997.2227043916,
                16000.0,
                1.25,
            ),
        ],
        &[
            (
                d(2025, Month::January, 4),
                d(2025, Month::April, 4),
                49.22906012577945,
            ),
            (
                d(2025, Month::April, 4),
                d(2025, Month::April, 5),
                0.11109182433605277,
            ),
        ],
    );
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
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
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
//        pre-marked new_date release, and exact conflicts before existing-history precedence
// ---------------------------------------------------------------------------

#[test]
fn tier5_m5_gap6_fixings_safe_range_empty_windows_premarked_new_date_and_rejects_invalid_history() {
    let old_dt = d(2025, Month::January, 6);
    let new_dt = d(2025, Month::January, 10);
    let base_mkt = MarketContext::new();

    let pf = |date: Date| ProjectedFixing::new("USD-SOFR", date, 0.04, old_dt, "OIS").unwrap();

    // 1. Out-of-`safe_value_range` fallback (`in_fast_range == false -> is_crossed_exact`) on USD-SOFR:
    //    `sofr` calendar supported_periods starts on 2018-04-02 (no upper bound), so
    //    `safe_value_range = (2018-04-02, 2149-12-01)`.
    let sofr_cal = calendar_by_id_strict("sofr").expect("sofr");
    let sofr_from = sofr_cal.supported_periods()[0].from;
    let safe_lo = sofr_from.expect("sofr start 2018-04-02");
    assert_eq!(safe_lo, d(2018, Month::April, 2));

    // Strictly before `safe_lo` -> `in_fast_range == false -> is_crossed_exact` -> calendar error!
    assert_validation_err_contains(
        roll_fixings(&base_mkt, &[pf(d(2018, Month::March, 20))], old_dt, new_dt),
        "does not support",
    );
    // Exact `safe_lo` (in fast range), plus `2149-12-15` & `2150-01-05` (> safe_hi = 2149-12-01,
    // forcing `in_fast_range == false -> is_crossed_exact`) -> all Ok (uncrossed)!
    for valid_boundary in [
        safe_lo,
        d(2149, Month::December, 15),
        d(2150, Month::January, 5),
    ] {
        let out = roll_fixings(&base_mkt, &[pf(valid_boundary)], old_dt, new_dt)
            .unwrap_or_else(|err| panic!("boundary {valid_boundary} should succeed: {err}"));
        assert_input_not_found(out.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");
    }
    // `Date::MAX` (> safe_hi, `add_business_days(1)` overflows) -> `is_crossed_exact` error!
    match roll_fixings(&base_mkt, &[pf(Date::MAX)], old_dt, new_dt) {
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
    let window_span = |as_of| {
        (0..=8_i64)
            .map(|off| {
                ProjectedFixing::new(
                    "USD-SOFR",
                    d(2024, Month::December, 30) + Duration::days(off),
                    0.04,
                    as_of,
                    "OIS",
                )
                .unwrap()
            })
            .collect::<Vec<_>>()
    };
    let out_wknd = roll_fixings(
        &mkt_fri_pub,
        &window_span(d(2025, Month::January, 3)),
        d(2025, Month::January, 3),
        d(2025, Month::January, 5),
    )
    .expect("weekend empty window succeeds");
    assert_input_not_found(out_wknd.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");

    // 2b. `PublicationWindow::Empty` across unpublished Sat -> Sun weekend (`b_first > b_last`)
    //     and equal-date identity roll (`old_date == new_date` early return).
    let out_sat_sun = roll_fixings(
        &base_mkt,
        &window_span(d(2025, Month::January, 4)),
        d(2025, Month::January, 4),
        d(2025, Month::January, 5),
    )
    .expect("unpublished Sat->Sun empty window succeeds");
    assert_input_not_found(out_sat_sun.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");

    let out_same_day = roll_fixings(
        &base_mkt,
        &window_span(d(2025, Month::January, 6)),
        d(2025, Month::January, 6),
        d(2025, Month::January, 6),
    )
    .expect("equal-date identity roll succeeds");
    assert_input_not_found(
        out_same_day.get_series("FIXING:USD-SOFR"),
        "FIXING:USD-SOFR",
    );
    // A preselected publication phase does not authorize overwriting ineligible exact history.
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
    let rows = [
        ProjectedFixing::new("USD-SOFR", d(2025, Month::January, 3), 0.039, old_dt, "OIS").unwrap(),
        ProjectedFixing::new(
            "USD-SOFR",
            d(2025, Month::January, 6),
            0.0405,
            old_dt,
            "OIS",
        )
        .unwrap(),
        ProjectedFixing::new(
            "USD-SOFR",
            d(2025, Month::January, 7),
            0.0415,
            old_dt,
            "OIS",
        )
        .unwrap(),
        ProjectedFixing::new(
            "USD-SOFR",
            d(2025, Month::January, 8),
            0.0425,
            old_dt,
            "OIS",
        )
        .unwrap(),
        ProjectedFixing::new(
            "USD-SOFR",
            d(2025, Month::January, 9),
            0.0435,
            old_dt,
            "OIS",
        )
        .unwrap(),
    ];
    assert!(roll_fixings(&mkt_premarked, &rows, old_dt, new_dt).is_err());
    let keys = rows
        .iter()
        .map(|row| (row.index_id().to_owned(), row.date()))
        .collect::<Vec<_>>();
    let merged = materialize_fixings(&mkt_premarked, &keys, &rows).unwrap();
    let series = merged.get_series("FIXING:USD-SOFR").unwrap();
    assert_eq!(series.currency(), Some(Currency::USD));
    assert_eq!(series.interpolation(), SeriesInterpolation::Linear);
    assert_eq!(series.extrapolation(), SeriesExtrapolation::Flat);
    assert_eq!(
        series.observations(),
        vec![
            (d(2025, Month::January, 3), 0.039),
            (d(2025, Month::January, 6), 0.040),
            (d(2025, Month::January, 7), 0.0415),
            (d(2025, Month::January, 8), 0.041),
            (d(2025, Month::January, 9), 0.0435)
        ]
    );
    let mut conflicting = rows.to_vec();
    conflicting.push(ProjectedFixing::new("USD-SOFR", old_dt, 0.0406, old_dt, "OIS").unwrap());
    assert!(materialize_fixings(&mkt_premarked, &keys, &conflicting).is_err());
    assert!(ProjectedFixing::new("USD-SOFR", old_dt, f64::NAN, old_dt, "OIS").is_err());
    assert_eq!(
        mkt_premarked.get_series("FIXING:USD-SOFR").unwrap().len(),
        2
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

                assert_validation_err_contains(DefaultModelSpec::vector(v.clone()), "annual_cdr");
                assert_validation_err_contains(
                    PrepaymentModelSpec::vector(v.clone()),
                    "annual_cpr",
                );

                assert_validation_err_contains(
                    RecoveryModelSpec::vector(v, 6),
                    "severity_by_month",
                );
                // CumulativeLoss requires finite, non-negative, non-decreasing losses
                // (values > 1.0 are valid at the last index if non-decreasing; test negative/non-finite
                // at every index, plus decreasing steps below).
                if bad_val != 1.01 {
                    let mut cl =
                        [0.05, 0.10, 0.15, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45][..len].to_vec();
                    cl[bad_idx] = bad_val;
                    assert_validation_err_contains(
                        DefaultModelSpec::cumulative_loss(cl, 0.5),
                        "cumulative_net_loss_pct",
                    );
                }
            }

            if bad_idx >= 1 {
                let mut dec_cl =
                    [0.08, 0.16, 0.24, 0.32, 0.40, 0.48, 0.56, 0.64, 0.72][..len].to_vec();
                dec_cl[bad_idx] = [0.0, 0.07, 0.15, 0.23, 0.31, 0.39, 0.47, 0.55, 0.63][bad_idx];
                assert_validation_err_contains(
                    DefaultModelSpec::cumulative_loss(dec_cl, 0.5),
                    "non-decreasing",
                );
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
        assert_validation_err_contains(DefaultModelSpec::timing(0.5, bad_weights), "nonnegative");
    }

    // 3a. Representable subnormal from `bigint_ratio_pow2_to_f64`:
    let sub_lt = f64::from_bits(24);
    let sub_spec = DefaultModelSpec::timing(sub_lt, vec![1.0]).expect("valid model");
    let sub_cdf = sub_spec
        .get_target(1)
        .expect("subnormal cdf Ok")
        .expect("Some");
    assert_eq!(
        sub_cdf.to_bits(),
        f64::from_bits(2).to_bits(),
        "representable subnormal CDF must equal exact 2 * 2^-1074"
    );
    // 3b. `eval_timing_mdr` `shift_l > total12.leading_zeros()` spill (`lifetime = 2^-130`):
    let tiny_lt = 7.346839692639297e-40;
    let tiny_spec = DefaultModelSpec::timing(tiny_lt, vec![1.0, 1.0]).expect("valid model");
    let tiny_mdr = tiny_spec.mdr(1, Some(1.0)).expect("2^-130 mdr Ok");
    assert_eq!(
        tiny_mdr.to_bits(),
        3.0611832052663735e-41_f64.to_bits(),
        "shift_l spill mdr must match exact reference bit-for-bit"
    );

    // 3c. Half-ULP ties-to-even & rounding carry (`rounded_sig == 1 << 53`).
    // Exact binary64 fractions and single rounding, computed offline.
    // Each month has explicit available capacity equal to original par.
    for (lt, weights, ledger) in [
        (
            0.9999999999999999,
            vec![1.0, 5.551115123125783e-17],
            [
                (1, 0.08333333333333331, 0.08333333333333331),
                (6, 0.49999999999999994, 0.08333333333333331),
                (12, 0.9999999999999999, 0.08333333333333331),
                (13, 0.9999999999999999, 4.6259292692714846e-18),
                (18, 0.9999999999999999, 4.6259292692714846e-18),
                (24, 0.9999999999999999, 4.6259292692714846e-18),
            ],
        ),
        (
            0.5,
            vec![4503599627370497.0, 4503599627370495.0],
            [
                (1, 0.02083333333333334, 0.02083333333333334),
                (6, 0.12500000000000003, 0.02083333333333334),
                (12, 0.25000000000000006, 0.02083333333333334),
                (13, 0.27083333333333337, 0.02083333333333333),
                (18, 0.375, 0.02083333333333333),
                (24, 0.5, 0.02083333333333333),
            ],
        ),
        (
            0.5,
            vec![1.0, 1e+40, 1e-40],
            [
                (1, 4.1666666666666664e-42, 4.1666666666666664e-42),
                (6, 2.5e-41, 4.1666666666666664e-42),
                (12, 5e-41, 4.1666666666666664e-42),
                (13, 0.041666666666666664, 0.041666666666666664),
                (18, 0.25, 0.041666666666666664),
                (24, 0.5, 0.041666666666666664),
            ],
        ),
        (
            0.5,
            vec![1e+40, 1.0, 1e-40],
            [
                (1, 0.041666666666666664, 0.041666666666666664),
                (6, 0.25, 0.041666666666666664),
                (12, 0.5, 0.041666666666666664),
                (13, 0.5, 4.1666666666666664e-42),
                (18, 0.5, 4.1666666666666664e-42),
                (24, 0.5, 4.1666666666666664e-42),
            ],
        ),
    ] {
        let spec = DefaultModelSpec::timing(lt, weights).expect("valid model");
        for (month, cdf, mdr) in ledger {
            assert_eq!(spec.get_target(month).expect("cdf"), Some(cdf));
            assert_eq!(spec.mdr(month, Some(1.0)).expect("mdr"), mdr);
        }
    }

    // 3d. `mdr` `ratio_pow2_gt_one` extremes (`exp2 > 0` and `exp2 < 0`):
    let high_spec = DefaultModelSpec::timing(0.5, vec![1.0, 1.0]).expect("valid model");
    assert_validation_err_contains(high_spec.mdr(1, Some(6.223015277861142e-61)), "exceeds");
    let low_lt = 6.223015277861142e-61;
    let low_surv = 6.372367644529809e-58;
    let low_spec = DefaultModelSpec::timing(low_lt, vec![1.0, 1.0]).expect("valid model");
    let got_low = low_spec
        .mdr(1, Some(low_surv))
        .expect("low_lt / low_surv Ok");
    assert_eq!(
        got_low.to_bits(),
        4.0690104166666664e-05_f64.to_bits(),
        "mdr extreme negative exponent must match exact reference bit-for-bit"
    );
}
