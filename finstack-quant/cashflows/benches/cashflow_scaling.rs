//! Scaling guards for `finstack-quant-cashflows`.
//!
//! Complements `cashflow_hot_paths.rs` (complete calls and structured programs)
//! by measuring how the cost of one operation grows with schedule length.
//! Throughput counts coupons, amortization rows, cashflow rows, or
//! accrued-interest queries as documented for each group.
//!
//! ```sh
//! mise run rust-bench-crate -- finstack-quant-cashflows cashflow_scaling
//! ```

#[path = "support/common.rs"]
mod common;

#[path = "support/schedules.rs"]
mod schedules;

#[path = "support/accrual_workloads.rs"]
mod accrual_workloads;

use common::{base_date, curve_base, forward_curve, maturity_of, schedule_params, usd};
use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::aggregation::cash_total;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowRow, CashFlowSchedule, CouponType, FixedCouponSpec,
    FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec, LevelPaymentResetPolicy,
    PrincipalExchange, ScheduleParams,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use schedules::{fixed_spec, require_rows};
use std::hint::black_box;

const LEVEL_PAYMENT_INDEX_ID: &str = "USD-FLOAT-1M";

fn count_kind(schedule: &CashFlowSchedule, kind: CFKind) -> usize {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == kind)
        .count()
}

/// 6% ACT/365F monthly coupon paid on the unadjusted 15th.
fn monthly_spec() -> FixedCouponSpec {
    FixedCouponSpec {
        schedule: ScheduleParams {
            business_day_convention: BusinessDayConvention::Unadjusted,
            ..schedule_params(Tenor::monthly(), DayCount::Act365F)
        },
        ..fixed_spec(Tenor::monthly())
    }
}

fn monthly_schedule(base: Date, years: i32) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(usd(1_000_000.0), base, maturity_of(base, years))
        .fixed_cf(monthly_spec())
        .build(None, None)
        .expect("valid monthly schedule")
}

fn adjusted_schedule(
    base: Date,
    years: i32,
    adjust_accrual_dates: bool,
    payment_lag_days: i32,
) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(usd(1_000_000.0), base, maturity_of(base, years))
        .fixed_cf(FixedCouponSpec {
            schedule: ScheduleParams {
                calendar_id: "usny".into(),
                payment_lag_days,
                adjust_accrual_dates,
                ..schedule_params(Tenor::quarterly(), DayCount::Act365F)
            },
            ..fixed_spec(Tenor::quarterly())
        })
        .build(None, None)
        .expect("valid adjusted schedule")
}

fn floating_term_schedule(base: Date, years: i32, market: &MarketContext) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(usd(1_000_000.0), base, maturity_of(base, years))
        .floating_cf(schedules::term_float_spec(Tenor::quarterly()))
        .build(Some(market), Some(curve_base(base)))
        .expect("valid term schedule")
}

fn monthly_float_spec(spread_bp: Decimal) -> FloatingCouponSpec {
    let term = schedules::term_float_spec(Tenor::monthly());
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: LEVEL_PAYMENT_INDEX_ID.into(),
            forward_curve_id: Some(LEVEL_PAYMENT_INDEX_ID.into()),
            spread_bp,
            index_tenor: Some(Tenor::monthly()),
            index_day_count: Some(DayCount::Act360),
            ..term.rate_spec
        },
        ..term
    }
}

fn monthly_forward_market(base: Date, integrated_rate: impl Fn(f64) -> f64) -> MarketContext {
    MarketContext::new()
        .insert(forward_curve(
            LEVEL_PAYMENT_INDEX_ID,
            curve_base(base),
            Some(Tenor::monthly()),
            integrated_rate,
        ))
        .expect("insert monthly forward curve")
}

/// A 10-year quarterly bullet, or a 15 or 30-year monthly amortizing loan.
fn sized_schedule(base: Date, rows: usize) -> CashFlowSchedule {
    match rows {
        42 => schedules::fixed_schedule(base, 10, Tenor::quarterly()),
        360 => schedules::amortizing_monthly_schedule(base, 180, PrincipalExchange::None, 0),
        720 => schedules::amortizing_monthly_schedule(base, 360, PrincipalExchange::None, 0),
        other => panic!("unsupported scaling row count fixture: {other}"),
    }
}

/// One query date every 30 days, starting 15 days after issue.
fn exercise_dates(base: Date, count: u64) -> Vec<Date> {
    let dates: Vec<Date> = (0..count)
        .map(|i| base + time::Duration::days((i as i64) * 30 + 15))
        .collect();
    assert!(dates.windows(2).all(|pair| pair[0] < pair[1]));
    dates
}

/// Business-day adjustment of payment and accrual dates on the USNY calendar.
fn bench_adjustment_axes(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_adjustment_axes");
    for (label, adjust_accruals, lag) in [
        ("payment_only", false, 0),
        ("accrual_adjusted", true, 0),
        ("accrual_adjusted_lag2", true, 2),
    ] {
        for years in [5i32, 10, 30] {
            let n = (years * 4) as usize;
            group.throughput(Throughput::Elements(n as u64));
            group.bench_with_input(BenchmarkId::new(label, n), &years, |b, &y| {
                let base = base_date();
                require_rows(&adjusted_schedule(base, y, adjust_accruals, lag), n + 2);
                b.iter(|| {
                    black_box(adjusted_schedule(
                        black_box(base),
                        black_box(y),
                        black_box(adjust_accruals),
                        black_box(lag),
                    ))
                });
            });
        }
    }
    group.finish();
}

/// Schedule build must stay linear in coupon count.
///
/// Regression signal: ns-per-coupon should be roughly flat across sizes.
fn bench_build_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_monthly");

    for years in [5i32, 10, 20, 40] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let base = base_date();
            require_rows(&monthly_schedule(base, y), n as usize + 2);
            b.iter(|| black_box(monthly_schedule(black_box(base), black_box(y))));
        });
    }
    group.finish();
}

/// Construction with amortization must avoid scanning all boundaries per period.
fn bench_amortizing_build_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_amortizing_monthly");
    for years in [5i32, 10, 20, 40] {
        let coupons = (years * 12) as usize;
        group.throughput(Throughput::Elements(coupons as u64));
        group.bench_with_input(BenchmarkId::from_parameter(coupons), &years, |b, &y| {
            let base = base_date();
            // Configuration remains outside timing; build still compiles/projects each call.
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(usd(1_000_000.0), base, maturity_of(base, y))
                .amortization(AmortizationSpec::LinearTo {
                    final_notional: usd(0.0),
                })
                .fixed_cf(monthly_spec());
            let schedule = builder.build(None, None).expect("valid amortizing build");
            require_rows(&schedule, coupons * 2 + 1);
            assert_eq!(schedule.coupons().count(), coupons);
            assert_eq!(count_kind(&schedule, CFKind::Amortization), coupons);
            drop(schedule);
            b.iter(|| {
                black_box(
                    black_box(&builder)
                        .build(None, None)
                        .expect("valid amortizing build"),
                )
            });
        });
    }
    group.finish();
}

/// Level-payment amortization scaling across fixed, floating re-amortized, and
/// negative-amortizing schedules.
fn bench_level_payment_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_level_payment_monthly");

    for years in [5i32, 10, 20, 30] {
        let n = (years * 12) as usize;
        group.throughput(Throughput::Elements(n as u64));

        group.bench_with_input(BenchmarkId::new("fixed", n), &years, |b, &y| {
            let base = base_date();
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(usd(1_000_000.0), base, maturity_of(base, y))
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: None,
                    amortization_periods: None,
                    reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                })
                .fixed_cf(monthly_spec());
            let schedule = builder
                .build(None, None)
                .expect("valid fixed level payment");
            require_rows(&schedule, 2 * n + 1);
            assert_eq!(schedule.coupons().count(), n);
            assert_eq!(count_kind(&schedule, CFKind::Amortization), n);
            assert_eq!(count_kind(&schedule, CFKind::Notional), 1);
            drop(schedule);
            b.iter(|| {
                black_box(
                    black_box(&builder)
                        .build(None, None)
                        .expect("valid fixed level payment"),
                )
            });
        });

        group.bench_with_input(
            BenchmarkId::new("floating_reamortize_curve25", n),
            &years,
            |b, &y| {
                let base = base_date();
                // Forward rate climbing from 3% today to 7% in 35 years.
                let market =
                    monthly_forward_market(base, |time| 0.03 * time + 0.04 * time * time / 70.0);
                let mut builder = CashFlowSchedule::builder();
                let _ = builder
                    .principal(usd(1_000_000.0), base, maturity_of(base, y))
                    .amortization(AmortizationSpec::LevelPayment {
                        start: None,
                        end: None,
                        final_notional: None,
                        amortization_periods: None,
                        reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                    })
                    .floating_cf(monthly_float_spec(dec!(150)));
                let schedule = builder
                    .build(Some(&market), Some(curve_base(base)))
                    .expect("valid floating reamortize level payment");
                require_rows(&schedule, 2 * n + 1);
                assert_eq!(schedule.coupons().count(), n);
                drop(schedule);
                b.iter(|| {
                    black_box(
                        black_box(&builder)
                            .build(Some(black_box(&market)), Some(curve_base(base)))
                            .expect("valid floating reamortize level payment"),
                    )
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("floating_neg_amort_curve25", n),
            &years,
            |b, &y| {
                let base = base_date();
                // 2% for a year, then 7.5%, so the first payment stops covering interest.
                let market = monthly_forward_market(base, |time| {
                    0.02 * time.min(1.0) + 0.075 * (time - 1.0).max(0.0)
                });
                let mut builder = CashFlowSchedule::builder();
                let _ = builder
                    .principal(usd(1_000_000.0), base, maturity_of(base, y))
                    .amortization(AmortizationSpec::LevelPayment {
                        start: None,
                        end: None,
                        final_notional: None,
                        amortization_periods: Some(360),
                        reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
                    })
                    .floating_cf(monthly_float_spec(dec!(50)));
                let schedule = builder
                    .build(Some(&market), Some(curve_base(base)))
                    .expect("valid floating neg-amort level payment");
                assert_eq!(schedule.coupons().count(), n);
                drop(schedule);
                b.iter(|| {
                    black_box(
                        black_box(&builder)
                            .build(Some(black_box(&market)), Some(curve_base(base)))
                            .expect("valid floating neg-amort level payment"),
                    )
                });
            },
        );
    }

    group.finish();
}

/// Day-count convention scaling on a real USNY calendar over 5Y..30Y monthly schedules.
fn bench_day_count_scaling(c: &mut Criterion) {
    const DAY_COUNTS: [(&str, DayCount); 4] = [
        ("act_365f", DayCount::Act365F),
        ("30_360", DayCount::Thirty360),
        ("act_act_isma", DayCount::ActActIsma),
        ("bus_252", DayCount::Bus252),
    ];

    let mut group = c.benchmark_group("scaling_build_day_counts");
    for (label, day_count) in DAY_COUNTS {
        for years in [5i32, 10, 20, 30] {
            let n = (years * 12) as usize;
            group.throughput(Throughput::Elements(n as u64));
            group.bench_with_input(BenchmarkId::new(label, n), &years, |b, &y| {
                let base = base_date();
                let maturity = maturity_of(base, y);

                let build = |base: Date, maturity: Date, day_count: DayCount| {
                    CashFlowSchedule::builder()
                        .principal(usd(1_000_000.0), base, maturity)
                        .fixed_cf(FixedCouponSpec {
                            coupon_type: CouponType::Cash,
                            rate: dec!(0.06),
                            schedule: ScheduleParams {
                                calendar_id: "usny".into(),
                                ..schedule_params(Tenor::monthly(), day_count)
                            },
                        })
                        .expect("valid fixed cf")
                        .build(None, None)
                        .expect("valid day-count scaling schedule")
                };
                let schedule = build(base, maturity, day_count);
                require_rows(&schedule, n + 2);
                assert_eq!(schedule.get_day_count(), day_count);
                assert_eq!(schedule.coupons().count(), n);
                drop(schedule);
                b.iter(|| {
                    black_box(build(
                        black_box(base),
                        black_box(maturity),
                        black_box(day_count),
                    ))
                });
            });
        }
    }
    group.finish();
}

/// Cost of a single accrued-interest query, halfway through the schedule.
fn bench_accrued_single(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_accrued_single_query");

    for years in [5i32, 10, 20, 40] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::new("mid_life", n), &years, |b, &y| {
            let base = base_date();
            let cfg = AccrualConfig::default();
            let as_of =
                base.add_months(6 * y).expect("valid query month") + time::Duration::days(15);
            let schedule = monthly_schedule(base, y);
            b.iter(|| {
                black_box(
                    accrued_interest(
                        black_box(&schedule),
                        black_box(as_of),
                        finstack_quant_core::currency::Currency::USD,
                        black_box(&cfg),
                    )
                    .expect("valid single accrued query")
                    .amount(),
                )
            });
        });
    }
    group.finish();
}

/// Accrued interest once per exercise date: rebuild vs prebuilt [`AccrualIndex`].
fn bench_accrued_per_exercise_date(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_accrued_per_exercise_date");

    for years in [5i32, 10, 20, 40] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        for (label, rebuild) in [("per_call_rebuild", true), ("prebuilt_index", false)] {
            group.bench_with_input(BenchmarkId::new(label, n), &years, |b, &y| {
                let base = base_date();
                let cfg = AccrualConfig::default();
                let schedule = monthly_schedule(base, y);
                let exercise_dates = exercise_dates(base, n);
                if rebuild {
                    b.iter(|| {
                        for &date in &exercise_dates {
                            black_box(
                                accrued_interest(
                                    black_box(&schedule),
                                    black_box(date),
                                    finstack_quant_core::currency::Currency::USD,
                                    black_box(&cfg),
                                )
                                .expect("valid accrued query")
                                .amount(),
                            );
                        }
                    });
                } else {
                    b.iter(|| {
                        // One reusable index is deliberately prepared inside each operation.
                        let index = AccrualIndex::build(
                            black_box(&schedule),
                            finstack_quant_core::currency::Currency::USD,
                            black_box(&cfg),
                        )
                        .expect("valid accrual index");

                        for &date in &exercise_dates {
                            black_box(
                                index
                                    .get_accrued(black_box(date))
                                    .expect("valid indexed accrued query")
                                    .amount(),
                            );
                        }
                    });
                }
            });
        }
    }
    group.finish();
}

/// Isolated `AccrualIndex::build` cost without query overhead.
fn bench_accrual_index_build(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_accrual_index_build");

    for years in [5i32, 10, 20, 40] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let cfg = AccrualConfig::default();
            let schedule = monthly_schedule(base_date(), y);
            b.iter(|| {
                black_box(
                    AccrualIndex::build(
                        black_box(&schedule),
                        finstack_quant_core::currency::Currency::USD,
                        black_box(&cfg),
                    )
                    .expect("valid accrual index"),
                )
            });
        });
    }
    group.finish();
}

/// Pure cached `AccrualIndex::get_accrued` query sweep (index built outside timing).
fn bench_accrual_cached_query(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_accrual_cached_query");

    for years in [5i32, 10, 20, 40] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let base = base_date();
            let cfg = AccrualConfig::default();
            let schedule = monthly_schedule(base, y);
            let exercise_dates = exercise_dates(base, n);
            let index = AccrualIndex::build(&schedule, &cfg).expect("valid accrual index");
            b.iter(|| {
                for &date in black_box(&exercise_dates) {
                    black_box(
                        black_box(&index)
                            .get_accrued(black_box(date))
                            .expect("valid cached query")
                            .amount(),
                    );
                }
            });
        });
    }
    group.finish();
}

fn bench_build_overnight_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_overnight_quarterly");

    for years in [5i32, 10, 30] {
        let n = (years * 4) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::new("curve25", n), &years, |b, &y| {
            let base = base_date();
            let market = common::forward_market(base);
            let method = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
            require_rows(
                &schedules::overnight_schedule(base, y, method, &market),
                n as usize + 2,
            );
            b.iter(|| {
                black_box(schedules::overnight_schedule(
                    black_box(base),
                    black_box(y),
                    black_box(method),
                    black_box(&market),
                ))
            });
        });
    }
    group.finish();
}

fn bench_floating_term_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_floating_term");

    for years in [5i32, 10, 30] {
        let n = (years * 4) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::new("curve25", n), &years, |b, &y| {
            let base = base_date();
            let market = common::forward_market(base);
            require_rows(&floating_term_schedule(base, y, &market), n as usize + 2);
            b.iter(|| {
                black_box(floating_term_schedule(
                    black_box(base),
                    black_box(y),
                    black_box(&market),
                ))
            });
        });
    }
    group.finish();
}

fn bench_outstanding_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_outstanding_by_date");

    for n in [40usize, 80, 120] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            let schedule = schedules::installment_schedule(base_date(), n);
            require_rows(&schedule, n);
            b.iter(|| {
                black_box(
                    black_box(&schedule)
                        .outstanding_by_date()
                        .expect("valid balance replay"),
                )
            });
        });
    }
    group.finish();
}

fn bench_cash_total_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_cash_total");

    for n in [120usize, 1_000, 10_000] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let base = base_date();
            let flows: Vec<(Date, Money)> = (0..n)
                .map(|i| {
                    let date = base + time::Duration::days(i as i64 + 1);
                    let amount = Money::from_decimal(
                        Decimal::new(100_000_i64 + (i as i64 % 997), 2),
                        Currency::USD,
                    );
                    (date, amount)
                })
                .collect();
            b.iter(|| {
                black_box(
                    cash_total(black_box(&flows), black_box(Currency::USD))
                        .expect("valid checked sum"),
                )
            });
        });
    }
    group.finish();
}

fn bench_calendar_year_ladder_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_calendar_year_ladder");

    for n in [42usize, 360, 720] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("schedule", n), &n, |b, &n| {
            let schedule = sized_schedule(base_date(), n);
            assert_eq!(schedule.get_flows().len(), n);
            b.iter(|| {
                black_box(
                    black_box(&schedule)
                        .calendar_year_ladder()
                        .expect("valid schedule ladder"),
                )
            });
        });
    }
    group.finish();
}

fn bench_to_table_and_from_rows_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_to_table_and_from_rows");

    for n in [42usize, 360, 720] {
        group.throughput(Throughput::Elements(n as u64));

        group.bench_with_input(
            BenchmarkId::new("to_table_no_outstanding", n),
            &n,
            |b, &n| {
                let schedule = sized_schedule(base_date(), n);
                assert_eq!(schedule.get_flows().len(), n);
                let table = schedule.to_table(false).expect("valid table export");
                table.validate().expect("valid exported table");
                assert_eq!(table.get_row_count(), n);
                assert_eq!(table.get_columns().len(), 11);
                assert!(table.column("outstanding").is_none());
                assert!(table.column("accrual").is_some());
                drop(table);
                b.iter(|| {
                    black_box(
                        black_box(&schedule)
                            .to_table(black_box(false))
                            .expect("valid table export"),
                    )
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("to_table_with_outstanding", n),
            &n,
            |b, &n| {
                let schedule = sized_schedule(base_date(), n);
                assert_eq!(schedule.get_flows().len(), n);
                let table = schedule
                    .to_table(true)
                    .expect("valid table export with outstanding");
                table.validate().expect("valid exported table");
                assert_eq!(table.get_row_count(), n);
                assert_eq!(table.get_columns().len(), 12);
                let outstanding_col = table.column("outstanding").expect("outstanding column");
                match &outstanding_col.data {
                    TableColumnData::Float64(vals) => {
                        assert_eq!(vals.len(), n);
                    }
                    other => panic!("expected Float64 outstanding column, got {other:?}"),
                }
                drop(table);
                b.iter(|| {
                    black_box(
                        black_box(&schedule)
                            .to_table(black_box(true))
                            .expect("valid table export with outstanding"),
                    )
                });
            },
        );

        group.bench_with_input(BenchmarkId::new("from_rows", n), &n, |b, &n| {
            let schedule = sized_schedule(base_date(), n);
            assert_eq!(schedule.get_flows().len(), n);
            let mut rows: Vec<CashFlowRow> = schedule
                .get_flows()
                .iter()
                .map(|cf| CashFlowRow {
                    date: cf.get_date(),
                    reset_date: cf.get_reset_date(),
                    amount: cf.get_amount().amount_decimal(),
                    currency: cf.get_amount().currency(),
                    kind: cf.get_kind(),
                    accrual_factor: cf.get_accrual_factor(),
                    rate: cf.get_rate(),
                    accrual: cf.get_accrual().clone(),
                    principal_delta: cf.get_principal_delta(),
                    principal_date: cf.get_balance_date(),
                    settlement_source: cf.get_settlement_source().cloned(),
                })
                .collect();
            rows.reverse();
            assert!(!rows.windows(2).all(|w| w[0].date <= w[1].date));
            let notional = schedule.get_opening().copied();

            let meta = schedule.get_meta().clone();
            b.iter_batched(
                || (notional, meta.clone()),
                |(n, m)| {
                    black_box(
                        CashFlowSchedule::from_rows(black_box(&rows), black_box(n), black_box(m))
                            .expect("valid from_rows"),
                    )
                },
                BatchSize::LargeInput,
            );
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_build_scaling,
    bench_amortizing_build_scaling,
    bench_level_payment_scaling,
    bench_day_count_scaling,
    bench_adjustment_axes,
    bench_build_overnight_scaling,
    bench_floating_term_scaling,
    bench_accrued_single,
    bench_accrued_per_exercise_date,
    bench_accrual_index_build,
    bench_accrual_cached_query,
    accrual_workloads::register,
    bench_outstanding_scaling,
    bench_cash_total_scaling,
    bench_calendar_year_ladder_scaling,
    bench_to_table_and_from_rows_scaling,
);
criterion_main!(benches);
