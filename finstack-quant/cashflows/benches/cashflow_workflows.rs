//! Workflow benchmarks for debt sculpting, fixing rolls, overnight/term coupon
//! replay, and monthly credit-rate calculators.
//!
//! Each selected case builds its input before timing.

#[path = "support/common.rs"]
mod common;
#[path = "support/usd_market.rs"]
mod usd_market;

use common::{
    base_date, curve_base, forward_curve, maturity_of, rising_rate, schedule_params, usd,
};
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::{
    BuildPeriodsParams, CashFlowSchedule, CompiledFloatingCoupon, CouponType, DefaultModelSpec,
    FeeTier, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, OvernightObservationSchedule, OvernightObservationSlice,
    OvernightRateConstraints, PrepaymentModelSpec, RateSpec, RecoveryModelSpec, ScheduleParams,
    annual_to_monthly, evaluate_fee_tiers, rate_publication_date, term_index_interval,
    term_reset_date, validate_projection_tenor,
};
use finstack_quant_cashflows::fixings::roll_fixings;
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingConstraints, SculptingRequest, TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::hint::black_box;
use time::Month;

fn quarterly_act360() -> ScheduleParams {
    ScheduleParams {
        stub: StubKind::ShortFront,
        ..schedule_params(Tenor::quarterly(), DayCount::Act360)
    }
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

/// Share of lifetime defaults in each year of a 30-year pool.
const TIMING_WEIGHTS_30Y: [f64; 30] = [
    2.0, 5.0, 8.0, 10.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, //
    4.5, 4.0, 3.5, 3.0, 2.5, 2.0, 1.5, 1.5, 1.0, 1.0, //
    0.8, 0.8, 0.7, 0.7, 0.6, 0.6, 0.5, 0.5, 0.4, 0.4,
];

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

const QUARTERLY_CFADS: [f64; 4] = [487_500., 512_500., 537_500., 462_500.];
const MONTHLY_CFADS: [f64; 4] = [160_875., 169_125., 177_375., 152_625.];

/// 6% 30/360 debt sized to a 1.30 DSCR on `cfads`.
fn fixed_request(
    base: Date,
    years: i32,
    frequency: Tenor,
    cfads: Vec<(Date, Money)>,
) -> SculptingRequest {
    SculptingRequest {
        issue_date: base,
        maturity: maturity_of(base, years),
        currency: Currency::USD,
        cfads,
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: schedule_params(frequency, DayCount::Thirty360),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    }
}

fn quarterly_request(base: Date, years: i32) -> SculptingRequest {
    let cfads = periodic_cfads(base, 4 * years as usize, 3, QUARTERLY_CFADS);
    fixed_request(base, years, Tenor::quarterly(), cfads)
}

fn monthly_request(base: Date, years: i32) -> SculptingRequest {
    let cfads = periodic_cfads(base, 12 * years as usize, 1, MONTHLY_CFADS);
    fixed_request(base, years, Tenor::monthly(), cfads)
}

/// SOFR and 3M term curves with `history` weekday fixings of each index before
/// January 15, 2025, plus an optional later SOFR placeholder.
fn make_fixings_market(history: usize, sofr_placeholder: Option<(Date, f64)>) -> MarketContext {
    let origin = Date::from_calendar_date(2024, Month::December, 1).expect("valid curve origin");
    let fixing_series = |id: &str, observations| {
        ScalarTimeSeries::new(
            id,
            observations,
            Some(Currency::USD),
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("valid fixing series")
    };
    let mut sofr_fixings = usd_market::weekday_fixings(
        Date::from_calendar_date(2025, Month::January, 13).expect("valid SOFR history end"),
        history,
    );
    sofr_fixings.extend(sofr_placeholder);
    let term_fixings = usd_market::weekday_fixings(
        Date::from_calendar_date(2025, Month::January, 14).expect("valid term history end"),
        history,
    );

    MarketContext::new()
        .insert(forward_curve("USD-SOFR", origin, None, rising_rate))
        .expect("insert USD-SOFR curve")
        .insert(forward_curve(
            "USD-SOFR-3M",
            origin,
            Some(Tenor::quarterly()),
            |time| rising_rate(time) + 0.001 * time,
        ))
        .expect("insert USD-SOFR-3M curve")
        .insert_series(fixing_series("FIXING:USD-SOFR", sofr_fixings))
        .insert_series(fixing_series("FIXING:USD-SOFR-3M", term_fixings))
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

/// SOFR bullet that supplies the projected fixings of the single-schedule rolls.
fn sofr_schedule(market: &MarketContext, issue: Date, years: i32) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(usd(1_000_000.0), issue, maturity_of(issue, years))
        .floating_cf(FloatingCouponSpec {
            rate_spec: sofr_rate(dec!(100)),
            coupon_type: CouponType::Cash,
            schedule: quarterly_sofr_schedule(),
        })
        .build(Some(market), Some(issue))
        .expect("valid quarterly SOFR schedule")
}

fn bench_sculpting(c: &mut Criterion) {
    let mut group = c.benchmark_group("sculpting");

    // Constant DSCR on a fixed rate at 40, 80 and 240 debt-service periods.
    for (label, periods, req) in [
        ("fixed_10y_q", 40usize, quarterly_request(base_date(), 10)),
        ("alignment_exact_20y_q", 80, {
            let cfads = periodic_cfads(
                base_date(),
                80,
                3,
                // Quarterly sums of `MONTHLY_CFADS`.
                [507_375., 482_625., 490_875., 499_125.],
            );
            fixed_request(base_date(), 20, Tenor::quarterly(), cfads)
        }),
        ("fixed_20y_m", 240, monthly_request(base_date(), 20)),
    ] {
        group.throughput(Throughput::Elements(periods as u64));
        group.bench_function(label, |b| {
            let res = sculpt_debt(&req, None).expect("valid fixed-rate sculpting");
            assert_eq!(res.periods.len(), periods);
            drop(res);
            b.iter(|| {
                black_box(sculpt_debt(black_box(&req), None).expect("valid fixed-rate sculpting"))
            });
        });
    }

    for (years, max_debt) in [(10i32, 9_000_000.0), (20, 13_000_000.0), (30, 16_000_000.0)] {
        let quarters = (4 * years) as usize;
        let months = (12 * years) as usize;

        group.throughput(Throughput::Elements(quarters as u64));
        group.bench_function(
            format!("floating_{years}y_q_fee_grace_balloon_curve25"),
            |b| {
                let base = base_date();
                let market = common::forward_market(base);
                let req = SculptingRequest {
                    rate: RateSpec::Floating(FloatingRateSpec {
                        index_id: common::INDEX_ID.into(),
                        forward_curve_id: common::INDEX_ID.into(),
                        index_floor_bp: Some(Decimal::ZERO),
                        reset_lag_days: 2,
                        fixing_calendar_id: None,
                        index_tenor: Some(Tenor::quarterly()),
                        compounding: None,
                        overnight_basis: None,
                        ..sofr_rate(dec!(200))
                    }),
                    schedule: schedule_params(Tenor::quarterly(), DayCount::Act360),
                    periodic_fee_bp: dec!(25),
                    constraints: SculptingConstraints {
                        grace_end: Some(maturity_of(base, 1)),
                        target_balloon: Some(usd(1_500_000.0)),
                        ..Default::default()
                    },
                    as_of: Some(curve_base(base)),
                    ..quarterly_request(base, years)
                };
                let res = sculpt_debt(&req, Some(&market)).expect("valid floating sculpting");
                assert_eq!(res.periods.len(), quarters);
                drop(res);
                b.iter(|| {
                    black_box(
                        sculpt_debt(black_box(&req), Some(black_box(&market)))
                            .expect("valid floating sculpting"),
                    )
                });
            },
        );

        group.bench_function(format!("stepped_dscr_{years}y_q"), |b| {
            let base = base_date();
            // Eight targets from 1.20 to 1.55 at these tenths of the term.
            let schedule = [0, 2, 4, 5, 6, 7, 8, 9]
                .into_iter()
                .enumerate()
                .map(|(step, tenth)| {
                    (
                        maturity_of(base, years * tenth / 10),
                        1.20 + 0.05 * step as f64,
                    )
                })
                .collect();
            let req = SculptingRequest {
                target_dscr: TargetDscrSpec::Stepped { schedule },
                ..quarterly_request(base, years)
            };
            let res = sculpt_debt(&req, None).expect("valid stepped DSCR sculpting");
            assert_eq!(res.periods.len(), quarters);
            drop(res);
            b.iter(|| {
                black_box(sculpt_debt(black_box(&req), None).expect("valid stepped DSCR sculpting"))
            });
        });

        group.throughput(Throughput::Elements(months as u64));
        group.bench_function(
            format!("alignment_aggregate_{months}m_to_{quarters}q"),
            |b| {
                let req = SculptingRequest {
                    cfads_alignment: CfadsAlignment::AggregateByPeriod,
                    schedule: schedule_params(Tenor::quarterly(), DayCount::Thirty360),
                    ..monthly_request(base_date(), years)
                };
                let res = sculpt_debt(&req, None).expect("valid aggregate alignment sculpting");
                assert_eq!(res.periods.len(), quarters);
                drop(res);
                b.iter(|| {
                    black_box(
                        sculpt_debt(black_box(&req), None)
                            .expect("valid aggregate alignment sculpting"),
                    )
                });
            },
        );

        // Both caps bind, so sizing solves for the coverage uplift.
        group.throughput(Throughput::Elements(quarters as u64));
        group.bench_function(format!("constrained_max_debt_brent_{years}y_q"), |b| {
            let req = SculptingRequest {
                constraints: SculptingConstraints {
                    target_balloon: Some(usd(2_000_000.0)),
                    max_debt: Some(usd(max_debt)),
                    ..Default::default()
                },
                ..quarterly_request(base_date(), years)
            };
            b.iter(|| {
                black_box(
                    sculpt_debt(black_box(&req), None).expect("valid max_debt Brent sculpting"),
                )
            });
        });

        group.bench_function(
            format!("constrained_min_llcr_brent_{years}y_q_curve25"),
            |b| {
                let base = base_date();
                let market = usd_market::discount_market(base);
                let req = SculptingRequest {
                    constraints: SculptingConstraints {
                        target_balloon: Some(usd(2_000_000.0)),
                        min_llcr: Some(1.80),
                        llcr_discount_curve_id: Some(CurveId::new("USD-OIS")),
                        ..Default::default()
                    },
                    ..quarterly_request(base, years)
                };
                b.iter(|| {
                    black_box(
                        sculpt_debt(black_box(&req), Some(black_box(&market)))
                            .expect("valid min_llcr Brent sculpting"),
                    )
                });
            },
        );

        group.throughput(Throughput::Elements(months as u64));
        group.bench_function(format!("to_table_{years}y_m"), |b| {
            let res = sculpt_debt(&monthly_request(base_date(), years), None)
                .expect("valid fixed monthly sculpting");
            let table = res.to_table().expect("valid sculpted table");
            table.validate().expect("valid sculpted table");
            assert_eq!(table.row_count, months);
            assert_eq!(table.columns.len(), 16);
            drop(table);
            b.iter(|| black_box(black_box(&res).to_table().expect("valid sculpted table")));
        });
    }

    group.finish();
}

fn bench_fixings(c: &mut Criterion) {
    let mut group = c.benchmark_group("fixings");
    let old_date = base_date();
    let new_date = Date::from_calendar_date(2025, Month::April, 15).expect("valid new_date");

    for n_schedules in [20usize, 100, 500] {
        group.throughput(Throughput::Elements(n_schedules as u64));
        // One, five and ten years of weekday fixings.
        for history in [250usize, 1_250, 2_500] {
            group.bench_with_input(
                BenchmarkId::new(
                    format!("materialize_{n_schedules}_schedules"),
                    format!("extra_{history}"),
                ),
                &history,
                |b, &history| {
                    let market = make_fixings_market(history, None);
                    let schedules = make_fixings_portfolio(&market, old_date, n_schedules);
                    assert_eq!(schedules.len(), n_schedules);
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

    for years in [5i32, 10, 30] {
        let coupons = (4 * years) as usize;
        group.throughput(Throughput::Elements(coupons as u64));
        group.bench_function(
            format!("project_fixings/{years}y_q_overnight_extra2500"),
            |b| {
                let market = make_fixings_market(2_500, None);
                let schedule = sofr_schedule(&market, old_date, years);
                assert_eq!(schedule.coupons().count(), coupons);
                assert!(schedule.get_meta().projected_fixings.len() > 60 * coupons);
                b.iter(|| {
                    black_box(
                        project_fixings(
                            black_box(&market),
                            &black_box(&schedule).get_meta().projected_fixings,
                            black_box(old_date),
                            black_box(new_date),
                        )
                        .expect("valid project_fixings"),
                    )
                });
            },
        );

        group.bench_function(
            format!("project_fixings/{years}y_q_overnight_overwrite_extra2500"),
            |b| {
                let observations =
                    sofr_schedule(&make_fixings_market(2_500, None), old_date, years)
                        .get_meta()
                        .projected_fixings
                        .clone();
                // An unpublished placeholder on the roll date, replaced by the projection.
                let stale_market = make_fixings_market(2_500, Some((old_date, 0.99)));
                b.iter(|| {
                    black_box(
                        project_fixings(
                            black_box(&stale_market),
                            black_box(&observations),
                            black_box(old_date),
                            black_box(new_date),
                        )
                        .expect("valid project_fixings"),
                    )
                });
            },
        );
    }

    group.finish();
}

/// Daily SOFR from January 13, 2025, climbing 10 bp a day from 3.5% to 5.9% and
/// starting over, so the 4% floor and the 5.5% cap both apply.
fn replay_fixings(days: i64) -> ScalarTimeSeries {
    let first = base_date() - time::Duration::days(2);
    ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        (0..days)
            .map(|i| {
                (
                    first + time::Duration::days(i),
                    0.035 + 0.001 * ((i + 13) % 25) as f64,
                )
            })
            .collect(),
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("valid replay fixings")
}

fn registered_market(
    id: &str,
    origin: Date,
    index_tenor: Option<Tenor>,
    integrated_rate: impl Fn(f64) -> f64,
) -> MarketContext {
    MarketContext::new()
        .insert(forward_curve(id, origin, index_tenor, integrated_rate))
        .expect("insert registered index curve")
}

/// EURIBOR about 1.5% below the USD curve.
fn euribor_rate(time: f64) -> f64 {
    rising_rate(time) - 0.015 * time
}

fn bench_replay(c: &mut Criterion) {
    let mut group = c.benchmark_group("replay");
    let q_start = base_date();
    let q_end = q_start.add_months(3).expect("valid q_end");
    let sa_end = q_start.add_months(6).expect("valid sa_end");
    let a_end = q_start.add_months(12).expect("valid a_end");
    let daily_bounds = OvernightRateConstraints {
        application: OvernightIndexConstraintApplication::Daily,
        index_floor_bp: Some(rust_decimal::Decimal::from(400)),
        index_cap_bp: Some(rust_decimal::Decimal::from(550)),
    };
    let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
    let arrears = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let shift2 = FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 };
    let cutoff2 = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 };

    let half_year = replay_fixings(183);
    let full_year = replay_fixings(367);
    // Label, period end, method, checkpoints and the fixings that cover the period.
    for (label, period_end, method, checkpoints, fixings) in [
        ("q_arrears_lb0", q_end, arrears, 10, &half_year),
        ("q_shift2", q_end, shift2, 10, &half_year),
        ("q_cutoff2", q_end, cutoff2, 10, &half_year),
        (
            "q_simple_avg",
            q_end,
            FloatingLegCompounding::SimpleAverage,
            10,
            &half_year,
        ),
        ("sa_arrears_lb0", sa_end, arrears, 20, &half_year),
        ("sa_shift2", sa_end, shift2, 20, &half_year),
        ("a_arrears_lb0", a_end, arrears, 40, &full_year),
        ("a_shift2", a_end, shift2, 40, &full_year),
    ] {
        let overnight_rate =
            |slice: &OvernightObservationSlice| fixings.get_value_exact(slice.observation_date);
        let schedule = OvernightObservationSchedule::compile(q_start, period_end, method, usny)
            .expect("valid overnight schedule");

        group.throughput(Throughput::Elements(schedule.observations().len() as u64));
        group.bench_function(BenchmarkId::new("overnight_compile", label), |b| {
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
        });

        group.bench_function(BenchmarkId::new("overnight_replay", label), |b| {
            let mut acc = schedule
                .accumulator(360.0, daily_bounds)
                .expect("valid accumulator");
            let replay = schedule
                .advance(&mut acc, period_end, overnight_rate)
                .expect("valid overnight replay");
            assert!(replay.projected_rate.is_finite());
            assert!(replay.constrained_rate.is_finite());
            b.iter(|| {
                let mut acc = black_box(&schedule)
                    .accumulator(black_box(360.0), black_box(daily_bounds))
                    .expect("valid accumulator");
                black_box(
                    black_box(&schedule)
                        .advance(&mut acc, black_box(period_end), overnight_rate)
                        .expect("valid overnight replay"),
                )
            });
        });

        // Checkpoints only matter to the compounded methods without a cutoff.
        if method != arrears && method != shift2 {
            continue;
        }
        group.throughput(Throughput::Elements(checkpoints as u64));
        group.bench_function(
            BenchmarkId::new(format!("overnight_advance_{checkpoints}cp"), label),
            |b| {
                let days = (period_end - q_start).whole_days();
                let checkpoints: Vec<Date> = (1..=checkpoints)
                    .map(|k| q_start + time::Duration::days(days * k / checkpoints))
                    .collect();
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

    for years in [5i32, 10, 30] {
        let coupons = (4 * years) as usize;
        let base = base_date();
        let maturity = maturity_of(base, years);
        group.throughput(Throughput::Elements(coupons as u64));
        group.bench_function(
            format!("registered_index_schedule/usd_sofr_{years}y_q_usny_curve25"),
            |b| {
                let market = registered_market("USD-SOFR", curve_base(base), None, rising_rate);
                let build = |market: &MarketContext| {
                    CashFlowSchedule::builder()
                        .principal(usd(1_000_000.0), base, maturity)
                        .floating_cf(FloatingCouponSpec {
                            rate_spec: sofr_rate(dec!(100)),
                            coupon_type: CouponType::Cash,
                            schedule: quarterly_sofr_schedule(),
                        })
                        .build(Some(market), Some(curve_base(base)))
                        .expect("valid USD-SOFR schedule")
                };
                let schedule = build(&market);
                assert_eq!(schedule.get_flows().len(), coupons + 2);
                assert_eq!(schedule.coupons().count(), coupons);
                assert!(schedule.get_meta().projected_fixings.len() > 60 * coupons);
                drop(schedule);
                b.iter(|| black_box(build(black_box(&market))));
            },
        );

        group.bench_function(
            format!("registered_index_schedule/eur_euribor_3m_{years}y_q_target2_curve25"),
            |b| {
                let market = registered_market(
                    "EUR-EURIBOR-3M",
                    curve_base(base),
                    Some(Tenor::quarterly()),
                    euribor_rate,
                );
                let eur_schedule = ScheduleParams {
                    calendar_id: "target2".into(),
                    adjust_accrual_dates: true,
                    ..schedule_params(Tenor::quarterly(), DayCount::Act360)
                };
                let build = |market: &MarketContext, schedule: &ScheduleParams| {
                    CashFlowSchedule::builder()
                        .principal(
                            Money::new(1_000_000.0, Currency::EUR).expect("valid EUR notional"),
                            base,
                            maturity,
                        )
                        .floating_cf(FloatingCouponSpec {
                            rate_spec: FloatingRateSpec {
                                index_id: "EUR-EURIBOR-3M".into(),
                                forward_curve_id: "EUR-EURIBOR-3M".into(),
                                index_tenor: Some(Tenor::quarterly()),
                                reset_lag_days: 2,
                                fixing_calendar_id: Some("target2".into()),
                                compounding: None,
                                overnight_basis: None,
                                ..sofr_rate(dec!(100))
                            },
                            coupon_type: CouponType::Cash,
                            schedule: schedule.clone(),
                        })
                        .build(Some(market), Some(curve_base(base)))
                        .expect("valid EUR-EURIBOR-3M schedule")
                };
                let schedule = build(&market, &eur_schedule);
                assert_eq!(schedule.get_flows().len(), coupons + 2);
                assert_eq!(schedule.coupons().count(), coupons);
                assert!(
                    schedule
                        .get_flows()
                        .iter()
                        .all(|f| f.get_amount().currency() == Currency::EUR)
                );
                assert_eq!(schedule.get_meta().projected_fixings.len(), coupons);
                drop(schedule);
                b.iter(|| black_box(build(black_box(&market), black_box(&eur_schedule))));
            },
        );
    }

    group.throughput(Throughput::Elements(290));
    group.bench_function(
        "registered_index_lookups/euribor_40_resets_and_sofr_250_pubs",
        |b| {
            let base = base_date();
            let target2 = calendar_by_id_strict("target2").expect("valid target2 calendar");
            let sofr = calendar_by_id_strict("sofr").expect("valid sofr calendar");
            let eur_curve = forward_curve(
                "EUR-EURIBOR-3M",
                curve_base(base),
                Some(Tenor::quarterly()),
                euribor_rate,
            );
            let quarter_periods: Vec<(Date, Date, f64)> = (0..40)
                .map(|quarter| {
                    let start = base.add_months(3 * quarter).expect("valid quarter start");
                    let end = base.add_months(3 * quarter + 3).expect("valid quarter end");
                    (start, end, (end - start).whole_days() as f64 / 360.0)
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
        .expect("valid compiled term coupon");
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
        let schedule = OvernightObservationSchedule::compile(q_start, q_end, cutoff2, usny)
            .expect("valid overnight schedule");
        let overnight_rate =
            |slice: &OvernightObservationSlice| half_year.get_value_exact(slice.observation_date);
        let checkpoints: [Date; 10] =
            std::array::from_fn(|k| q_start + time::Duration::days(9 * (k as i64 + 1)));
        let coupon = CompiledFloatingCoupon::compile(
            period,
            spec,
            CouponType::split(dec!(0.75)).unwrap(),
            Currency::USD,
            None,
        )
        .expect("valid compiled overnight coupon");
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
    group.throughput(Throughput::Elements(360));

    group.bench_function("prepayment_smm_360m/constant", |b| {
        let spec = PrepaymentModelSpec::constant_cpr(0.06).expect("valid model");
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
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(black_box(&spec).smm(black_box(m)).expect("valid psa smm"));
            }
        });
    });

    group.bench_function("prepayment_smm_360m/cmbs_lockout_60", |b| {
        let spec = PrepaymentModelSpec::cmbs_with_lockout(60, 0.10).expect("valid model");
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(black_box(&spec).smm(black_box(m)).expect("valid cmbs smm"));
            }
        });
    });

    group.bench_function("prepayment_smm_360m/abs", |b| {
        let spec = PrepaymentModelSpec::abs(0.0025).expect("valid model");
        b.iter(|| {
            for m in 1..=360_u32 {
                black_box(black_box(&spec).smm(black_box(m)).expect("valid abs smm"));
            }
        });
    });

    group.bench_function("default_mdr_360m/constant", |b| {
        let spec = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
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
        let spec = DefaultModelSpec::sda(1.5).expect("valid model");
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

    group.bench_function("recovery_rate_360m/flat", |b| {
        let spec = RecoveryModelSpec::with_lag(0.40, 12).expect("valid model");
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

    group.bench_function("rate_conversions_360m/annual_to_monthly", |b| {
        let rates: Vec<f64> = (0..360).map(|i| 0.005 + 0.0005 * f64::from(i)).collect();
        b.iter(|| {
            for &r in black_box(&rates) {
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
        b.iter(|| {
            for &u in black_box(&utils) {
                black_box(
                    evaluate_fee_tiers(black_box(&tiers), black_box(u)).expect("valid fee tier"),
                );
            }
        });
    });

    // Curves given month by month or year by year, over 5, 10 and 30-year pools.
    for months in [60_u32, 120, 360] {
        let years = months / 12;
        // Rises linearly from `start` to `end` over `ramp_months`, then stays flat.
        let ramp = |start: f64, end: f64, ramp_months: u32| -> Vec<f64> {
            (1..=months)
                .map(|m| {
                    start + (end - start) * f64::from(m.min(ramp_months)) / f64::from(ramp_months)
                })
                .collect()
        };
        group.throughput(Throughput::Elements(u64::from(months)));

        group.bench_function(format!("prepayment_smm_{months}m/vector_{months}"), |b| {
            let spec = PrepaymentModelSpec::vector(ramp(0.02, 0.10, 60)).expect("valid model");
            b.iter(|| {
                for m in 1..=months {
                    black_box(
                        black_box(&spec)
                            .smm(black_box(m))
                            .expect("valid vector smm"),
                    );
                }
            });
        });

        group.bench_function(
            format!("recovery_rate_{months}m/severity_vector_{months}"),
            |b| {
                let spec = RecoveryModelSpec::with_lag(0.40, 12)
                    .expect("valid model")
                    .with_severity_vector(ramp(0.50, 0.65, 120))
                    .expect("valid model");
                b.iter(|| {
                    for m in 1..=months {
                        black_box(
                            black_box(&spec)
                                .recovery_rate(black_box(m))
                                .expect("valid vector recovery"),
                        );
                    }
                });
            },
        );

        // Cumulative net loss in percent of original balance, front-loaded to 4%.
        let cumulative_loss: Vec<f64> = (1..=months)
            .map(|m| 4.0 * (f64::from(m) / f64::from(months)).powf(0.85))
            .collect();
        let timing_weights = TIMING_WEIGHTS_30Y[..years as usize].to_vec();
        for (label, spec) in [
            (
                format!("vector_{months}"),
                DefaultModelSpec::vector(ramp(0.005, 0.03, 48)),
            ),
            (
                format!("cumulative_loss_{months}"),
                DefaultModelSpec::cumulative_loss(cumulative_loss, 0.50),
            ),
            (
                format!("timing_{years}y"),
                DefaultModelSpec::timing(0.08, timing_weights),
            ),
        ] {
            let spec = spec.expect("valid model");
            group.bench_function(format!("default_mdr_{months}m/{label}"), |b| {
                b.iter(|| {
                    for month in 1..=months {
                        black_box(
                            black_box(&spec)
                                .mdr(black_box(month))
                                .expect("valid monthly default"),
                        );
                    }
                });
            });

            // Only the target-based curves scale with the surviving balance.
            if matches!(spec, DefaultModelSpec::Vector { .. }) {
                continue;
            }
            group.bench_function(
                format!("default_mdr_with_survival_{months}m/{label}"),
                |b| {
                    let survivals: Vec<f64> = (0..months)
                        .map(|elapsed| {
                            1.0 - spec
                                .cumulative_default_fraction(elapsed)
                                .expect("valid cumulative default")
                                .expect("target-based curve")
                        })
                        .collect();
                    b.iter(|| {
                        for (month, &survival) in (1..=months).zip(&survivals) {
                            black_box(
                                black_box(&spec)
                                    .mdr_with_survival(black_box(month), black_box(survival))
                                    .expect("valid monthly default"),
                            );
                        }
                    });
                },
            );
        }
    }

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
