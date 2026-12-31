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
    BuildPeriodsParams, CashFlowSchedule, CompiledFloatingCoupon, CouponType, DefaultModelSpec,
    FeeTier, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightObservationSlice,
    OvernightRateConstraints, OvernightRateSource, PrepaymentModelSpec, RateSpec,
    RecoveryModelSpec, ScheduleParams, TermObservation, annual_to_monthly, build_single_period,
    evaluate_fee_tiers, monthly_to_annual, rate_publication_date, term_index_interval,
    term_reset_date, validate_projection_tenor,
};
use finstack_quant_cashflows::fixings::roll_fixings;
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor, calendar_by_id_strict,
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

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::ShortFront,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

fn sofr_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

const TIMING_WEIGHTS_30Y: [f64; 30] = [
    2.0, 5.0, 8.0, 10.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, // Y1-Y10 = 70.0
    4.5, 4.0, 3.5, 3.0, 2.5, 2.0, 1.5, 1.5, 1.0, 1.0, // Y11-Y20 = 24.5
    0.8, 0.8, 0.7, 0.7, 0.6, 0.6, 0.5, 0.5, 0.4, 0.4, // Y21-Y30 = 5.5
];

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid USD money")
}

/// Quarterly SOFR leg paid two business days after each adjusted accrual end.
fn quarterly_sofr_schedule() -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        calendar_id: Some("usny".into()),
        payment_lag_days: 2,
        adjust_accrual_dates: true,
        ..quarterly_act360().get_input()
    })
    .expect("valid schedule conventions")
}

fn sculpt_schedule(frequency: Tenor, day_count: DayCount) -> ScheduleParams {
    ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
        frequency,
        day_count,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: finstack_quant_core::dates::GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("valid schedule conventions")
}

fn periodic_cfads(
    base: Date,
    count: usize,
    step_months: i32,
    amounts: [f64; 4],
) -> Vec<(Date, Money)> {
    (1..=count)
        .zip(amounts.into_iter().cycle())
        .map(|(i, amount)| {
            let date = base
                .add_months(i as i32 * step_months)
                .expect("valid CFADS date");
            (date, usd(amount))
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
        cfads: periodic_cfads(base, 40, 3, [487_500., 512_500., 537_500., 462_500.]),
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr,
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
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
        cfads: periodic_cfads(base, 240, 1, [160_875., 169_125., 177_375., 152_625.]),
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        schedule: sculpt_schedule(Tenor::monthly(), DayCount::Thirty360),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    }
}

fn weekday_history(end_inclusive: Date, count: usize, rates: [f64; 11]) -> Vec<(Date, f64)> {
    let mut out = Vec::with_capacity(count);
    let mut cursor = end_inclusive;
    let calendar = calendar_by_id_strict("weekends_only").unwrap();
    for rate in rates.into_iter().cycle().take(count) {
        out.push((cursor, rate));
        cursor = cursor.add_business_days(-1, calendar).unwrap();
    }
    out.reverse();
    out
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
            (10.0, 0.6376281516217733),
            (40.0, 0.16529888822158653),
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
            (10.0, 0.631283645506926),
            (40.0, 0.1588174261069207),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid USD-SOFR-3M forward curve");

    let mut sofr_obs = weekday_history(
        Date::from_calendar_date(2025, Month::January, 13).expect("valid sofr history end"),
        extra_history,
        [
            0.0415, 0.042, 0.0425, 0.043, 0.0435, 0.044, 0.0445, 0.045, 0.0455, 0.046, 0.0465,
        ],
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
        [
            0.0425, 0.043, 0.0435, 0.044, 0.0445, 0.045, 0.0455, 0.046, 0.0465, 0.047, 0.0475,
        ],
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
                    .principal(notional, issue, issue, maturity)
                    .expect("valid principal")
                    .principal_exchange(
                        finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                    )
                    .expect("valid principal exchange")
                    .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
                    .expect("valid amortization")
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: sofr_rate(spread_bp),
                        coupon_type: CouponType::Cash,
                        schedule: quarterly_sofr_schedule(),
                    })
                    .expect("valid floating cf")
                    .build(Some(market), Some(old_date))
                    .expect("valid overnight schedule for fixing roll")
            } else {
                let slot = ((i / 2) % 10) as i64;
                let issue = old_date + time::Duration::days(7 + slot * 7);
                let maturity = issue.add_months(years * 12).expect("valid maturity");
                let spread_bp = Decimal::from(125 + (i as i64 % 8) * 25);
                CashFlowSchedule::builder()
                    .principal(notional, issue, issue, maturity)
                    .expect("valid principal")
                    .principal_exchange(
                        finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                    )
                    .expect("valid principal exchange")
                    .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
                    .expect("valid amortization")
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: FloatingRateSpec {
                            index_id: "USD-SOFR-3M".into(),
                            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
                            spread_bp,
                            gearing: Decimal::ONE,
                            gearing_includes_spread: true,
                            index_floor_bp: None,
                            all_in_cap_bp: None,
                            all_in_floor_bp: None,
                            index_cap_bp: None,
                            overnight_index_constraints: None,
                            reset_lag_days: 2,
                            fixing_calendar_id: Some("sofr".into()),
                            compounding:
                                finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                            overnight_basis: None,
                            index_day_count: None,
                        },
                        coupon_type: CouponType::Cash,
                        schedule: quarterly_act360(),
                    })
                    .expect("valid floating cf")
                    .build(Some(market), Some(old_date))
                    .expect("valid term schedule for fixing roll")
            }
        })
        .collect()
}

#[derive(serde::Deserialize)]
struct Replay {
    observations: Vec<(Date, Date, Date, u32)>,
    days: u32,
    projected: f64,
    constrained: f64,
}

// Quarterly cash inputs corresponding to the 240 monthly observations.
// Both alignment modes are compared against the independently grouped amounts.
fn quarterly_cfads() -> Vec<(Date, Money)> {
    let periods: Vec<(Date, Date, f64)> =
        serde_json::from_str(include_str!("data/quarters.json")).unwrap();
    periods
        .into_iter()
        .zip([507_375., 482_625., 490_875., 499_125.].into_iter().cycle())
        .map(|((_, date, _), amount)| (date, usd(amount)))
        .collect()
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
            cfads: periodic_cfads(base, 40, 3, [487_500., 512_500., 537_500., 462_500.]),
            cfads_alignment: CfadsAlignment::Exact,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
            rate: RateSpec::Floating(FloatingRateSpec {
                index_id: fixtures::INDEX_ID.into(),
                forward_curve_id: Some(CurveId::new(fixtures::INDEX_ID)),
                spread_bp: dec!(200),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: Some(Decimal::ZERO),
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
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
            as_of: Some(fixtures::curve_base(base)),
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
        let quarterly = quarterly_cfads();
        let req = SculptingRequest {
            issue_date: base,
            maturity: fixtures::maturity_of(base, 20),
            currency: Currency::USD,
            cfads: quarterly,
            cfads_alignment: CfadsAlignment::Exact,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
            rate: RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            },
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
        drop(res);
        b.iter(|| {
            black_box(sculpt_debt(black_box(&req), None).expect("valid exact alignment sculpting"))
        });
    });

    group.throughput(Throughput::Elements(240));
    group.bench_function("alignment_aggregate_240m_to_80q", |b| {
        let base = fixtures::base_date();
        let monthly = periodic_cfads(base, 240, 1, [160_875., 169_125., 177_375., 152_625.]);
        let quarterly = quarterly_cfads();
        let exact_req = SculptingRequest {
            issue_date: base,
            maturity: fixtures::maturity_of(base, 20),
            currency: Currency::USD,
            cfads: quarterly,
            cfads_alignment: CfadsAlignment::Exact,
            target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
            rate: RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            },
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
        checks::close(agg_res.sized_principal.amount(), 17671609.691498343, 1e-6);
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
        checks::close(res.dscr_uplift_factor, 1.457_196_301_958_185_5, 1e-8);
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
        checks::close(res.dscr_uplift_factor, 1.486_166_016_048_059_2, 1e-8);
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
        assert_eq!(table.get_row_count(), 240);
        assert_eq!(table.get_columns().len(), 16);
        assert_eq!(table.get_columns()[0].name, "accrual_start");
        assert_eq!(table.get_columns()[10].name, "capitalized_interest");
        assert_eq!(table.get_columns()[15].name, "currency");
        drop((table, req));
        b.iter(|| black_box(black_box(&res).to_table().expect("valid sculpted table")));
    });

    group.finish();
}

fn bench_fixings(c: &mut Criterion) {
    let mut group = c.benchmark_group("fixings");
    let old_date = Date::from_calendar_date(2025, Month::January, 15).expect("valid old_date");
    let new_date = Date::from_calendar_date(2025, Month::April, 15).expect("valid new_date");
    // QuantLib SOFR value dates published before April 15.
    let expected_sofr_crossed = 61usize;

    for (group_prefix, n_schedules) in [
        ("materialize_20_schedules", 20usize),
        ("materialize_100_schedules", 100usize),
    ] {
        group.throughput(Throughput::Elements(n_schedules as u64));
        for (extra_history, expected_sofr, expected_term) in [
            (250usize, 311, 260),
            (2_500, 2_561, 2_510),
            (10_000, 10_061, 10_010),
        ] {
            let suffix = format!("extra_{extra_history}");
            group.bench_with_input(
                BenchmarkId::new(group_prefix, suffix),
                &extra_history,
                |b, &extra_history| {
                    let market = make_fixings_market(extra_history, None);
                    let schedules = make_fixings_portfolio(&market, old_date, n_schedules);
                    assert_eq!(schedules.len(), n_schedules);
                    let rolled = roll_fixings(
                        &market,
                        schedules
                            .iter()
                            .flat_map(|s| &s.get_meta().projected_fixings),
                        old_date,
                        new_date,
                    )
                    .expect("valid materialize_fixings");
                    let rolled_sofr = rolled
                        .get_series("FIXING:USD-SOFR")
                        .expect("rolled SOFR series");
                    let rolled_3m = rolled
                        .get_series("FIXING:USD-SOFR-3M")
                        .expect("rolled 3M series");

                    assert_eq!(rolled_sofr.observations().len(), expected_sofr);
                    assert_eq!(rolled_3m.observations().len(), expected_term);
                    checks::close(
                        rolled_sofr
                            .get_value_exact(old_date)
                            .expect("materialized Jan 15 SOFR fixing"),
                        0.04500281261719116,
                        1e-10,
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
                            roll_fixings(
                                black_box(&market),
                                black_box(&schedules)
                                    .iter()
                                    .flat_map(|s| &s.get_meta().projected_fixings),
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
    group.bench_function("roll_fixings/10y_q_overnight_extra2500", |b| {
        let market = make_fixings_market(2_500, None);
        let schedule = CashFlowSchedule::builder()
            .principal(
                usd(1_000_000.0),
                old_date,
                old_date,
                fixtures::maturity_of(old_date, 10),
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: sofr_rate(dec!(100)),
                coupon_type: CouponType::Cash,
                schedule: quarterly_sofr_schedule(),
            })
            .expect("valid floating cf")
            .build(Some(&market), Some(old_date))
            .expect("valid 10Y Q SOFR schedule");
        assert_eq!(schedule.coupons().count(), 40);
        assert!(schedule.get_meta().projected_fixings.len() > 2_400);
        let rolled = roll_fixings(
            &market,
            &schedule.get_meta().projected_fixings,
            old_date,
            new_date,
        )
        .expect("valid roll_fixings");
        let rolled_sofr = rolled
            .get_series("FIXING:USD-SOFR")
            .expect("rolled SOFR series");
        assert_eq!(rolled_sofr.observations().len(), 2_561);
        checks::close(
            rolled_sofr
                .get_value_exact(old_date)
                .expect("projected Jan 15 SOFR"),
            0.04500281261719116,
            1e-10,
        );
        checks::close(
            rolled_sofr
                .get_value_exact(
                    Date::from_calendar_date(2025, Month::April, 11).expect("valid Apr 11"),
                )
                .expect("projected Apr 11 SOFR"),
            0.04500843855478638,
            1e-10,
        );
        assert!(rolled_sofr.get_value_exact(new_date).is_err());
        drop(rolled);
        b.iter(|| {
            black_box(
                roll_fixings(
                    black_box(&market),
                    &black_box(&schedule).get_meta().projected_fixings,
                    black_box(old_date),
                    black_box(new_date),
                )
                .expect("valid roll_fixings"),
            )
        });
    });

    group.throughput(Throughput::Elements(expected_sofr_crossed as u64));
    group.bench_function("roll_fixings/10y_q_overnight_stale_extra2500", |b| {
        let clean_market = make_fixings_market(2_500, None);
        let schedule = CashFlowSchedule::builder()
            .principal(
                usd(1_000_000.0),
                old_date,
                old_date,
                fixtures::maturity_of(old_date, 10),
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .floating_cf(FloatingCouponSpec {
                rate_spec: sofr_rate(dec!(100)),
                coupon_type: CouponType::Cash,
                schedule: quarterly_sofr_schedule(),
            })
            .expect("valid floating cf")
            .build(Some(&clean_market), Some(old_date))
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
        assert!(roll_fixings(&stale_market, &observations, old_date, new_date).is_err());
        b.iter(|| {
            black_box(
                roll_fixings(
                    black_box(&stale_market),
                    black_box(&observations),
                    black_box(old_date),
                    black_box(new_date),
                )
                .expect_err("unpublished history must fail"),
            )
        });
    });

    group.finish();
}

fn bench_replay(c: &mut Criterion) {
    let mut group = c.benchmark_group("replay");
    let q_start = Date::from_calendar_date(2025, Month::January, 15).expect("valid q_start");
    let q_end = Date::from_calendar_date(2025, Month::April, 15).expect("valid q_end");
    let sa_end = Date::from_calendar_date(2025, Month::July, 15).expect("valid sa_end");
    let daily_bounds = OvernightRateConstraints {
        application: OvernightIndexConstraintApplication::Daily,
        index_floor_bp: Some(rust_decimal::Decimal::from(400)),
        index_cap_bp: Some(rust_decimal::Decimal::from(550)),
    };
    let checkpoints: [Date; 10] =
        std::array::from_fn(|k| q_start + time::Duration::days(((k + 1) * 9) as i64));

    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        serde_json::from_str(include_str!("data/replay_inputs.json")).unwrap(),
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let overnight_rate =
        |slice: &OvernightObservationSlice| fixings.get_value_exact(slice.observation_date);
    let references: std::collections::BTreeMap<String, Replay> =
        serde_json::from_str(include_str!("data/replay.json")).unwrap();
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
        let reference = &references[label];
        let expected_obs = reference.observations.len();
        group.throughput(Throughput::Elements(expected_obs as u64));
        group.bench_with_input(
            BenchmarkId::new("overnight_compile", label),
            &(period_end, method),
            |b, &(period_end, method)| {
                let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
                let preflight =
                    OvernightObservationSchedule::compile(q_start, period_end, method, usny)
                        .expect("valid overnight compile");
                let obs = preflight.get_observations();
                assert_eq!(obs.len(), expected_obs);
                assert!(obs.len() >= if period_end == q_end { 58 } else { 120 });
                assert!(obs.windows(2).all(|w| w[0].weight_end == w[1].weight_start));
                for (slice, &(date, start, end, days)) in obs.iter().zip(&reference.observations) {
                    assert_eq!(
                        (
                            slice.observation_date,
                            slice.weight_start,
                            slice.weight_end,
                            slice.weight_days
                        ),
                        (date, start, end, days)
                    );
                }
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
        let reference = &references[label];
        let expected_obs = reference.observations.len();
        group.throughput(Throughput::Elements(expected_obs as u64));
        group.bench_with_input(
            BenchmarkId::new("overnight_replay", label),
            &method,
            |b, &method| {
                let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
                let schedule = OvernightObservationSchedule::compile(q_start, q_end, method, usny)
                    .expect("valid overnight schedule");
                let mut pre_acc = schedule
                    .accumulator(360.0, daily_bounds)
                    .expect("valid accumulator");
                let preflight = schedule
                    .advance(&mut pre_acc, q_end, overnight_rate)
                    .expect("valid overnight replay");
                assert_eq!(preflight.get_weight_days(), reference.days);
                checks::close(
                    preflight.get_raw_rate().expect("positive weight"),
                    reference.projected,
                    1e-12,
                );
                checks::close(
                    preflight.get_bounded_rate().expect("complete parent"),
                    reference.constrained,
                    1e-12,
                );
                assert!(
                    preflight
                        .get_raw_rate()
                        .expect("positive weight")
                        .is_finite()
                );
                assert!(
                    preflight
                        .get_bounded_rate()
                        .expect("complete parent")
                        .is_finite()
                );
                assert!(
                    (preflight.get_bounded_rate().expect("complete parent")
                        - preflight.get_raw_rate().expect("positive weight"))
                    .abs()
                        > 1e-5
                );
                assert!(
                    (0.04..=0.056)
                        .contains(&preflight.get_bounded_rate().expect("complete parent"))
                );
                b.iter(|| {
                    let mut acc = black_box(&schedule)
                        .accumulator(black_box(360.0), black_box(daily_bounds))
                        .expect("valid accumulator");
                    black_box(
                        black_box(&schedule)
                            .advance(&mut acc, black_box(q_end), overnight_rate)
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
                    .advance(&mut one_acc, q_end, overnight_rate)
                    .expect("valid one-shot replay");
                let mut acc = schedule
                    .accumulator(360.0, daily_bounds)
                    .expect("valid accumulator");
                let mut last = None;
                for &cp in &checkpoints {
                    last = Some(
                        schedule
                            .advance(&mut acc, cp, overnight_rate)
                            .expect("valid checkpoint advance"),
                    );
                }
                let final_replay = last.expect("non-empty checkpoints");
                assert_eq!(final_replay.get_weight_days(), one_shot.get_weight_days());
                checks::close(
                    final_replay.get_raw_rate().expect("positive weight"),
                    one_shot.get_raw_rate().expect("positive weight"),
                    1e-12,
                );
                checks::close(
                    final_replay.get_bounded_rate().expect("complete parent"),
                    one_shot.get_bounded_rate().expect("complete parent"),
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
                                .advance(&mut acc, black_box(cp), overnight_rate)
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
                (10.0, 0.6376281516217733),
                (40.0, 0.16529888822158653),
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
                .principal(usd(1_000_000.0), base, base, maturity)
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
                .expect("valid amortization")
                .floating_cf(FloatingCouponSpec {
                    rate_spec: sofr_rate(dec!(100)),
                    coupon_type: CouponType::Cash,
                    schedule: quarterly_sofr_schedule(),
                })
                .expect("valid floating cf")
                .build(Some(market), Some(curve_base))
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
                .all(|f| f.index_id() == "USD-SOFR")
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
                    (10.0, 0.7261490370736909),
                    (40.0, 0.27803730045319414),
                ])
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .expect("valid EUR-EURIBOR-3M curve");
            let market = MarketContext::new()
                .insert(curve)
                .expect("insert EUR-EURIBOR-3M curve");
            let eur_schedule =
                ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("target2".into()),
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: true,
                })
                .expect("valid schedule conventions");
            let build = |market: &MarketContext, schedule: &ScheduleParams| {
                CashFlowSchedule::builder()
                    .principal(
                        Money::new(1_000_000.0, Currency::EUR).expect("valid EUR notional"),
                        base,
                        base,
                        maturity,
                    )
                    .expect("valid principal")
                    .principal_exchange(
                        finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                    )
                    .expect("valid principal exchange")
                    .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
                    .expect("valid amortization")
                    .floating_cf(FloatingCouponSpec {
                        rate_spec: FloatingRateSpec {
                            index_id: "EUR-EURIBOR-3M".into(),
                            forward_curve_id: Some("EUR-EURIBOR-3M".into()),
                            spread_bp: dec!(100),
                            gearing: Decimal::ONE,
                            gearing_includes_spread: true,
                            index_floor_bp: None,
                            all_in_floor_bp: None,
                            all_in_cap_bp: None,
                            index_cap_bp: None,
                            overnight_index_constraints: None,
                            reset_lag_days: 2,
                            fixing_calendar_id: Some("target2".into()),
                            compounding:
                                finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                            overnight_basis: None,
                            index_day_count: None,
                        },
                        coupon_type: CouponType::Cash,
                        schedule: schedule.clone(),
                    })
                    .expect("valid floating cf")
                    .build(Some(market), Some(curve_base))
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
                    .all(|f| f.index_id() == "EUR-EURIBOR-3M")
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
                .knots([(0.0, 1.0), (15.0, 0.6187833918061408)])
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .expect("valid EUR curve");
            let mut quarter_periods: Vec<(Date, Date, f64)> =
                serde_json::from_str(include_str!("data/quarters.json")).unwrap();
            quarter_periods.truncate(40);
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
                    black_box(alpha);
                }

                for &value_date in black_box(&sofr_days) {
                    let pub_date =
                        rate_publication_date("USD-SOFR", value_date).expect("valid SOFR pub date");
                    black_box(pub_date);
                }
            });
        },
    );

    group.throughput(Throughput::Elements(1));
    group.bench_function("compiled_floating_coupon/term_lifecycle", |b| {
        let reset_date =
            Date::from_calendar_date(2025, Month::January, 13).expect("valid reset_date");
        let mid_date = Date::from_calendar_date(2025, Month::March, 1).expect("valid mid_date");
        let period = build_single_period(BuildPeriodsParams::from_schedule(
            &quarterly_act360(),
            q_start,
            q_end,
            None,
            None,
            Some(true),
        ))
        .unwrap();
        let spec = FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: None,
            reset_lag_days: 2,
            compounding: FloatingLegCompounding::Simple,
            overnight_basis: None,
            overnight_index_constraints: None,
            ..sofr_rate(dec!(100))
        };
        let obs =
            TermObservation::from_model(&spec, Currency::USD, &period, reset_date, 0.045).unwrap();
        let coupon = CompiledFloatingCoupon::compile(
            period,
            spec,
            CouponType::split(dec!(0.75)).unwrap(),
            Currency::USD,
            None,
        )
        .unwrap();
        let principal = Money::from((1_000_000_i64, Currency::USD));
        let run = |coupon: &CompiledFloatingCoupon| {
            let mut state = coupon.new_state();
            coupon.observe_term(&mut state, obs.clone()).unwrap();
            coupon.capture_notional(&mut state, principal).unwrap();
            let settlement = coupon.get_settlement(&state).unwrap();
            let prefix = period.slice(q_start, mid_date).unwrap();
            let (mid, _, _) = finstack_quant_cashflows::builder::coupon_amount(
                principal,
                settlement.all_in_rate,
                &prefix,
                coupon.get_coupon_type(),
            )
            .unwrap();
            (mid, settlement)
        };
        let (mid, settlement) = run(&coupon);
        assert_eq!(settlement.all_in_rate, dec!(0.055));
        checks::close(settlement.total_amount.amount(), 13_750.0, 1e-9);
        checks::close(settlement.cash_amount.amount(), 10_312.5, 1e-12);
        checks::close(settlement.pik_delta.amount(), 3_437.5, 1e-12);
        checks::close(mid.amount(), 6_875.0, 1e-9);
        b.iter(|| black_box(run(black_box(&coupon))));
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
            .advance(&mut one_acc, q_end, overnight_rate)
            .expect("valid one-shot replay");
        let period = build_single_period(BuildPeriodsParams::from_schedule(
            &quarterly_act360(),
            q_start,
            q_end,
            None,
            None,
            Some(true),
        ))
        .unwrap();
        let spec = FloatingRateSpec {
            compounding: method,
            fixing_calendar_id: Some("usny".into()),
            index_floor_bp: daily_bounds.index_floor_bp,
            index_cap_bp: daily_bounds.index_cap_bp,
            ..sofr_rate(dec!(100))
        };
        let coupon = CompiledFloatingCoupon::compile(
            period,
            spec,
            CouponType::split(dec!(0.75)).unwrap(),
            Currency::USD,
            None,
        )
        .unwrap();
        let principal = Money::from((1_000_000_i64, Currency::USD));
        let observed = |slice: &OvernightObservationSlice| {
            overnight_rate(slice).map(|quote| (quote, OvernightRateSource::Observed))
        };
        let mut state = coupon.new_state();
        coupon.capture_notional(&mut state, principal).unwrap();
        let mut previous = 0.;
        for &cp in &checkpoints[..9] {
            coupon.advance_overnight(&mut state, cp, observed).unwrap();
            let growth = coupon
                .get_overnight_prefix(&state)
                .unwrap()
                .get_base_growth();
            assert!(growth > previous);
            previous = growth;
        }
        coupon
            .advance_overnight(&mut state, q_end, observed)
            .unwrap();
        assert_eq!(state.get_accrued_through(), Some(q_end));
        let settlement = coupon.get_settlement(&state).unwrap();
        checks::close(
            one_shot.get_bounded_rate().expect("complete parent"),
            references["q_cutoff2"].constrained,
            1e-12,
        );
        checks::close(
            rust_decimal::prelude::ToPrimitive::to_f64(&settlement.all_in_rate).unwrap(),
            0.057_990_173_137_825_39,
            1e-12,
        );
        checks::close(
            settlement.total_amount.amount(),
            14_497.543_284_456_347,
            1e-10,
        );
        checks::close(
            settlement.cash_amount.amount(),
            10_873.157_463_342_26,
            1e-10,
        );
        checks::close(settlement.pik_delta.amount(), 3_624.385_821_114_087, 1e-10);
        drop((settlement, state, one_shot));
        b.iter(|| {
            let mut state = coupon.new_state();
            black_box(&coupon)
                .capture_notional(&mut state, black_box(principal))
                .expect("valid notional capture");

            for &cp in black_box(&checkpoints[..9]) {
                black_box(&coupon)
                    .advance_overnight(&mut state, black_box(cp), observed)
                    .expect("valid overnight advance");
                black_box(
                    black_box(&coupon)
                        .get_overnight_prefix(&state)
                        .expect("valid interior accrued"),
                );
            }
            black_box(&coupon)
                .advance_overnight(&mut state, black_box(q_end), observed)
                .expect("valid final overnight advance");
            let settled = black_box(&coupon)
                .get_settlement(&state)
                .expect("valid overnight settlement");
            black_box(settled)
        });
    });

    group.finish();
}

fn bench_credit_calculators(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_calculators");
    let inputs: std::collections::BTreeMap<String, Vec<f64>> =
        serde_json::from_str(include_str!("data/credit_inputs.json")).unwrap();
    for series in inputs.values() {
        assert_eq!(series.len(), 360);
    }
    let references: std::collections::BTreeMap<String, Vec<f64>> =
        serde_json::from_str(include_str!("data/credit.json")).unwrap();
    for series in references.values() {
        assert_eq!(series.len(), 360);
    }
    group.throughput(Throughput::Elements(360));

    group.bench_function("prepayment_smm_360m/constant", |b| {
        let spec = PrepaymentModelSpec::constant_cpr(0.06).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["constant_cpr"]) {
            checks::close(
                spec.smm(month).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(
                    black_box(&spec)
                        .smm(black_box(m))
                        .expect("valid constant smm"),
                );
            }
        });
    });

    group.bench_function("prepayment_smm_360m/psa_150", |b| {
        let spec = PrepaymentModelSpec::psa(1.5).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["psa"]) {
            checks::close(
                spec.smm(month).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(black_box(&spec).smm(black_box(m)).expect("valid psa smm"));
            }
        });
    });

    group.bench_function("prepayment_smm_360m/lockout_60", |b| {
        let spec = PrepaymentModelSpec::lockout(60, 0.10).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["cmbs"]) {
            checks::close(
                spec.smm(month).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(black_box(&spec).smm(black_box(m)).expect("valid cmbs smm"));
            }
        });
    });

    group.bench_function("prepayment_smm_360m/abs", |b| {
        let spec = PrepaymentModelSpec::abs(0.0025).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["abs"]) {
            checks::close(
                spec.smm(month).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(black_box(&spec).smm(black_box(m)).expect("valid abs smm"));
            }
        });
    });

    group.bench_function("prepayment_smm_360m/vector_360", |b| {
        let cpr_360 = inputs["cpr"].clone();
        let spec = PrepaymentModelSpec::vector(cpr_360).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["vector_cpr"]) {
            checks::close(
                spec.smm(month).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(
                    black_box(&spec)
                        .smm(black_box(m))
                        .expect("valid vector smm"),
                );
            }
        });
    });

    group.bench_function("default_mdr_360m/constant", |b| {
        let spec = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["constant_cdr"]) {
            checks::close(
                spec.mdr(month, None).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(
                    black_box(&spec)
                        .mdr(black_box(m), None)
                        .expect("valid constant mdr"),
                );
            }
        });
    });

    group.bench_function("default_mdr_360m/sda_150", |b| {
        let spec = DefaultModelSpec::sda_age(1.5).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["sda"]) {
            checks::close(
                spec.mdr(month, None).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(
                    black_box(&spec)
                        .mdr(black_box(m), None)
                        .expect("valid sda mdr"),
                );
            }
        });
    });

    group.bench_function("default_mdr_360m/vector_360", |b| {
        let cdr_360 = inputs["cdr"].clone();
        let spec = DefaultModelSpec::vector(cdr_360).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["vector_cdr"]) {
            checks::close(
                spec.mdr(month, None).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(
                    black_box(&spec)
                        .mdr(black_box(m), None)
                        .expect("valid vector mdr"),
                );
            }
        });
    });

    group.bench_function("default_mdr_360m/cumulative_loss_360", |b| {
        let cum_loss_360 = inputs["loss"].clone();
        let spec = DefaultModelSpec::cumulative_loss(cum_loss_360, 0.50).expect("valid model");
        let (survivals, rates): (Vec<f64>, Vec<f64>) =
            serde_json::from_str(include_str!("data/cumulative.json")).unwrap();
        assert_eq!(survivals.len(), 360);
        assert_eq!(rates.len(), 360);
        for ((month, &survival), &expected) in ((1..=360_u32).zip(&survivals)).zip(&rates) {
            checks::close(spec.mdr(month, Some(survival)).unwrap(), expected, 1e-10);
        }
        checks::close(spec.get_target(360).unwrap().unwrap(), 0.08, 1e-10);
        b.iter(|| {
            for (month, &survival) in (1..=360_u32).zip(&survivals) {
                black_box(
                    black_box(&spec)
                        .mdr(black_box(month), Some(black_box(survival)))
                        .expect("valid monthly default"),
                );
            }
        });
    });

    group.bench_function("default_mdr_360m/timing_30y", |b| {
        let spec =
            DefaultModelSpec::timing(0.08, TIMING_WEIGHTS_30Y.to_vec()).expect("valid model");
        let (survivals, rates): (Vec<f64>, Vec<f64>) =
            serde_json::from_str(include_str!("data/timing.json")).unwrap();
        assert_eq!(survivals.len(), 360);
        assert_eq!(rates.len(), 360);
        for ((month, &survival), &expected) in ((1..=360_u32).zip(&survivals)).zip(&rates) {
            checks::close(spec.mdr(month, Some(survival)).unwrap(), expected, 1e-12);
        }
        checks::close(spec.get_target(360).unwrap().unwrap(), 0.08, 1e-12);
        b.iter(|| {
            for (month, &survival) in (1..=360_u32).zip(&survivals) {
                black_box(
                    black_box(&spec)
                        .mdr(black_box(month), Some(black_box(survival)))
                        .expect("valid monthly default"),
                );
            }
        });
    });

    group.bench_function("recovery_rate_360m/flat", |b| {
        let spec = RecoveryModelSpec::constant(0.40, 12).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&[0.40; 360]) {
            checks::close(
                spec.get_rate(month).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(
                    black_box(&spec)
                        .get_rate(black_box(m))
                        .expect("valid flat recovery"),
                );
            }
        });
    });

    group.bench_function("recovery_rate_360m/severity_vector_360", |b| {
        let severity_vec_360 = inputs["severity"].clone();

        let spec = RecoveryModelSpec::vector(severity_vec_360, 12).expect("valid model");
        for (month, &expected) in (1..=360_u32).zip(&references["severity"]) {
            checks::close(
                spec.get_rate(month).expect("valid monthly rate"),
                expected,
                1e-12,
            );
        }
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(
                    black_box(&spec)
                        .get_rate(black_box(m))
                        .expect("valid vector recovery"),
                );
            }
        });
    });

    group.bench_function("rate_conversions_360m/annual_to_monthly", |b| {
        let rates = inputs["annual"].as_slice();
        for (&r, &expected) in rates.iter().zip(&references["conversions"]) {
            let m = annual_to_monthly(r).expect("annual rate");
            checks::close(m, expected, 1e-12);
            checks::close(monthly_to_annual(m).expect("valid roundtrip"), r, 1e-12);
        }
        b.iter(|| {
            for &r in black_box(rates) {
                black_box(annual_to_monthly(black_box(r)).expect("valid annual_to_monthly"));
            }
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
            Some(dec!(15))
        );
        assert_eq!(
            evaluate_fee_tiers(&tiers, dec!(0.95)).expect("u95"),
            Some(dec!(75))
        );
        let fees: Vec<u32> = serde_json::from_str(include_str!("data/tiers.json")).unwrap();
        assert_eq!(fees.len(), utils.len());
        for (&u, bp) in utils.iter().zip(fees) {
            assert_eq!(
                evaluate_fee_tiers(&tiers, u).unwrap(),
                Some(Decimal::from(bp))
            );
        }
        b.iter(|| {
            for &u in black_box(&utils) {
                black_box(
                    evaluate_fee_tiers(black_box(&tiers), black_box(u)).expect("valid fee tier"),
                );
            }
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
