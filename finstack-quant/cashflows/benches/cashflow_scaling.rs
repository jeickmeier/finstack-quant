//! Scaling guards for `finstack-quant-cashflows`.
//!
//! Complements `cashflow_hot_paths.rs` (absolute cost at one size) by measuring
//! how cost grows with schedule length. Throughput counts coupons, synthetic
//! amortization rows, cashflow rows, or accrued-interest queries as documented
//! for each group.
//!
//! ```sh
//! mise run rust-bench-crate -- finstack-quant-cashflows cashflow_scaling
//! ```

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/fixtures.rs"]
mod fixtures;

#[path = "support/checks.rs"]
mod checks;

#[path = "support/accrual_workloads.rs"]
mod accrual_workloads;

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
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::collections::BTreeMap;
use std::hint::black_box;

const LEVEL_PAYMENT_INDEX_ID: &str = "USD-FLOAT-1M";

fn check_amortizing_monthly(schedule: &CashFlowSchedule, base: Date, coupons: usize) {
    checks::rows(schedule, coupons * 2 + 1);
    let coupon_rows: Vec<_> = schedule.coupons().collect();
    let principal_rows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Amortization)
        .collect();
    assert_eq!(coupon_rows.len(), coupons);
    assert_eq!(principal_rows.len(), coupons);
    assert_eq!(schedule.get_meta().issue_date, Some(base));
    let dates = checks::fixed_rows("monthly");
    let refs: BTreeMap<usize, (f64, Vec<f64>)> =
        serde_json::from_str(include_str!("data/amortization.json")).unwrap();
    let (repayment, amounts) = &refs[&coupons];
    assert_eq!(amounts.len(), coupons);
    assert_eq!(schedule.get_meta().maturity, Some(dates[coupons - 1].end));
    for (i, (coupon, principal)) in coupon_rows.iter().zip(&principal_rows).enumerate() {
        let (start, end) = (dates[i].start, dates[i].end);
        let accrual = coupon
            .get_accrual()
            .as_ref()
            .expect("monthly coupon accrual metadata");
        assert_eq!((accrual.get_start(), accrual.get_end()), (start, end));
        assert_eq!(coupon.get_date(), end);
        assert_eq!(principal.get_date(), end);
        assert_eq!(
            principal
                .get_balance_date()
                .expect("principal row balance date"),
            end
        );
        checks::close(coupon.get_amount().amount(), amounts[i], 1e-6);
        checks::close(principal.get_amount().amount(), *repayment, 1e-6);
    }
    checks::close(
        schedule
            .outstanding_by_date()
            .unwrap()
            .last()
            .unwrap()
            .1
            .amount(),
        0.0,
        1e-6,
    );
}

fn monthly_float_spec(spread_bp: Decimal) -> FloatingCouponSpec {
    FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: LEVEL_PAYMENT_INDEX_ID.into(),
            forward_curve_id: Some(LEVEL_PAYMENT_INDEX_ID.into()),
            spread_bp,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: Some(DayCount::Act360),
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    }
}

fn make_sized_schedule(base: Date, rows: usize) -> CashFlowSchedule {
    match rows {
        42 => fixtures::make_fixed_schedule(base, 10, Tenor::quarterly()),
        360 => fixtures::make_amortizing_monthly_schedule(base, 180, PrincipalExchange::None, 0),
        1_000 => fixtures::make_amortizing_monthly_schedule(base, 500, PrincipalExchange::None, 0),
        other => panic!("unsupported scaling row count fixture: {other}"),
    }
}

/// Fixed-size business-day adjustment axes; this is not a length sweep.
fn bench_adjustment_axes(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_adjustment_axes_20y_q");
    group.throughput(Throughput::Elements(80));

    for (label, adjust_accruals, lag) in [
        ("payment_only", false, 0),
        ("accrual_adjusted", true, 0),
        ("accrual_adjusted_lag2", true, 2),
    ] {
        group.bench_with_input(BenchmarkId::from_parameter(label), &label, |b, _| {
            let base = fixtures::base_date();
            let schedule = fixtures::build_adjusted(base, 20, adjust_accruals, lag);
            checks::fixed_bullet(&schedule, base, 80, label);
            drop(schedule);
            b.iter(|| {
                black_box(fixtures::build_adjusted(
                    black_box(base),
                    black_box(20),
                    black_box(adjust_accruals),
                    black_box(lag),
                ))
            });
        });
    }
    group.finish();
}

/// Schedule build must stay linear in coupon count.
///
/// Regression signal: ns-per-coupon should be roughly flat across sizes.
fn bench_build_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_monthly");

    for years in [5i32, 10, 20, 40, 80] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let base = fixtures::base_date();
            let schedule = fixtures::build_monthly(base, y);
            checks::fixed_bullet(&schedule, base, n as usize, "monthly");
            drop(schedule);
            b.iter(|| black_box(fixtures::build_monthly(black_box(base), black_box(y))));
        });
    }
    group.finish();
}

/// Construction with amortization must avoid scanning all boundaries per period.
fn bench_amortizing_build_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_build_amortizing_monthly");
    for years in [5i32, 10, 20, 40, 80] {
        let coupons = (years * 12) as u64;
        group.throughput(Throughput::Elements(coupons));
        group.bench_with_input(BenchmarkId::from_parameter(coupons), &years, |b, &y| {
            let base = fixtures::base_date();
            let maturity = fixtures::maturity_of(base, y);
            // Configuration remains outside timing; build still compiles/projects each call.
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(
                    Money::new(1_000_000.0, Currency::USD).unwrap(),
                    base,
                    base,
                    maturity,
                )
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(AmortizationSpec::LinearTo {
                    final_notional: Money::new(0.0, Currency::USD).unwrap(),
                })
                .expect("valid amortization")
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.06),
                    schedule: ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: Tenor::monthly(),
                            business_day_convention: BusinessDayConvention::Unadjusted,
                            calendar_id: Some("weekends_only".into()),
                            day_count: DayCount::Act365F,
                            stub: StubKind::None,
                            grid: finstack_quant_core::dates::GridMode::Natural,
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )
                    .expect("valid schedule conventions"),
                })
                .expect("valid fixed cf");
            let schedule = builder.build(None, None).expect("valid amortizing build");
            check_amortizing_monthly(&schedule, base, coupons as usize);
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
            let base = fixtures::base_date();
            let maturity = fixtures::maturity_of(base, y);
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    base,
                    maturity,
                )
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: None,
                    amortization_periods: None,
                    reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                })
                .expect("valid amortization")
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.06),
                    schedule: ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: Tenor::monthly(),
                            day_count: DayCount::Act365F,
                            business_day_convention: BusinessDayConvention::Unadjusted,
                            calendar_id: Some("weekends_only".into()),
                            stub: StubKind::None,
                            grid: finstack_quant_core::dates::GridMode::Natural,
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )
                    .expect("valid schedule conventions"),
                })
                .expect("valid fixed cf");
            let preflight = builder
                .build(None, None)
                .expect("valid fixed level payment");
            checks::rows(&preflight, 2 * n + 1);
            let coupons: Vec<_> = preflight.coupons().collect();
            let amorts: Vec<_> = preflight
                .get_flows()
                .iter()
                .filter(|f| f.get_kind() == CFKind::Amortization)
                .collect();
            let notionals = preflight
                .get_flows()
                .iter()
                .filter(|f| f.get_kind() == CFKind::Notional)
                .count();
            assert_eq!(coupons.len(), n);
            assert_eq!(amorts.len(), n);
            assert_eq!(notionals, 1);
            let refs: BTreeMap<usize, Vec<(f64, f64)>> =
                serde_json::from_str(include_str!("data/level.json")).unwrap();
            let expected = &refs[&n];
            assert_eq!(expected.len(), n);
            for ((coupon, amort), &(interest, principal)) in
                coupons.iter().zip(&amorts).zip(expected)
            {
                checks::close(coupon.get_amount().amount(), interest, 1e-6);
                checks::close(amort.get_amount().amount(), principal, 1e-6);
            }
            checks::close(
                preflight
                    .outstanding_by_date()
                    .expect("valid fixed level-payment balances")
                    .last()
                    .expect("final balance")
                    .1
                    .amount(),
                0.0,
                1e-6,
            );
            drop(preflight);
            b.iter(|| {
                black_box(
                    black_box(&builder)
                        .build(None, None)
                        .expect("valid fixed level payment"),
                )
            });
        });

        group.bench_with_input(
            BenchmarkId::new("floating_reamortize", n),
            &years,
            |b, &y| {
                let base = fixtures::base_date();
                let maturity = fixtures::maturity_of(base, y);
                let market =
                    fixtures::make_sloped_monthly_forward_market(base, LEVEL_PAYMENT_INDEX_ID);
                let mut builder = CashFlowSchedule::builder();
                let _ = builder
                    .principal(
                        Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                        base,
                        base,
                        maturity,
                    )
                    .expect("valid principal")
                    .principal_exchange(
                        finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                    )
                    .expect("valid principal exchange")
                    .amortization(AmortizationSpec::LevelPayment {
                        start: None,
                        end: None,
                        final_notional: None,
                        amortization_periods: None,
                        reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                    })
                    .expect("valid amortization")
                    .floating_cf(monthly_float_spec(dec!(150)))
                    .expect("valid floating cf");
                let preflight = builder
                    .build(Some(&market), Some(fixtures::curve_base(base)))
                    .expect("valid floating reamortize level payment");
                checks::rows(&preflight, 2 * n + 1);
                assert_eq!(preflight.coupons().count(), n);
                let amort_flows: Vec<_> = preflight
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_kind() == CFKind::Amortization)
                    .collect();
                let pik_count = preflight
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_kind() == CFKind::Pik)
                    .count();
                assert_eq!(amort_flows.len(), n);
                assert_eq!(pik_count, 0);
                checks::close(
                    cash_total(
                        &amort_flows
                            .iter()
                            .map(|f| (f.get_date(), f.get_amount()))
                            .collect::<Vec<_>>(),
                        Currency::USD,
                    )
                    .unwrap()
                    .amount(),
                    1_000_000.0,
                    1e-4,
                );
                checks::close(
                    preflight
                        .outstanding_by_date()
                        .expect("valid floating reamortize balances")
                        .last()
                        .expect("final balance")
                        .1
                        .amount(),
                    0.0,
                    1e-6,
                );
                drop(preflight);
                b.iter(|| {
                    black_box(
                        black_box(&builder)
                            .build(Some(black_box(&market)), Some(fixtures::curve_base(base)))
                            .expect("valid floating reamortize level payment"),
                    )
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new("floating_neg_amort", n),
            &years,
            |b, &y| {
                let base = fixtures::base_date();
                let maturity = fixtures::maturity_of(base, y);
                let market =
                    fixtures::make_neg_amort_monthly_forward_market(base, LEVEL_PAYMENT_INDEX_ID);
                let mut builder = CashFlowSchedule::builder();
                let _ = builder
                    .principal(
                        Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                        base,
                        base,
                        maturity,
                    )
                    .expect("valid principal")
                    .principal_exchange(
                        finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                    )
                    .expect("valid principal exchange")
                    .amortization(AmortizationSpec::LevelPayment {
                        start: None,
                        end: None,
                        final_notional: None,
                        amortization_periods: Some(360),
                        reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
                    })
                    .expect("valid amortization")
                    .floating_cf(monthly_float_spec(dec!(50)))
                    .expect("valid floating cf");
                let preflight = builder
                    .build(Some(&market), Some(fixtures::curve_base(base)))
                    .expect("valid floating neg-amort level payment");
                preflight.validate().expect("valid neg amort schedule");
                assert_eq!(preflight.coupons().count(), n);
                let pik_count = preflight
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_kind() == CFKind::Pik)
                    .count();
                let amort_count = preflight
                    .get_flows()
                    .iter()
                    .filter(|f| f.get_kind() == CFKind::Amortization)
                    .count();
                assert!(pik_count >= n - 14);
                assert!(amort_count > 0);
                let balloon = preflight
                    .get_flows()
                    .iter()
                    .rev()
                    .find(|f| f.get_kind() == CFKind::Notional)
                    .expect("maturity balloon")
                    .get_amount()
                    .amount();
                assert!(balloon.is_finite() && balloon > 1_000_000.0 && balloon < 10_000_000.0);
                checks::close(
                    preflight
                        .outstanding_by_date()
                        .expect("valid neg-amort balances")
                        .last()
                        .expect("final balance")
                        .1
                        .amount(),
                    0.0,
                    1e-6,
                );
                drop(preflight);
                b.iter(|| {
                    black_box(
                        black_box(&builder)
                            .build(Some(black_box(&market)), Some(fixtures::curve_base(base)))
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
                let base = fixtures::base_date();
                let maturity = fixtures::maturity_of(base, y);

                let build = |base: Date, maturity: Date, dc: DayCount| {
                    CashFlowSchedule::builder()
                        .principal(
                            Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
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
                        .fixed_cf(FixedCouponSpec {
                            coupon_type: CouponType::Cash,
                            rate: dec!(0.06),
                            schedule: ScheduleParams::new(
                                finstack_quant_cashflows::builder::ScheduleParamsInput {
                                    frequency: Tenor::monthly(),
                                    day_count: dc,
                                    business_day_convention:
                                        BusinessDayConvention::ModifiedFollowing,
                                    calendar_id: Some("usny".into()),
                                    stub: StubKind::None,
                                    grid: finstack_quant_core::dates::GridMode::Natural,
                                    payment_lag_days: 0,
                                    adjust_accrual_dates: false,
                                },
                            )
                            .expect("valid schedule conventions"),
                        })
                        .expect("valid fixed cf")
                        .build(None, None)
                        .expect("valid day-count scaling schedule")
                };
                let preflight = build(base, maturity, day_count);
                checks::rows(&preflight, n + 2);

                assert_eq!(preflight.coupons().count(), n);
                let refs: Vec<[f64; 4]> =
                    serde_json::from_str(include_str!("data/monthly.json")).unwrap();
                assert!(refs.len() >= n);
                for (coupon, [act, act_coupon, bus, bus_coupon]) in preflight.coupons().zip(refs) {
                    assert_eq!(
                        coupon.get_accrual().as_ref().unwrap().get_day_count(),
                        day_count
                    );
                    let (fraction, amount) = match day_count {
                        DayCount::Act365F => (act, act_coupon),
                        DayCount::Thirty360 | DayCount::ActActIsma => {
                            (0.083_333_333_333_333_33, 5_000.)
                        }
                        DayCount::Bus252 => (bus, bus_coupon),
                        _ => unreachable!(),
                    };
                    checks::close(coupon.get_accrual_factor(), fraction, 1e-12);
                    checks::close(coupon.get_amount().amount(), amount, 1e-7);
                }
                drop(preflight);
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

/// Cost of a single accrued-interest query against schedule length.
fn bench_accrued_single(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_accrued_single_query");

    for years in [5i32, 10, 20, 40] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let base = fixtures::base_date();
            let cfg = [];
            let as_of = base + time::Duration::days(400);
            let schedule = fixtures::build_monthly(base, y);
            checks::fixed_bullet(&schedule, base, n as usize, "monthly");
            checks::close(
                accrued_interest(
                    &schedule,
                    as_of,
                    finstack_quant_core::currency::Currency::USD,
                    &cfg,
                )
                .expect("valid single accrued query")
                .amount(),
                657.534_246_575_342_4,
                1e-7,
            );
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
                let base = fixtures::base_date();
                let cfg = [];
                let schedule = fixtures::build_monthly(base, y);
                checks::fixed_bullet(&schedule, base, n as usize, "monthly");
                let exercise_dates: Vec<Date> = (0..n)
                    .map(|i| base + time::Duration::days((i as i64) * 30 + 15))
                    .collect();
                assert_eq!(exercise_dates.len(), n as usize);
                assert!(exercise_dates.windows(2).all(|pair| pair[0] < pair[1]));
                let index = AccrualIndex::build(
                    &schedule,
                    finstack_quant_core::currency::Currency::USD,
                    &cfg,
                )
                .expect("valid accrual index");
                let expected: Vec<(Date, f64)> =
                    serde_json::from_str(include_str!("data/accrued.json")).unwrap();
                assert!(expected.len() >= exercise_dates.len());
                for (&date, (reference_date, expected)) in exercise_dates.iter().zip(expected) {
                    assert_eq!(date, reference_date);
                    let actual = if rebuild {
                        accrued_interest(
                            &schedule,
                            date,
                            finstack_quant_core::currency::Currency::USD,
                            &cfg,
                        )
                        .expect("valid accrued query")
                        .amount()
                    } else {
                        index
                            .get_accrued(date)
                            .expect("valid indexed accrued query")
                            .amount()
                    };
                    checks::close(actual, expected, 1e-7);
                }
                drop(index);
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
            let base = fixtures::base_date();
            let cfg = [];
            let schedule = fixtures::build_monthly(base, y);
            checks::fixed_bullet(&schedule, base, n as usize, "monthly");
            let index = AccrualIndex::build(
                &schedule,
                finstack_quant_core::currency::Currency::USD,
                &cfg,
            )
            .expect("valid accrual index");
            assert_eq!(index.get_currency(), Currency::USD);
            let probe = base + time::Duration::days(400);
            checks::close(
                index
                    .get_accrued(probe)
                    .expect("valid indexed probe")
                    .amount(),
                657.534_246_575_342_4,
                1e-7,
            );
            drop(index);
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
            let base = fixtures::base_date();
            let cfg = [];
            let schedule = fixtures::build_monthly(base, y);
            checks::fixed_bullet(&schedule, base, n as usize, "monthly");
            let exercise_dates: Vec<Date> = (0..n)
                .map(|i| base + time::Duration::days((i as i64) * 30 + 15))
                .collect();
            assert_eq!(exercise_dates.len(), n as usize);
            assert!(exercise_dates.windows(2).all(|pair| pair[0] < pair[1]));
            let index = AccrualIndex::build(
                &schedule,
                finstack_quant_core::currency::Currency::USD,
                &cfg,
            )
            .expect("valid accrual index");
            let expected: Vec<(Date, f64)> =
                serde_json::from_str(include_str!("data/accrued.json")).unwrap();
            assert!(expected.len() >= exercise_dates.len());
            for (&date, (reference_date, expected)) in exercise_dates.iter().zip(expected) {
                assert_eq!(date, reference_date);
                let actual = index
                    .get_accrued(date)
                    .expect("valid cached query")
                    .amount();
                checks::close(actual, expected, 1e-7);
            }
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

    for years in [5i32, 10, 20] {
        let n = (years * 4) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let base = fixtures::base_date();
            let market = fixtures::make_forward_market(base);
            let method = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
            let schedule = fixtures::build_overnight(base, y, method, &market);
            checks::floating_bullet(&schedule, base, n as usize, Some(0));
            drop(schedule);
            b.iter(|| {
                black_box(fixtures::build_overnight(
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

    for years in [5i32, 10, 20, 40] {
        let n = (years * 4) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let base = fixtures::base_date();
            let market = fixtures::make_forward_market(base);
            let schedule = fixtures::build_floating_term(base, y, &market);
            checks::floating_bullet(&schedule, base, n as usize, None);
            drop(schedule);
            b.iter(|| {
                black_box(fixtures::build_floating_term(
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

    for n in [40usize, 80, 160, 320] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            let base = fixtures::base_date();
            let schedule = fixtures::make_amortizing_schedule(base, n);
            checks::amortization_path(&schedule, n);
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
            let base = fixtures::base_date();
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
            let expected = match n {
                120 => dec!(120071.4),
                1000 => dec!(1004965.09),
                10000 => dec!(10049654.95),
                _ => unreachable!(),
            };
            let preflight = cash_total(&flows, Currency::USD).expect("valid checked sum");
            assert_eq!(preflight.currency(), Currency::USD);
            assert_eq!(preflight.amount_decimal(), expected);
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

    for n in [42usize, 360, 1_000] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("schedule", n), &n, |b, &n| {
            let schedule = make_sized_schedule(fixtures::base_date(), n);
            assert_eq!(schedule.get_flows().len(), n);
            checks::ladder(n, &schedule.calendar_year_ladder().expect("ladder"));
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

    for n in [42usize, 360] {
        group.throughput(Throughput::Elements(n as u64));

        group.bench_with_input(
            BenchmarkId::new("to_table_no_outstanding", n),
            &n,
            |b, &n| {
                let base = fixtures::base_date();
                let schedule = make_sized_schedule(base, n);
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
                let base = fixtures::base_date();
                let schedule = make_sized_schedule(base, n);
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
                        checks::close(*vals.last().expect("final outstanding"), 0.0, 1e-6);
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
            let base = fixtures::base_date();
            let schedule = make_sized_schedule(base, n);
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
            let rebuilt = CashFlowSchedule::from_rows(&rows, notional, meta.clone())
                .expect("valid from_rows");
            rebuilt.validate().expect("valid rebuilt schedule");
            assert_eq!(rebuilt.get_flows(), schedule.get_flows());
            drop((rebuilt, schedule));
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
