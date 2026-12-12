//! Checked workflow benchmarks for debt sculpting, fixing rolls, overnight/term
//! coupon replay, and 360-month credit-rate calculators.
//!
//! Fixture construction and independent output preflight assertions execute
//! inside each selected benchmark closure before `b.iter`.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/checks.rs"]
mod checks;
#[path = "support/fixtures.rs"]
mod fixtures;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CompiledFloatingCoupon, CouponType, DefaultModelSpec, FeeTier,
    FloatingCouponEconomics, FloatingCouponPeriod, FloatingCouponReplayState, FloatingCouponSpec,
    FloatingLegCompounding, FloatingRateObservation, FloatingRateParams, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightObservationSlice,
    OvernightRateConstraints, PrepaymentModelSpec, RateSpec, RecoveryModelSpec, RollRule,
    ScheduleParams, annual_to_monthly, evaluate_fee_tiers, monthly_to_annual,
    rate_publication_date, term_index_interval, term_reset_date, validate_projection_tenor,
};
use finstack_quant_cashflows::fixings::{
    materialize_fixings, project_fixing_observations, project_fixings,
};
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, StubKind, Tenor,
    calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::hint::black_box;
use time::Month;

const TIMING_WEIGHTS_30Y: [f64; 30] = [
    2.0, 5.0, 8.0, 10.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, // Y1-Y10 = 70.0
    4.5, 4.0, 3.5, 3.0, 2.5, 2.0, 1.5, 1.5, 1.0, 1.0, // Y11-Y20 = 24.5
    0.8, 0.8, 0.7, 0.7, 0.6, 0.6, 0.5, 0.5, 0.4, 0.4, // Y21-Y30 = 5.5
];

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid USD money")
}

fn sculpt_schedule(frequency: Tenor, day_count: DayCount) -> ScheduleParams {
    ScheduleParams {
        frequency,
        day_count,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".into(),
        stub: StubKind::None,
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: RollRule::None,
    }
}

fn periodic_cfads(
    base: Date,
    count: usize,
    step_months: i32,
    base_amount: f64,
) -> Vec<(Date, Money)> {
    (1..=count)
        .map(|i| {
            let date = base
                .add_months(i as i32 * step_months)
                .expect("valid CFADS date");
            let seasonal = 1.0 + 0.05 * ((i % 4) as f64 - 1.5);
            (date, usd(base_amount * seasonal))
        })
        .collect()
}

fn fixed_10y_q_request(
    base: Date,
    target_dscr: TargetDscrSpec,
    constraints: SculptingConstraints,
) -> SculptingRequest {
    SculptingRequest {
        issue_date: base,
        maturity: fixtures::maturity_of(base, 10),
        currency: Currency::USD,
        cfads: periodic_cfads(base, 40, 3, 500_000.0),
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr,
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: sculpt_schedule(Tenor::quarterly(), DayCount::Thirty360),
        periodic_fee_bp: Decimal::ZERO,
        constraints,
        as_of: None,
    }
}

fn fixed_20y_m_request(base: Date) -> SculptingRequest {
    SculptingRequest {
        issue_date: base,
        maturity: fixtures::maturity_of(base, 20),
        currency: Currency::USD,
        cfads: periodic_cfads(base, 240, 1, 165_000.0),
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: sculpt_schedule(Tenor::monthly(), DayCount::Thirty360),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    }
}

fn weekday_history(end_inclusive: Date, count: usize, base_rate: f64) -> Vec<(Date, f64)> {
    let mut out = Vec::with_capacity(count);
    let mut cursor = end_inclusive;
    while out.len() < count {
        if !cursor.is_weekend() {
            let idx = out.len();
            let rate = base_rate + ((idx % 11) as f64 - 5.0) * 0.0005;
            out.push((cursor, rate));
        }
        cursor -= time::Duration::days(1);
    }
    out.reverse();
    out
}

fn count_crossed_sofr_days(old_date: Date, new_date: Date) -> usize {
    let sofr = calendar_by_id_strict("sofr").expect("valid sofr calendar");
    let mut count = 0usize;
    let mut d = old_date;
    while d < new_date {
        if sofr.is_business_day(d).expect("valid sofr date") {
            let pub_date = d.add_business_days(1, sofr).expect("valid SOFR pub date");
            if pub_date >= old_date && pub_date < new_date {
                count += 1;
            }
        }
        d += time::Duration::days(1);
    }
    count
}

fn make_fixings_market(
    extra_history: usize,
    extra_sofr_placeholder: Option<(Date, f64)>,
) -> MarketContext {
    let curve_base = Date::from_calendar_date(2024, Month::December, 1).expect("valid curve_base");
    let sofr_curve = ForwardCurve::builder("USD-SOFR")
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (10.0, (-0.045_f64 * 10.0).exp()),
            (40.0, (-0.045_f64 * 40.0).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid USD-SOFR forward curve");
    let term_curve = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (10.0, (-0.046_f64 * 10.0).exp()),
            (40.0, (-0.046_f64 * 40.0).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid USD-SOFR-3M forward curve");

    let mut sofr_obs = weekday_history(
        Date::from_calendar_date(2025, Month::January, 13).expect("valid sofr history end"),
        extra_history,
        0.044,
    );
    if let Some(entry) = extra_sofr_placeholder {
        sofr_obs.push(entry);
    }
    let sofr_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        sofr_obs,
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("valid SOFR fixing series");

    let term_obs = weekday_history(
        Date::from_calendar_date(2025, Month::January, 14).expect("valid term history end"),
        extra_history,
        0.045,
    );
    let term_series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        term_obs,
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("valid 3M fixing series");

    MarketContext::new()
        .insert(sofr_curve)
        .expect("insert USD-SOFR curve")
        .insert(term_curve)
        .expect("insert USD-SOFR-3M curve")
        .insert_series(sofr_series)
        .insert_series(term_series)
}

fn make_fixings_portfolio(
    market: &MarketContext,
    old_date: Date,
    n_schedules: usize,
) -> Vec<CashFlowSchedule> {
    (0..n_schedules)
        .map(|i| {
            let years = 3 + (i % 5) as i32;
            let notional = usd(1_000_000.0 + (i as f64) * 50_000.0);
            if i % 2 == 0 {
                let issue = old_date;
                let maturity = issue.add_months(years * 12).expect("valid maturity");
                let spread_bp = Decimal::from(100 + (i as i64 % 8) * 25);
                CashFlowSchedule::builder()
                    .principal(notional, issue, maturity)
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: FloatingRateSpec::sofr(spread_bp),
                        coupon_type: CouponType::Cash,
                        schedule: ScheduleParams::usd_sofr_swap(),
                    })
                    .build_as_of(market, old_date)
                    .expect("valid overnight schedule for fixing roll")
            } else {
                let slot = ((i / 2) % 10) as i64;
                let issue = old_date + time::Duration::days(7 + slot * 7);
                let maturity = issue.add_months(years * 12).expect("valid maturity");
                let spread_bp = Decimal::from(125 + (i as i64 % 8) * 25);
                CashFlowSchedule::builder()
                    .principal(notional, issue, maturity)
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: FloatingRateSpec {
                            index_id: "USD-SOFR-3M".into(),
                            forward_curve_id: CurveId::new("USD-SOFR-3M"),
                            spread_bp,
                            gearing: Decimal::ONE,
                            gearing_includes_spread: true,
                            index_floor_bp: None,
                            all_in_cap_bp: None,
                            all_in_floor_bp: None,
                            index_cap_bp: None,
                            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                            reset_frequency: Tenor::quarterly(),
                            index_tenor: Some(Tenor::quarterly()),
                            reset_lag_days: 2,
                            fixing_calendar_id: Some("sofr".into()),
                            compounding: None,
                            overnight_basis: None,
                            index_day_count: None,
                        },
                        coupon_type: CouponType::Cash,
                        schedule: ScheduleParams::quarterly_act360(),
                    })
                    .build_as_of(market, old_date)
                    .expect("valid term schedule for fixing roll")
            }
        })
        .collect()
}

fn simulated_overnight_rate(slice: &OvernightObservationSlice) -> finstack_quant_core::Result<f64> {
    Ok(0.035 + f64::from(slice.observation_date.ordinal() % 25) * 0.001)
}

fn overnight_expected_obs_count(start: Date, end: Date, method: FloatingLegCompounding) -> usize {
    let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
    let shift = match method {
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days } => {
            i32::try_from(shift_days).expect("shift fits i32")
        }
        _ => 0,
    };
    let obs_start = start
        .add_business_days(-shift, usny)
        .expect("valid obs_start");
    let obs_end = end.add_business_days(-shift, usny).expect("valid obs_end");
    usize::try_from(
        usny.count_business_days(obs_start, obs_end)
            .expect("valid obs count"),
    )
    .expect("non-negative obs count")
}

fn bench_sculpting(c: &mut Criterion) {
    let mut group = c.benchmark_group("sculpting");

    group.throughput(Throughput::Elements(40));
    group.bench_function("fixed_10y_q", |b| {
        let base = fixtures::base_date();
        let req = fixed_10y_q_request(
            base,
            TargetDscrSpec::Constant { dscr: 1.30 },
            SculptingConstraints::default(),
        );
        let res = sculpt_debt(&req, None).expect("valid fixed 10Y Q sculpting");
        assert_eq!(res.periods.len(), 40);
        assert_eq!(res.binding_constraint, SculptingBindingConstraint::Dscr);
        checks::close(res.dscr_uplift_factor, 1.0, 1e-12);
        assert!(res.sized_principal.amount() > 10_000_000.0);
        for p in &res.periods {
            checks::close(p.actual_dscr.expect("period dscr"), 1.30, 1e-5);
        }
        checks::close(res.periods[39].closing_balance.amount(), 0.0, 1e-6);
        res.schedule.validate().expect("valid sculpted schedule");
        drop(res);
        b.iter(|| {
            black_box(sculpt_debt(black_box(&req), None).expect("valid fixed 10Y Q sculpting"))
        });
    });

    group.throughput(Throughput::Elements(240));
    group.bench_function("fixed_20y_m", |b| {
        let base = fixtures::base_date();
        let req = fixed_20y_m_request(base);
        let res = sculpt_debt(&req, None).expect("valid fixed 20Y M sculpting");
        assert_eq!(res.periods.len(), 240);
        assert_eq!(res.binding_constraint, SculptingBindingConstraint::Dscr);
        checks::close(res.dscr_uplift_factor, 1.0, 1e-12);
        assert!(res.sized_principal.amount() > 15_000_000.0);
        checks::close(res.min_dscr, 1.30, 1e-5);
        checks::close(res.periods[239].closing_balance.amount(), 0.0, 1e-6);
        res.schedule.validate().expect("valid sculpted schedule");
        drop(res);
        b.iter(|| {
            black_box(sculpt_debt(black_box(&req), None).expect("valid fixed 20Y M sculpting"))
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("floating_10y_q_fee_grace_balloon", |b| {
        let base = fixtures::base_date();
        let market = fixtures::make_forward_market(base);
        let req = SculptingRequest {
            issue_date: base,
            maturity: fixtures::maturity_of(base, 10),
            currency: Currency::USD,
            cfads: periodic_cfads(base, 40, 3, 500_000.0),
            cfads_alignment: CfadsAlignment::Exact,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
            rate: RateSpec::Floating(FloatingRateSpec {
                index_id: fixtures::INDEX_ID.into(),
                forward_curve_id: CurveId::new(fixtures::INDEX_ID),
                spread_bp: dec!(200),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: Some(Decimal::ZERO),
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                reset_frequency: Tenor::quarterly(),
                index_tenor: Some(Tenor::quarterly()),
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: None,
                overnight_basis: None,
                index_day_count: None,
            }),
            schedule: fixtures::float_params(Tenor::quarterly()),
            periodic_fee_bp: dec!(25),
            constraints: SculptingConstraints {
                grace_end: Some(base.add_months(12).expect("valid grace_end")),
                target_balloon: Some(usd(1_500_000.0)),
                ..Default::default()
            },
            as_of: None,
        };
        let res = sculpt_debt(&req, Some(&market)).expect("valid floating sculpting");
        assert_eq!(res.periods.len(), 40);
        assert_eq!(res.binding_constraint, SculptingBindingConstraint::Dscr);
        for p in &res.periods[..4] {
            checks::close(p.scheduled_principal.amount(), 0.0, 1e-9);
        }
        for p in &res.periods {
            assert!(p.fees.amount() > 0.0);
        }
        assert!(res.min_dscr >= 1.30 - 1e-5);
        checks::close(res.periods[39].closing_balance.amount(), 1_500_000.0, 1e-4);
        let balloon_flow = res
            .schedule
            .get_flows()
            .iter()
            .rev()
            .find(|f| f.get_kind() == CFKind::Notional)
            .expect("maturity balloon flow");
        checks::close(balloon_flow.get_amount().amount(), 1_500_000.0, 1e-4);
        res.schedule.validate().expect("valid sculpted schedule");
        drop(res);
        b.iter(|| {
            black_box(
                sculpt_debt(black_box(&req), Some(black_box(&market)))
                    .expect("valid floating sculpting"),
            )
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("stepped_dscr_10y_q", |b| {
        let base = fixtures::base_date();
        let target_dscr = TargetDscrSpec::Stepped {
            schedule: vec![
                (base, 1.20),
                (fixtures::maturity_of(base, 2), 1.25),
                (fixtures::maturity_of(base, 4), 1.30),
                (fixtures::maturity_of(base, 5), 1.35),
                (fixtures::maturity_of(base, 6), 1.40),
                (fixtures::maturity_of(base, 7), 1.45),
                (fixtures::maturity_of(base, 8), 1.50),
                (fixtures::maturity_of(base, 9), 1.55),
            ],
        };
        let req = fixed_10y_q_request(base, target_dscr, SculptingConstraints::default());
        let res = sculpt_debt(&req, None).expect("valid stepped DSCR sculpting");
        assert_eq!(res.periods.len(), 40);
        assert_eq!(res.binding_constraint, SculptingBindingConstraint::Dscr);
        checks::close(res.periods[0].target_dscr, 1.20, 1e-12);
        checks::close(res.periods[39].target_dscr, 1.55, 1e-12);
        for p in &res.periods {
            checks::close(p.actual_dscr.expect("period dscr"), p.target_dscr, 1e-5);
        }
        res.schedule.validate().expect("valid sculpted schedule");
        drop(res);
        b.iter(|| {
            black_box(sculpt_debt(black_box(&req), None).expect("valid stepped DSCR sculpting"))
        });
    });

    group.throughput(Throughput::Elements(80));
    group.bench_function("alignment_exact_20y_q", |b| {
        let base = fixtures::base_date();
        let monthly = periodic_cfads(base, 240, 1, 165_000.0);
        let quarterly: Vec<(Date, Money)> = monthly
            .chunks_exact(3)
            .map(|chunk| {
                let sum: f64 = chunk.iter().map(|(_, m)| m.amount()).sum();
                (chunk[2].0, usd(sum))
            })
            .collect();
        let req = SculptingRequest {
            issue_date: base,
            maturity: fixtures::maturity_of(base, 20),
            currency: Currency::USD,
            cfads: quarterly,
            cfads_alignment: CfadsAlignment::Exact,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
            rate: RateSpec::Fixed { rate: 0.06 },
            schedule: sculpt_schedule(Tenor::quarterly(), DayCount::Thirty360),
            periodic_fee_bp: Decimal::ZERO,
            constraints: SculptingConstraints::default(),
            as_of: None,
        };
        let res = sculpt_debt(&req, None).expect("valid exact alignment sculpting");
        assert_eq!(res.periods.len(), 80);
        assert_eq!(res.binding_constraint, SculptingBindingConstraint::Dscr);
        for p in &res.periods {
            checks::close(p.actual_dscr.expect("period dscr"), 1.30, 1e-5);
        }
        res.schedule.validate().expect("valid sculpted schedule");
        drop((res, monthly));
        b.iter(|| {
            black_box(sculpt_debt(black_box(&req), None).expect("valid exact alignment sculpting"))
        });
    });

    group.throughput(Throughput::Elements(240));
    group.bench_function("alignment_aggregate_240m_to_80q", |b| {
        let base = fixtures::base_date();
        let monthly = periodic_cfads(base, 240, 1, 165_000.0);
        let quarterly: Vec<(Date, Money)> = monthly
            .chunks_exact(3)
            .map(|chunk| {
                let sum: f64 = chunk.iter().map(|(_, m)| m.amount()).sum();
                (chunk[2].0, usd(sum))
            })
            .collect();
        let exact_req = SculptingRequest {
            issue_date: base,
            maturity: fixtures::maturity_of(base, 20),
            currency: Currency::USD,
            cfads: quarterly,
            cfads_alignment: CfadsAlignment::Exact,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
            rate: RateSpec::Fixed { rate: 0.06 },
            schedule: sculpt_schedule(Tenor::quarterly(), DayCount::Thirty360),
            periodic_fee_bp: Decimal::ZERO,
            constraints: SculptingConstraints::default(),
            as_of: None,
        };
        let agg_req = SculptingRequest {
            cfads: monthly,
            cfads_alignment: CfadsAlignment::AggregateByPeriod,
            ..exact_req.clone()
        };
        let exact_res = sculpt_debt(&exact_req, None).expect("valid exact baseline");
        let agg_res = sculpt_debt(&agg_req, None).expect("valid aggregate alignment sculpting");
        assert_eq!(agg_res.periods.len(), 80);
        assert_eq!(agg_res.binding_constraint, SculptingBindingConstraint::Dscr);
        checks::close(
            agg_res.sized_principal.amount(),
            exact_res.sized_principal.amount(),
            1e-6,
        );
        for (a, e) in agg_res.periods.iter().zip(&exact_res.periods) {
            checks::close(a.cfads.amount(), e.cfads.amount(), 1e-6);
        }
        agg_res
            .schedule
            .validate()
            .expect("valid sculpted schedule");
        drop((agg_res, exact_res, exact_req));
        b.iter(|| {
            black_box(
                sculpt_debt(black_box(&agg_req), None)
                    .expect("valid aggregate alignment sculpting"),
            )
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("constrained_max_debt_brent_10y_q", |b| {
        let base = fixtures::base_date();
        let req = fixed_10y_q_request(
            base,
            TargetDscrSpec::Constant { dscr: 1.30 },
            SculptingConstraints {
                target_balloon: Some(usd(2_000_000.0)),
                max_debt: Some(usd(9_000_000.0)),
                ..Default::default()
            },
        );
        let res = sculpt_debt(&req, None).expect("valid max_debt Brent sculpting");
        assert_eq!(res.binding_constraint, SculptingBindingConstraint::MaxDebt);
        checks::close(res.sized_principal.amount(), 9_000_000.0, 1e-4);
        assert!(res.unconstrained_principal.amount() > 11_000_000.0);
        assert!(res.dscr_uplift_factor > 1.05);
        // Verify positive balloon broke degree-(-1) homogeneity so BrentSolver genuinely ran.
        assert!(
            (res.dscr_uplift_factor - res.unconstrained_principal.amount() / 9_000_000.0).abs()
                > 1e-2
        );
        checks::close(res.periods[39].closing_balance.amount(), 2_000_000.0, 1e-4);
        assert!(res.min_dscr >= 1.30 - 1e-5);
        res.schedule.validate().expect("valid sculpted schedule");
        drop(res);
        b.iter(|| {
            black_box(sculpt_debt(black_box(&req), None).expect("valid max_debt Brent sculpting"))
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("constrained_min_llcr_brent_10y_q", |b| {
        let base = fixtures::base_date();
        let market = fixtures::make_discount_market(base);
        let req = fixed_10y_q_request(
            base,
            TargetDscrSpec::Constant { dscr: 1.30 },
            SculptingConstraints {
                target_balloon: Some(usd(2_000_000.0)),
                min_llcr: Some(1.80),
                llcr_discount_curve_id: Some(CurveId::new("USD-OIS")),
                ..Default::default()
            },
        );
        let res = sculpt_debt(&req, Some(&market)).expect("valid min_llcr Brent sculpting");
        assert_eq!(res.binding_constraint, SculptingBindingConstraint::MinLlcr);
        checks::close(res.llcr.expect("realized llcr"), 1.80, 1e-5);
        assert!(res.sized_principal.amount() < res.unconstrained_principal.amount());
        assert!(res.dscr_uplift_factor > 1.05);
        assert!(
            (res.dscr_uplift_factor
                - res.unconstrained_principal.amount() / res.sized_principal.amount())
            .abs()
                > 1e-2
        );
        checks::close(res.periods[39].closing_balance.amount(), 2_000_000.0, 1e-4);
        assert!(res.min_dscr >= 1.30 - 1e-5);
        res.schedule.validate().expect("valid sculpted schedule");
        drop(res);
        b.iter(|| {
            black_box(
                sculpt_debt(black_box(&req), Some(black_box(&market)))
                    .expect("valid min_llcr Brent sculpting"),
            )
        });
    });

    group.throughput(Throughput::Elements(240));
    group.bench_function("to_table_20y_m", |b| {
        let base = fixtures::base_date();
        let req = fixed_20y_m_request(base);
        let res = sculpt_debt(&req, None).expect("valid fixed 20Y M sculpting");
        let table = res.to_table().expect("valid sculpted table");
        table.validate().expect("valid sculpted table");
        assert_eq!(table.row_count, 240);
        assert_eq!(table.columns.len(), 16);
        assert_eq!(table.columns[0].name, "accrual_start");
        assert_eq!(table.columns[10].name, "capitalized_interest");
        assert_eq!(table.columns[15].name, "currency");
        drop((table, req));
        b.iter(|| black_box(black_box(&res).to_table().expect("valid sculpted table")));
    });

    group.finish();
}

fn bench_fixings(c: &mut Criterion) {
    let mut group = c.benchmark_group("fixings");
    let old_date = Date::from_calendar_date(2025, Month::January, 15).expect("valid old_date");
    let new_date = Date::from_calendar_date(2025, Month::April, 15).expect("valid new_date");
    let expected_sofr_crossed = count_crossed_sofr_days(old_date, new_date);

    for (group_prefix, n_schedules) in [
        ("materialize_20_schedules", 20usize),
        ("materialize_100_schedules", 100usize),
    ] {
        group.throughput(Throughput::Elements(n_schedules as u64));
        for extra_history in [250usize, 2_500, 10_000] {
            let suffix = format!("extra_{extra_history}");
            group.bench_with_input(
                BenchmarkId::new(group_prefix, suffix),
                &extra_history,
                |b, &extra_history| {
                    let market = make_fixings_market(extra_history, None);
                    let schedules = make_fixings_portfolio(&market, old_date, n_schedules);
                    assert_eq!(schedules.len(), n_schedules);
                    let rolled = materialize_fixings(&market, &schedules, old_date, new_date)
                        .expect("valid materialize_fixings");
                    let rolled_sofr = rolled
                        .get_series("FIXING:USD-SOFR")
                        .expect("rolled SOFR series");
                    let rolled_3m = rolled
                        .get_series("FIXING:USD-SOFR-3M")
                        .expect("rolled 3M series");
                    assert!(expected_sofr_crossed >= 55);
                    assert_eq!(
                        rolled_sofr.observations().len(),
                        extra_history + expected_sofr_crossed
                    );
                    assert_eq!(rolled_3m.observations().len(), extra_history + 10);
                    checks::close(
                        rolled_sofr
                            .get_value_exact(old_date)
                            .expect("materialized Jan 15 SOFR fixing"),
                        0.045,
                        1e-3,
                    );
                    assert!(rolled_sofr.get_value_exact(new_date).is_err());
                    assert_eq!(
                        market
                            .get_series("FIXING:USD-SOFR")
                            .expect("source SOFR series")
                            .observations()
                            .len(),
                        extra_history
                    );
                    assert_eq!(rolled_sofr.currency(), Some(Currency::USD));
                    assert_eq!(rolled_sofr.interpolation(), SeriesInterpolation::Step);
                    drop(rolled);
                    b.iter(|| {
                        black_box(
                            materialize_fixings(
                                black_box(&market),
                                black_box(&schedules),
                                black_box(old_date),
                                black_box(new_date),
                            )
                            .expect("valid materialize_fixings"),
                        )
                    });
                },
            );
        }
    }

    group.throughput(Throughput::Elements(40));
    group.bench_function("project_fixings/10y_q_overnight_extra2500", |b| {
        let market = make_fixings_market(2_500, None);
        let schedule = CashFlowSchedule::builder()
            .principal(
                usd(1_000_000.0),
                old_date,
                fixtures::maturity_of(old_date, 10),
            )
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec::sofr(dec!(100)),
                coupon_type: CouponType::Cash,
                schedule: ScheduleParams::usd_sofr_swap(),
            })
            .build_as_of(&market, old_date)
            .expect("valid 10Y Q SOFR schedule");
        assert_eq!(schedule.coupons().count(), 40);
        assert!(schedule.get_meta().projected_fixings.len() > 2_400);
        let rolled =
            project_fixings(&market, &schedule, old_date, new_date).expect("valid project_fixings");
        let rolled_sofr = rolled
            .get_series("FIXING:USD-SOFR")
            .expect("rolled SOFR series");
        assert_eq!(
            rolled_sofr.observations().len(),
            2_500 + expected_sofr_crossed
        );
        checks::close(
            rolled_sofr
                .get_value_exact(old_date)
                .expect("projected Jan 15 SOFR"),
            0.045,
            1e-3,
        );
        checks::close(
            rolled_sofr
                .get_value_exact(
                    Date::from_calendar_date(2025, Month::April, 11).expect("valid Apr 11"),
                )
                .expect("projected Apr 11 SOFR"),
            0.045,
            1e-3,
        );
        assert!(rolled_sofr.get_value_exact(new_date).is_err());
        drop(rolled);
        b.iter(|| {
            black_box(
                project_fixings(
                    black_box(&market),
                    black_box(&schedule),
                    black_box(old_date),
                    black_box(new_date),
                )
                .expect("valid project_fixings"),
            )
        });
    });

    group.throughput(Throughput::Elements(expected_sofr_crossed as u64));
    group.bench_function(
        "project_fixing_observations/10y_q_overnight_overwrite_extra2500",
        |b| {
            let clean_market = make_fixings_market(2_500, None);
            let schedule = CashFlowSchedule::builder()
                .principal(
                    usd(1_000_000.0),
                    old_date,
                    fixtures::maturity_of(old_date, 10),
                )
                .floating_cf(FloatingCouponSpec {
                    rate_spec: FloatingRateSpec::sofr(dec!(100)),
                    coupon_type: CouponType::Cash,
                    schedule: ScheduleParams::usd_sofr_swap(),
                })
                .build_as_of(&clean_market, old_date)
                .expect("valid 10Y Q SOFR schedule");
            let observations = schedule.get_meta().projected_fixings.clone();
            let stale_market = make_fixings_market(2_500, Some((old_date, 0.99)));
            assert_eq!(
                stale_market
                    .get_series("FIXING:USD-SOFR")
                    .expect("stale SOFR series")
                    .observations()
                    .len(),
                2_501
            );
            let rolled =
                project_fixing_observations(&stale_market, &observations, old_date, new_date)
                    .expect("valid project_fixing_observations");
            let rolled_sofr = rolled
                .get_series("FIXING:USD-SOFR")
                .expect("rolled SOFR series");
            checks::close(
                rolled_sofr
                    .get_value_exact(old_date)
                    .expect("overwritten Jan 15 SOFR"),
                0.045,
                1e-3,
            );
            assert_eq!(
                rolled_sofr.observations().len(),
                2_500 + expected_sofr_crossed
            );
            drop((rolled, schedule, clean_market));
            b.iter(|| {
                black_box(
                    project_fixing_observations(
                        black_box(&stale_market),
                        black_box(&observations),
                        black_box(old_date),
                        black_box(new_date),
                    )
                    .expect("valid project_fixing_observations"),
                )
            });
        },
    );

    group.finish();
}

fn bench_replay(c: &mut Criterion) {
    let mut group = c.benchmark_group("replay");
    let q_start = Date::from_calendar_date(2025, Month::January, 15).expect("valid q_start");
    let q_end = Date::from_calendar_date(2025, Month::April, 15).expect("valid q_end");
    let sa_end = Date::from_calendar_date(2025, Month::July, 15).expect("valid sa_end");
    let daily_bounds = OvernightRateConstraints {
        application: OvernightIndexConstraintApplication::Daily,
        index_floor_bp: Some(400.0),
        index_cap_bp: Some(550.0),
    };
    let checkpoints: [Date; 10] =
        std::array::from_fn(|k| q_start + time::Duration::days(((k + 1) * 9) as i64));

    let compile_cases = [
        (
            "q_arrears_lb0",
            q_end,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        ),
        (
            "q_shift2",
            q_end,
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        ),
        (
            "q_cutoff2",
            q_end,
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        ),
        ("q_simple_avg", q_end, FloatingLegCompounding::SimpleAverage),
        (
            "sa_arrears_lb0",
            sa_end,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        ),
        (
            "sa_shift2",
            sa_end,
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        ),
    ];

    for (label, period_end, method) in compile_cases {
        let expected_obs = overnight_expected_obs_count(q_start, period_end, method);
        group.throughput(Throughput::Elements(expected_obs as u64));
        group.bench_with_input(
            BenchmarkId::new("overnight_compile", label),
            &(period_end, method),
            |b, &(period_end, method)| {
                let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
                let preflight =
                    OvernightObservationSchedule::compile(q_start, period_end, method, usny)
                        .expect("valid overnight compile");
                let obs = preflight.observations();
                assert_eq!(obs.len(), expected_obs);
                assert!(obs.len() >= if period_end == q_end { 58 } else { 120 });
                assert!(obs.windows(2).all(|w| w[0].weight_end == w[1].weight_start));
                let expected_weight_days = match method {
                    FloatingLegCompounding::CompoundedWithObservationShift { shift_days } => {
                        let shift = i32::try_from(shift_days).expect("shift fits i32");
                        let s = q_start
                            .add_business_days(-shift, usny)
                            .expect("shifted start");
                        let e = period_end
                            .add_business_days(-shift, usny)
                            .expect("shifted end");
                        u32::try_from((e - s).whole_days()).expect("positive weight days")
                    }
                    _ => u32::try_from((period_end - q_start).whole_days())
                        .expect("positive weight days"),
                };
                let weight_sum: u32 = obs.iter().map(|s| s.weight_days).sum();
                assert_eq!(weight_sum, expected_weight_days);
                if matches!(
                    method,
                    FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 }
                ) {
                    let frozen = obs[obs.len() - 3].observation_date;
                    assert_eq!(obs[obs.len() - 2].observation_date, frozen);
                    assert_eq!(obs[obs.len() - 1].observation_date, frozen);
                }
                drop(preflight);
                b.iter(|| {
                    black_box(
                        OvernightObservationSchedule::compile(
                            black_box(q_start),
                            black_box(period_end),
                            black_box(method),
                            black_box(usny),
                        )
                        .expect("valid overnight compile"),
                    )
                });
            },
        );
    }

    for (label, method) in [
        (
            "q_arrears_lb0",
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        ),
        (
            "q_shift2",
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        ),
        (
            "q_cutoff2",
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        ),
        ("q_simple_avg", FloatingLegCompounding::SimpleAverage),
    ] {
        let expected_obs = overnight_expected_obs_count(q_start, q_end, method);
        group.throughput(Throughput::Elements(expected_obs as u64));
        group.bench_with_input(
            BenchmarkId::new("overnight_replay", label),
            &method,
            |b, &method| {
                let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
                let schedule = OvernightObservationSchedule::compile(q_start, q_end, method, usny)
                    .expect("valid overnight schedule");
                let expected_weight_days: u32 =
                    schedule.observations().iter().map(|s| s.weight_days).sum();
                let mut pre_acc = schedule
                    .accumulator(360.0, daily_bounds)
                    .expect("valid accumulator");
                let preflight = schedule
                    .advance(&mut pre_acc, q_end, simulated_overnight_rate)
                    .expect("valid overnight replay");
                assert_eq!(preflight.weight_days, expected_weight_days);
                assert!(preflight.projected_rate.is_finite());
                assert!(preflight.constrained_rate.is_finite());
                assert!((preflight.constrained_rate - preflight.projected_rate).abs() > 1e-5);
                assert!((0.04..=0.056).contains(&preflight.constrained_rate));
                b.iter(|| {
                    let mut acc = black_box(&schedule)
                        .accumulator(black_box(360.0), black_box(daily_bounds))
                        .expect("valid accumulator");
                    black_box(
                        black_box(&schedule)
                            .advance(&mut acc, black_box(q_end), simulated_overnight_rate)
                            .expect("valid overnight replay"),
                    )
                });
            },
        );
    }

    group.throughput(Throughput::Elements(10));
    for (label, method) in [
        (
            "q_arrears_lb0",
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        ),
        (
            "q_shift2",
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        ),
    ] {
        group.bench_with_input(
            BenchmarkId::new("overnight_advance_10cp", label),
            &method,
            |b, &method| {
                let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
                let schedule = OvernightObservationSchedule::compile(q_start, q_end, method, usny)
                    .expect("valid overnight schedule");
                let mut one_acc = schedule
                    .accumulator(360.0, daily_bounds)
                    .expect("valid accumulator");
                let one_shot = schedule
                    .advance(&mut one_acc, q_end, simulated_overnight_rate)
                    .expect("valid one-shot replay");
                let mut acc = schedule
                    .accumulator(360.0, daily_bounds)
                    .expect("valid accumulator");
                let mut last = None;
                for &cp in &checkpoints {
                    last = Some(
                        schedule
                            .advance(&mut acc, cp, simulated_overnight_rate)
                            .expect("valid checkpoint advance"),
                    );
                }
                let final_replay = last.expect("non-empty checkpoints");
                assert_eq!(final_replay.weight_days, one_shot.weight_days);
                checks::close(final_replay.projected_rate, one_shot.projected_rate, 1e-12);
                checks::close(
                    final_replay.constrained_rate,
                    one_shot.constrained_rate,
                    1e-12,
                );
                drop((final_replay, acc, one_shot));
                b.iter(|| {
                    let mut acc = black_box(&schedule)
                        .accumulator(black_box(360.0), black_box(daily_bounds))
                        .expect("valid accumulator");
                    let mut last = None;
                    for &cp in black_box(&checkpoints) {
                        last = Some(
                            black_box(&schedule)
                                .advance(&mut acc, black_box(cp), simulated_overnight_rate)
                                .expect("valid checkpoint advance"),
                        );
                    }
                    black_box(last.expect("final checkpoint replay"))
                });
            },
        );
    }

    group.throughput(Throughput::Elements(20));
    group.bench_function("registered_index_schedule/usd_sofr_5y_q_usny", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 5);
        let curve_base = base + time::Duration::days(-45);
        let curve = ForwardCurve::builder("USD-SOFR")
            .base_date(curve_base)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (10.0, (-0.045_f64 * 10.0).exp()),
                (40.0, (-0.045_f64 * 40.0).exp()),
            ])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("valid USD-SOFR curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert USD-SOFR curve");
        let build = |market: &MarketContext| {
            CashFlowSchedule::builder()
                .principal(usd(1_000_000.0), base, maturity)
                .floating_cf(FloatingCouponSpec {
                    rate_spec: FloatingRateSpec::sofr(dec!(100)),
                    coupon_type: CouponType::Cash,
                    schedule: ScheduleParams::usd_sofr_swap(),
                })
                .build(Some(market))
                .expect("valid USD-SOFR 5Y schedule")
        };
        let preflight = build(&market);
        preflight.validate().expect("valid USD-SOFR schedule");
        assert_eq!(preflight.get_flows().len(), 22);
        assert_eq!(preflight.coupons().count(), 20);
        assert!(preflight.get_meta().projected_fixings.len() > 1_200);
        assert!(
            preflight
                .get_meta()
                .projected_fixings
                .iter()
                .all(|f| f.series_id == "FIXING:USD-SOFR")
        );
        for coupon in preflight.coupons() {
            let accrual = coupon.get_accrual().as_ref().expect("SOFR accrual");
            assert!(coupon.get_date() > accrual.get_end());
            let rate = coupon.get_rate().expect("SOFR rate");
            assert!((0.054..=0.058).contains(&rate));
        }
        drop(preflight);
        b.iter(|| black_box(build(black_box(&market))));
    });

    group.throughput(Throughput::Elements(20));
    group.bench_function(
        "registered_index_schedule/eur_euribor_3m_5y_q_target2",
        |b| {
            let base = fixtures::base_date();
            let maturity = fixtures::maturity_of(base, 5);
            let curve_base = base + time::Duration::days(-45);
            let curve = ForwardCurve::builder("EUR-EURIBOR-3M")
                .base_date(curve_base)
                .day_count(DayCount::Act360)
                .index_tenor(Tenor::quarterly())
                .knots([
                    (0.0, 1.0),
                    (10.0, (-0.032_f64 * 10.0).exp()),
                    (40.0, (-0.032_f64 * 40.0).exp()),
                ])
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .expect("valid EUR-EURIBOR-3M curve");
            let market = MarketContext::new()
                .insert(curve)
                .expect("insert EUR-EURIBOR-3M curve");
            let eur_schedule = ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "target2".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: true,
                roll_rule: RollRule::None,
            };
            let build = |market: &MarketContext, schedule: &ScheduleParams| {
                CashFlowSchedule::builder()
                    .principal(
                        Money::new(1_000_000.0, Currency::EUR).expect("valid EUR notional"),
                        base,
                        maturity,
                    )
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: FloatingRateSpec::euribor_3m(dec!(100)),
                        coupon_type: CouponType::Cash,
                        schedule: schedule.clone(),
                    })
                    .build(Some(market))
                    .expect("valid EUR-EURIBOR-3M 5Y schedule")
            };
            let preflight = build(&market, &eur_schedule);
            preflight.validate().expect("valid EURIBOR schedule");
            assert_eq!(preflight.get_flows().len(), 22);
            assert_eq!(preflight.coupons().count(), 20);
            assert!(
                preflight
                    .get_flows()
                    .iter()
                    .all(|f| f.get_amount().currency() == Currency::EUR)
            );
            assert_eq!(preflight.get_meta().projected_fixings.len(), 20);
            assert!(
                preflight
                    .get_meta()
                    .projected_fixings
                    .iter()
                    .all(|f| f.series_id == "FIXING:EUR-EURIBOR-3M")
            );
            for coupon in preflight.coupons() {
                let accrual = coupon.get_accrual().as_ref().expect("EURIBOR accrual");
                assert!(coupon.get_reset_date().expect("EURIBOR reset") < accrual.get_start());
                let rate = coupon.get_rate().expect("EURIBOR rate");
                assert!((0.041..=0.044).contains(&rate));
            }
            drop(preflight);
            b.iter(|| black_box(build(black_box(&market), black_box(&eur_schedule))));
        },
    );

    group.throughput(Throughput::Elements(290));
    group.bench_function(
        "registered_index_lookups/euribor_40_resets_and_sofr_250_pubs",
        |b| {
            let base = fixtures::base_date();
            let target2 = calendar_by_id_strict("target2").expect("valid target2 calendar");
            let sofr = calendar_by_id_strict("sofr").expect("valid sofr calendar");
            let eur_curve = ForwardCurve::builder("EUR-EURIBOR-3M")
                .base_date(base + time::Duration::days(-45))
                .day_count(DayCount::Act360)
                .index_tenor(Tenor::quarterly())
                .knots([(0.0, 1.0), (15.0, (-0.032_f64 * 15.0).exp())])
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .expect("valid EUR curve");
            let quarter_periods: Vec<(Date, Date, f64)> = (0..40_i32)
                .map(|i| {
                    let s = base.add_months(i * 3).expect("quarter start");
                    let e = base.add_months((i + 1) * 3).expect("quarter end");
                    (s, e, (e - s).whole_days() as f64 / 360.0)
                })
                .collect();
            let mut sofr_days = Vec::with_capacity(250);
            let mut d = base;
            while sofr_days.len() < 250 {
                if sofr.is_business_day(d).expect("valid sofr date") {
                    sofr_days.push(d);
                }
                d += time::Duration::days(1);
            }
            for &(s, e, yf) in &quarter_periods {
                let reset = term_reset_date(
                    "EUR-EURIBOR-3M",
                    s,
                    2,
                    Some(BusinessDayConvention::ModifiedFollowing),
                    Some("target2"),
                )
                .expect("valid EURIBOR reset");
                assert!(reset < s);
                validate_projection_tenor("EUR-EURIBOR-3M", Some(Tenor::quarterly()), &eur_curve)
                    .expect("valid EURIBOR projection tenor");
                let (iv_start, iv_end, alpha) = term_index_interval(
                    "EUR-EURIBOR-3M",
                    Some(Tenor::quarterly()),
                    Some(DayCount::Act360),
                    reset,
                    (s, e, yf),
                    target2,
                )
                .expect("valid EURIBOR interval");
                assert!(iv_start < iv_end);
                assert!((0.20..=0.30).contains(&alpha));
            }
            for &value_date in &sofr_days {
                let pub_date =
                    rate_publication_date("USD-SOFR", value_date).expect("valid SOFR pub date");
                assert!(pub_date > value_date);
            }
            b.iter(|| {
                let mut acc_alpha = 0.0;
                for &(s, e, yf) in black_box(&quarter_periods) {
                    let reset = term_reset_date(
                        "EUR-EURIBOR-3M",
                        s,
                        2,
                        Some(BusinessDayConvention::ModifiedFollowing),
                        Some("target2"),
                    )
                    .expect("valid EURIBOR reset");
                    validate_projection_tenor(
                        "EUR-EURIBOR-3M",
                        Some(Tenor::quarterly()),
                        black_box(&eur_curve),
                    )
                    .expect("valid EURIBOR projection tenor");
                    let (_, _, alpha) = term_index_interval(
                        "EUR-EURIBOR-3M",
                        Some(Tenor::quarterly()),
                        Some(DayCount::Act360),
                        reset,
                        (s, e, yf),
                        black_box(target2),
                    )
                    .expect("valid EURIBOR interval");
                    acc_alpha += alpha;
                }
                let mut pub_days = 0_i64;
                for &value_date in black_box(&sofr_days) {
                    let pub_date =
                        rate_publication_date("USD-SOFR", value_date).expect("valid SOFR pub date");
                    pub_days += (pub_date - value_date).whole_days();
                }
                black_box((acc_alpha, pub_days))
            });
        },
    );

    group.throughput(Throughput::Elements(1));
    group.bench_function("compiled_floating_coupon/term_lifecycle", |b| {
        let reset_date =
            Date::from_calendar_date(2025, Month::January, 13).expect("valid reset_date");
        let mid_date = Date::from_calendar_date(2025, Month::March, 1).expect("valid mid_date");
        let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
            FloatingCouponPeriod {
                accrual_start: q_start,
                accrual_end: q_end,
                payment_date: q_end,
                day_count: DayCount::Act360,
                day_count_context: DayCountContext::default(),
                accrual_factor: 0.25,
            },
            FloatingCouponEconomics {
                cash_fraction: 0.75,
                pik_fraction: 0.25,
                rate_params: FloatingRateParams {
                    spread_bp: 100.0,
                    ..Default::default()
                },
            },
            FloatingRateObservation::Term { reset_date },
            Vec::new(),
        )
        .expect("valid compiled term coupon");
        let mut state = FloatingCouponReplayState::default();
        coupon
            .observe_term(&mut state, 0.045)
            .expect("valid term observation");
        coupon
            .capture_notional(&mut state, 1_000_000.0)
            .expect("valid notional capture");
        let mid_accrued = coupon
            .accrued_amount(&state, mid_date)
            .expect("valid mid accrued");
        let settlement = coupon.settle(&state).expect("valid term settlement");
        checks::close(settlement.all_in_rate, 0.055, 1e-12);
        checks::close(settlement.total_amount, 13_750.0, 1e-9);
        checks::close(
            settlement.cash_amount + settlement.pik_amount,
            settlement.total_amount,
            1e-12,
        );
        checks::close(mid_accrued, 6_875.0, 1e-9);
        drop((settlement, state));
        b.iter(|| {
            let mut state = FloatingCouponReplayState::default();
            black_box(&coupon)
                .observe_term(&mut state, black_box(0.045))
                .expect("valid term observation");
            black_box(&coupon)
                .capture_notional(&mut state, black_box(1_000_000.0))
                .expect("valid notional capture");
            let mid = black_box(&coupon)
                .accrued_amount(&state, black_box(mid_date))
                .expect("valid mid accrued");
            let settled = black_box(&coupon)
                .settle(&state)
                .expect("valid term settlement");
            black_box((mid, settled))
        });
    });

    group.throughput(Throughput::Elements(10));
    group.bench_function("compiled_floating_coupon/overnight_10cp_lifecycle", |b| {
        let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
        let method = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 };
        let schedule = OvernightObservationSchedule::compile(q_start, q_end, method, usny)
            .expect("valid overnight schedule");
        let mut one_acc = schedule
            .accumulator(360.0, daily_bounds)
            .expect("valid accumulator");
        let one_shot = schedule
            .advance(&mut one_acc, q_end, simulated_overnight_rate)
            .expect("valid one-shot replay");
        let coupon = CompiledFloatingCoupon::compile_with_nominal_dates(
            FloatingCouponPeriod {
                accrual_start: q_start,
                accrual_end: q_end,
                payment_date: q_end,
                day_count: DayCount::Act360,
                day_count_context: DayCountContext::default(),
                accrual_factor: 0.25,
            },
            FloatingCouponEconomics {
                cash_fraction: 0.75,
                pik_fraction: 0.25,
                rate_params: FloatingRateParams {
                    spread_bp: 100.0,
                    index_floor_bp: daily_bounds.index_floor_bp,
                    index_cap_bp: daily_bounds.index_cap_bp,
                    ..Default::default()
                },
            },
            FloatingRateObservation::Overnight {
                schedule,
                day_count_basis: 360.0,
                constraints: daily_bounds,
            },
            Vec::new(),
        )
        .expect("valid compiled overnight coupon");
        let mut state = FloatingCouponReplayState::default();
        coupon
            .capture_notional(&mut state, 1_000_000.0)
            .expect("valid notional capture");
        let mut prev_accrued = 0.0;
        for &cp in &checkpoints[..9] {
            coupon
                .advance_overnight(&mut state, cp, simulated_overnight_rate)
                .expect("valid overnight advance");
            let accrued = coupon
                .accrued_amount(&state, cp)
                .expect("valid interior accrued");
            assert!(accrued > prev_accrued);
            prev_accrued = accrued;
        }
        coupon
            .advance_overnight(&mut state, q_end, simulated_overnight_rate)
            .expect("valid final overnight advance");
        checks::close(
            coupon
                .accrued_amount(&state, q_end)
                .expect("valid terminal accrued"),
            0.0,
            0.0,
        );
        let settlement = coupon.settle(&state).expect("valid overnight settlement");
        let expected_all_in = one_shot.constrained_rate + 0.01;
        let expected_total = 1_000_000.0 * expected_all_in * 0.25;
        checks::close(settlement.all_in_rate, expected_all_in, 1e-12);
        checks::close(settlement.total_amount, expected_total, 1e-10);
        checks::close(
            settlement.cash_amount + settlement.pik_amount,
            settlement.total_amount,
            1e-12,
        );
        drop((settlement, state, one_shot));
        b.iter(|| {
            let mut state = FloatingCouponReplayState::default();
            black_box(&coupon)
                .capture_notional(&mut state, black_box(1_000_000.0))
                .expect("valid notional capture");
            let mut accrued_sum = 0.0;
            for &cp in black_box(&checkpoints[..9]) {
                black_box(&coupon)
                    .advance_overnight(&mut state, black_box(cp), simulated_overnight_rate)
                    .expect("valid overnight advance");
                accrued_sum += black_box(&coupon)
                    .accrued_amount(&state, black_box(cp))
                    .expect("valid interior accrued");
            }
            black_box(&coupon)
                .advance_overnight(&mut state, black_box(q_end), simulated_overnight_rate)
                .expect("valid final overnight advance");
            let settled = black_box(&coupon)
                .settle(&state)
                .expect("valid overnight settlement");
            black_box((accrued_sum, settled))
        });
    });

    group.finish();
}

fn bench_credit_calculators(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_calculators");
    group.throughput(Throughput::Elements(360));

    group.bench_function("prepayment_smm_360m/constant", |b| {
        let spec = PrepaymentModelSpec::constant_cpr(0.06);
        let mut sum = 0.0;
        for m in 1..=360_u32 {
            sum += spec.smm(m).expect("valid constant smm");
        }
        checks::close(
            sum,
            360.0 * annual_to_monthly(0.06).expect("valid monthly conversion"),
            1e-12,
        );
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec)
                    .smm(black_box(m))
                    .expect("valid constant smm");
            }
            black_box(acc)
        });
    });

    group.bench_function("prepayment_smm_360m/psa_150", |b| {
        let spec = PrepaymentModelSpec::psa(1.5);
        assert!(spec.smm(1).expect("m1") < spec.smm(30).expect("m30"));
        checks::close(
            monthly_to_annual(spec.smm(30).expect("m30")).expect("annualized"),
            0.09,
            1e-12,
        );
        checks::close(
            spec.smm(30).expect("m30"),
            spec.smm(360).expect("m360"),
            1e-15,
        );
        let sum: f64 = (1..=360_u32).map(|m| spec.smm(m).expect("psa smm")).sum();
        assert!(sum.is_finite() && sum > 0.0);
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec).smm(black_box(m)).expect("valid psa smm");
            }
            black_box(acc)
        });
    });

    group.bench_function("prepayment_smm_360m/cmbs_lockout_60", |b| {
        let spec = PrepaymentModelSpec::cmbs_with_lockout(60, 0.10);
        checks::close(spec.smm(60).expect("lockout"), 0.0, 0.0);
        assert!(spec.smm(61).expect("post-lockout") > 0.0);
        let sum: f64 = (1..=360_u32).map(|m| spec.smm(m).expect("cmbs smm")).sum();
        checks::close(
            sum,
            300.0 * annual_to_monthly(0.10).expect("valid monthly conversion"),
            1e-12,
        );
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec).smm(black_box(m)).expect("valid cmbs smm");
            }
            black_box(acc)
        });
    });

    group.bench_function("prepayment_smm_360m/abs", |b| {
        let spec = PrepaymentModelSpec::abs(0.0025);
        checks::close(spec.smm(1).expect("m1"), 0.0025, 1e-15);
        checks::close(
            spec.smm(360).expect("m360"),
            0.0025 / (1.0 - 0.0025 * 359.0),
            1e-12,
        );
        let mut prev = 0.0;
        for m in 1..=360_u32 {
            let cur = spec.smm(m).expect("abs smm");
            assert!(cur > prev);
            prev = cur;
        }
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec).smm(black_box(m)).expect("valid abs smm");
            }
            black_box(acc)
        });
    });

    group.bench_function("prepayment_smm_360m/vector_360", |b| {
        let cpr_360: Vec<f64> = (1..=360_u32)
            .map(|m| 0.02 + 0.08 * (f64::from(m.min(60)) / 60.0))
            .collect();
        let spec = PrepaymentModelSpec::vector(cpr_360);
        checks::close(
            monthly_to_annual(spec.smm(60).expect("m60")).expect("annualized"),
            0.10,
            1e-12,
        );
        checks::close(
            spec.smm(60).expect("m60"),
            spec.smm(360).expect("m360"),
            1e-15,
        );
        let sum: f64 = (1..=360_u32)
            .map(|m| spec.smm(m).expect("vector smm"))
            .sum();
        assert!(sum.is_finite() && sum > 0.0);
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec)
                    .smm(black_box(m))
                    .expect("valid vector smm");
            }
            black_box(acc)
        });
    });

    group.bench_function("default_mdr_360m/constant", |b| {
        let spec = DefaultModelSpec::constant_cdr(0.02);
        let sum: f64 = (1..=360_u32)
            .map(|m| spec.mdr(m).expect("constant mdr"))
            .sum();
        checks::close(
            sum,
            360.0 * annual_to_monthly(0.02).expect("valid monthly conversion"),
            1e-12,
        );
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec)
                    .mdr(black_box(m))
                    .expect("valid constant mdr");
            }
            black_box(acc)
        });
    });

    group.bench_function("default_mdr_360m/sda_150", |b| {
        let spec = DefaultModelSpec::sda(1.5);
        checks::close(
            monthly_to_annual(spec.mdr(30).expect("m30")).expect("annualized"),
            0.009,
            1e-12,
        );
        checks::close(
            monthly_to_annual(spec.mdr(120).expect("m120")).expect("annualized"),
            0.00045,
            1e-12,
        );
        assert!(spec.mdr(30).expect("m30") > spec.mdr(120).expect("m120"));
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec).mdr(black_box(m)).expect("valid sda mdr");
            }
            black_box(acc)
        });
    });

    group.bench_function("default_mdr_360m/vector_360", |b| {
        let cdr_360: Vec<f64> = (1..=360_u32)
            .map(|m| 0.005 + 0.025 * (f64::from(m.min(48)) / 48.0))
            .collect();
        let spec = DefaultModelSpec::vector(cdr_360);
        checks::close(
            monthly_to_annual(spec.mdr(48).expect("m48")).expect("annualized"),
            0.03,
            1e-12,
        );
        checks::close(
            spec.mdr(48).expect("m48"),
            spec.mdr(360).expect("m360"),
            1e-15,
        );
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec)
                    .mdr(black_box(m))
                    .expect("valid vector mdr");
            }
            black_box(acc)
        });
    });

    group.bench_function("default_mdr_360m/cumulative_loss_360", |b| {
        let cum_loss_360: Vec<f64> = (1..=360_u32)
            .map(|m| 4.0 * (f64::from(m) / 360.0).powf(0.85))
            .collect();
        let spec = DefaultModelSpec::cumulative_loss(cum_loss_360, 0.50);
        let mut surv = 1.0;
        for m in 1..=360_u32 {
            let r = spec.mdr(m).expect("valid cumulative_loss mdr");
            surv *= 1.0 - r;
        }
        checks::close(1.0 - surv, 0.08, 1e-10);
        b.iter(|| {
            let mut surv = 1.0;
            for m in 1..=360_u32 {
                let r = black_box(&spec)
                    .mdr(black_box(m))
                    .expect("valid cumulative_loss mdr");
                surv *= 1.0 - r;
            }
            black_box(surv)
        });
    });

    group.bench_function("default_mdr_360m/timing_30y", |b| {
        let spec = DefaultModelSpec::timing(0.08, TIMING_WEIGHTS_30Y.to_vec());
        let mut surv = 1.0;
        for m in 1..=360_u32 {
            let r = spec.mdr(m).expect("valid timing mdr");
            surv *= 1.0 - r;
        }
        checks::close(1.0 - surv, 0.08, 1e-12);
        b.iter(|| {
            let mut surv = 1.0;
            for m in 1..=360_u32 {
                let r = black_box(&spec)
                    .mdr(black_box(m))
                    .expect("valid timing mdr");
                surv *= 1.0 - r;
            }
            black_box(surv)
        });
    });

    group.bench_function("default_mdr_with_survival_360m/cumulative_loss_360", |b| {
        let cum_loss_360: Vec<f64> = (1..=360_u32)
            .map(|m| 4.0 * (f64::from(m) / 360.0).powf(0.85))
            .collect();
        let spec = DefaultModelSpec::cumulative_loss(cum_loss_360, 0.50);
        let mut surv_direct = 1.0;
        let mut surv_tracked = 1.0;
        for m in 1..=360_u32 {
            let r_direct = spec.mdr(m).expect("direct mdr");
            let r_tracked = spec
                .mdr_with_survival(m, surv_tracked)
                .expect("tracked mdr");
            checks::close(r_tracked, r_direct, 1e-10);
            surv_direct *= 1.0 - r_direct;
            surv_tracked *= 1.0 - r_tracked;
        }
        checks::close(1.0 - surv_tracked, 0.08, 1e-10);
        checks::close(surv_tracked, surv_direct, 1e-10);
        b.iter(|| {
            let mut surv = 1.0;
            for m in 1..=360_u32 {
                let r = black_box(&spec)
                    .mdr_with_survival(black_box(m), black_box(surv))
                    .expect("valid cumulative_loss mdr_with_survival");
                surv *= 1.0 - r;
            }
            black_box(surv)
        });
    });

    group.bench_function("default_mdr_with_survival_360m/timing_30y", |b| {
        let spec = DefaultModelSpec::timing(0.08, TIMING_WEIGHTS_30Y.to_vec());
        let mut surv_direct = 1.0;
        let mut surv_tracked = 1.0;
        for m in 1..=360_u32 {
            let r_direct = spec.mdr(m).expect("direct timing mdr");
            let r_tracked = spec
                .mdr_with_survival(m, surv_tracked)
                .expect("tracked timing mdr");
            checks::close(r_tracked, r_direct, 1e-12);
            surv_direct *= 1.0 - r_direct;
            surv_tracked *= 1.0 - r_tracked;
        }
        checks::close(1.0 - surv_tracked, 0.08, 1e-12);
        checks::close(surv_tracked, surv_direct, 1e-12);
        b.iter(|| {
            let mut surv = 1.0;
            for m in 1..=360_u32 {
                let r = black_box(&spec)
                    .mdr_with_survival(black_box(m), black_box(surv))
                    .expect("valid timing mdr_with_survival");
                surv *= 1.0 - r;
            }
            black_box(surv)
        });
    });

    group.bench_function("recovery_rate_360m/flat", |b| {
        let spec = RecoveryModelSpec::with_lag(0.40, 12);
        let sum: f64 = (1..=360_u32)
            .map(|m| spec.recovery_rate(m).expect("flat recovery"))
            .sum();
        checks::close(sum, 144.0, 1e-12);
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec)
                    .recovery_rate(black_box(m))
                    .expect("valid flat recovery");
            }
            black_box(acc)
        });
    });

    group.bench_function("recovery_rate_360m/severity_vector_360", |b| {
        let severity_vec_360: Vec<f64> = (1..=360_u32)
            .map(|m| 0.50 + 0.15 * (f64::from(m.min(120)) / 120.0))
            .collect();
        let expected_sum: f64 = severity_vec_360.iter().map(|s| 1.0 - s).sum();
        let spec = RecoveryModelSpec::with_lag(0.40, 12).with_severity_vector(severity_vec_360);
        checks::close(spec.recovery_rate(120).expect("m120"), 0.35, 1e-12);
        checks::close(spec.recovery_rate(360).expect("m360"), 0.35, 1e-12);
        let sum: f64 = (1..=360_u32)
            .map(|m| spec.recovery_rate(m).expect("vector recovery"))
            .sum();
        checks::close(sum, expected_sum, 1e-10);
        b.iter(|| {
            let mut acc = 0.0;
            for m in 1..=360_u32 {
                acc += black_box(&spec)
                    .recovery_rate(black_box(m))
                    .expect("valid vector recovery");
            }
            black_box(acc)
        });
    });

    group.bench_function("rate_conversions_360m/annual_to_monthly", |b| {
        let rates: Vec<f64> = (0..360).map(|i| 0.005 + 0.0005 * i as f64).collect();
        let mut sum = 0.0;
        for &r in &rates {
            let m = annual_to_monthly(r).expect("valid annual_to_monthly");
            checks::close(monthly_to_annual(m).expect("valid roundtrip"), r, 1e-12);
            sum += m;
        }
        assert!(sum.is_finite() && sum > 0.0);
        b.iter(|| {
            let mut acc = 0.0;
            for &r in black_box(&rates) {
                acc += annual_to_monthly(black_box(r)).expect("valid annual_to_monthly");
            }
            black_box(acc)
        });
    });

    group.bench_function("fee_tiers_360m/evaluate_fee_tiers", |b| {
        let tiers = [
            FeeTier {
                threshold: dec!(0.00),
                bp: dec!(15),
            },
            FeeTier {
                threshold: dec!(0.25),
                bp: dec!(25),
            },
            FeeTier {
                threshold: dec!(0.50),
                bp: dec!(35),
            },
            FeeTier {
                threshold: dec!(0.75),
                bp: dec!(50),
            },
            FeeTier {
                threshold: dec!(0.90),
                bp: dec!(75),
            },
        ];
        let utils: Vec<Decimal> = (0..360)
            .map(|i| Decimal::new((i % 101) as i64, 2))
            .collect();
        assert_eq!(
            evaluate_fee_tiers(&tiers, dec!(0.00)).expect("u0"),
            dec!(15)
        );
        assert_eq!(
            evaluate_fee_tiers(&tiers, dec!(0.95)).expect("u95"),
            dec!(75)
        );
        let expected_total: Decimal = utils
            .iter()
            .map(|&u| {
                if u >= dec!(0.90) {
                    dec!(75)
                } else if u >= dec!(0.75) {
                    dec!(50)
                } else if u >= dec!(0.50) {
                    dec!(35)
                } else if u >= dec!(0.25) {
                    dec!(25)
                } else {
                    dec!(15)
                }
            })
            .sum();
        let actual_total: Decimal = utils
            .iter()
            .map(|&u| evaluate_fee_tiers(&tiers, u).expect("valid fee tier"))
            .sum();
        assert_eq!(actual_total, expected_total);
        b.iter(|| {
            let mut total = Decimal::ZERO;
            for &u in black_box(&utils) {
                total +=
                    evaluate_fee_tiers(black_box(&tiers), black_box(u)).expect("valid fee tier");
            }
            black_box(total)
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_sculpting,
    bench_fixings,
    bench_replay,
    bench_credit_calculators,
);
criterion_main!(benches);
