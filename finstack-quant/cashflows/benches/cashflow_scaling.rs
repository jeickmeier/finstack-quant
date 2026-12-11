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
use finstack_quant_cashflows::accrual::{AccrualConfig, AccrualIndex, accrued_interest_amount};
use finstack_quant_cashflows::aggregation::{aggregate_cashflows_checked, calendar_year_ladder};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowRow, CashFlowSchedule, CouponType, FixedCouponSpec,
    FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec, LevelPaymentResetPolicy,
    OvernightIndexConstraintApplication, PrincipalExchange, RollRule, ScheduleParams,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor, adjust, calendar_by_id_strict,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::hint::black_box;

const LEVEL_PAYMENT_INDEX_ID: &str = "USD-FLOAT-1M";

fn check_adjusted_schedule(
    schedule: &CashFlowSchedule,
    base: Date,
    adjust_accrual_dates: bool,
    lag: i32,
) {
    checks::rows(schedule, 82);
    checks::fixed_amounts(schedule);
    let calendar = calendar_by_id_strict("usny").unwrap();
    let coupons: Vec<_> = schedule.coupons().collect();
    assert_eq!(coupons.len(), 80);
    assert_eq!(schedule.get_meta().issue_date, Some(base));
    assert_eq!(
        schedule.get_meta().maturity,
        Some(base.add_months(240).unwrap())
    );
    for (i, coupon) in coupons.iter().enumerate() {
        let start = base.add_months(3 * i as i32).unwrap();
        let end = base.add_months(3 * (i + 1) as i32).unwrap();
        let adjusted_start =
            adjust(start, BusinessDayConvention::ModifiedFollowing, calendar).unwrap();
        let adjusted_end = adjust(end, BusinessDayConvention::ModifiedFollowing, calendar).unwrap();
        let accrual = coupon
            .get_accrual()
            .as_ref()
            .expect("fixed coupon accrual metadata");
        assert_eq!(
            accrual.get_start(),
            if adjust_accrual_dates {
                adjusted_start
            } else {
                start
            }
        );
        assert_eq!(
            accrual.get_end(),
            if adjust_accrual_dates {
                adjusted_end
            } else {
                end
            }
        );
        assert_eq!(
            coupon.get_date(),
            adjusted_end.add_business_days(lag, calendar).unwrap()
        );
    }
    let redemption = schedule.get_flows().last().unwrap();
    assert_eq!(redemption.get_kind(), CFKind::Notional);
    assert_eq!(redemption.get_date(), coupons.last().unwrap().get_date());
    checks::close(redemption.get_amount().amount(), 1_000_000.0, 1e-8);
}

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
    assert_eq!(
        schedule.get_meta().maturity,
        Some(base.add_months(coupons as i32).unwrap())
    );
    for (i, (coupon, principal)) in coupon_rows.iter().zip(&principal_rows).enumerate() {
        let start = base.add_months(i as i32).unwrap();
        let end = base.add_months((i + 1) as i32).unwrap();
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
        let opening = 1_000_000.0 * (coupons - i) as f64 / coupons as f64;
        let expected_coupon = opening * 0.06 * (end - start).whole_days() as f64 / 365.0;
        checks::close(coupon.get_amount().amount(), expected_coupon, 1e-6);
        checks::close(
            principal.get_amount().amount(),
            1_000_000.0 / coupons as f64,
            1e-6,
        );
    }
    checks::close(
        principal_rows
            .iter()
            .map(|flow| flow.get_amount().amount())
            .sum(),
        1_000_000.0,
        1e-6,
    );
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
            forward_curve_id: LEVEL_PAYMENT_INDEX_ID.into(),
            spread_bp,
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
            reset_frequency: Tenor::monthly(),
            index_tenor: Some(Tenor::monthly()),
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: Some(DayCount::Act360),
        },
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams {
            frequency: Tenor::monthly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        },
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
            check_adjusted_schedule(&schedule, base, adjust_accruals, lag);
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
            checks::fixed_bullet(&schedule, base, y, n as usize, false);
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
                    maturity,
                )
                .amortization(AmortizationSpec::LinearTo {
                    final_notional: Money::new(0.0, Currency::USD).unwrap(),
                })
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.06),
                    schedule: ScheduleParams {
                        frequency: Tenor::monthly(),
                        business_day_convention: BusinessDayConvention::Unadjusted,
                        calendar_id: "weekends_only".into(),
                        day_count: DayCount::Act365F,
                        stub: StubKind::None,
                        end_of_month: false,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                        roll_rule: RollRule::None,
                    },
                });
            let schedule = builder.build(None).expect("valid amortizing build");
            check_amortizing_monthly(&schedule, base, coupons as usize);
            drop(schedule);
            b.iter(|| {
                black_box(
                    black_box(&builder)
                        .build(None)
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
                    maturity,
                )
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: None,
                    amortization_periods: None,
                    reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                })
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.06),
                    schedule: ScheduleParams {
                        frequency: Tenor::monthly(),
                        day_count: DayCount::Act365F,
                        business_day_convention: BusinessDayConvention::Unadjusted,
                        calendar_id: "weekends_only".into(),
                        stub: StubKind::None,
                        end_of_month: false,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                        roll_rule: RollRule::None,
                    },
                });
            let preflight = builder.build(None).expect("valid fixed level payment");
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
            checks::close(
                amorts.iter().map(|f| f.get_amount().amount()).sum(),
                1_000_000.0,
                1e-4,
            );
            let pmt0 = coupons[0].get_amount().amount() + amorts[0].get_amount().amount();
            for (coupon, amort) in coupons.iter().zip(&amorts) {
                checks::close(
                    coupon.get_amount().amount() + amort.get_amount().amount(),
                    pmt0,
                    1e-3,
                );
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
                        .build(None)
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
                        maturity,
                    )
                    .amortization(AmortizationSpec::LevelPayment {
                        start: None,
                        end: None,
                        final_notional: None,
                        amortization_periods: None,
                        reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                    })
                    .floating_cf(monthly_float_spec(dec!(150)));
                let preflight = builder
                    .build(Some(&market))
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
                    amort_flows.iter().map(|f| f.get_amount().amount()).sum(),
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
                            .build(Some(black_box(&market)))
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
                        maturity,
                    )
                    .amortization(AmortizationSpec::LevelPayment {
                        start: None,
                        end: None,
                        final_notional: None,
                        amortization_periods: Some(360),
                        reset_policy: LevelPaymentResetPolicy::FixedPaymentNegativeAmort,
                    })
                    .floating_cf(monthly_float_spec(dec!(50)));
                let preflight = builder
                    .build(Some(&market))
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
                            .build(Some(black_box(&market)))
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
                let usny = calendar_by_id_strict("usny").expect("valid usny calendar");
                let build = |base: Date, maturity: Date, dc: DayCount| {
                    CashFlowSchedule::builder()
                        .principal(
                            Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                            base,
                            maturity,
                        )
                        .fixed_cf(FixedCouponSpec {
                            coupon_type: CouponType::Cash,
                            rate: dec!(0.06),
                            schedule: ScheduleParams {
                                frequency: Tenor::monthly(),
                                day_count: dc,
                                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                                calendar_id: "usny".into(),
                                stub: StubKind::None,
                                end_of_month: false,
                                payment_lag_days: 0,
                                adjust_accrual_dates: false,
                                roll_rule: RollRule::None,
                            },
                        })
                        .build(None)
                        .expect("valid day-count scaling schedule")
                };
                let preflight = build(base, maturity, day_count);
                checks::rows(&preflight, n + 2);
                assert_eq!(preflight.get_day_count(), day_count);
                assert_eq!(preflight.coupons().count(), n);
                for coupon in preflight.coupons() {
                    let accrual = coupon.get_accrual().as_ref().expect("coupon accrual");
                    assert_eq!(accrual.get_day_count(), day_count);
                    let start = accrual.get_start();
                    let end = accrual.get_end();
                    let expected_yf = match day_count {
                        DayCount::Act365F => (end - start).whole_days() as f64 / 365.0,
                        DayCount::Thirty360 | DayCount::ActActIsma => 1.0 / 12.0,
                        DayCount::Bus252 => {
                            f64::from(usny.count_business_days(start, end).expect("bus days"))
                                / 252.0
                        }
                        _ => unreachable!("benchmark only uses 4 day-count conventions"),
                    };
                    checks::close(coupon.get_accrual_factor(), expected_yf, 1e-12);
                    checks::close(
                        coupon.get_amount().amount(),
                        1_000_000.0 * 0.06 * expected_yf,
                        1e-7,
                    );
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
            let cfg = AccrualConfig::default();
            let as_of = base + time::Duration::days(400);
            let schedule = fixtures::build_monthly(base, y);
            checks::fixed_bullet(&schedule, base, y, n as usize, false);
            checks::close(
                accrued_interest_amount(&schedule, as_of, &cfg)
                    .expect("valid single accrued query")
                    .amount(),
                checks::linear_accrued(&schedule, as_of),
                1e-7,
            );
            b.iter(|| {
                black_box(
                    accrued_interest_amount(
                        black_box(&schedule),
                        black_box(as_of),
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
                let cfg = AccrualConfig::default();
                let schedule = fixtures::build_monthly(base, y);
                checks::fixed_bullet(&schedule, base, y, n as usize, false);
                let exercise_dates: Vec<Date> = (0..n)
                    .map(|i| base + time::Duration::days((i as i64) * 30 + 15))
                    .collect();
                assert_eq!(exercise_dates.len(), n as usize);
                assert!(exercise_dates.windows(2).all(|pair| pair[0] < pair[1]));
                let index = AccrualIndex::build(&schedule, &cfg).expect("valid accrual index");
                let mut expected_total = 0.0;
                let mut actual_total = 0.0;
                for &date in &exercise_dates {
                    let expected = checks::linear_accrued(&schedule, date);
                    let actual = if rebuild {
                        accrued_interest_amount(&schedule, date, &cfg)
                            .expect("valid accrued query")
                            .amount()
                    } else {
                        index
                            .accrued_at(date)
                            .expect("valid indexed accrued query")
                            .amount()
                    };
                    checks::close(actual, expected, 1e-7);
                    expected_total += expected;
                    actual_total += actual;
                }
                checks::close(actual_total, expected_total, 1e-6);
                drop(index);
                if rebuild {
                    b.iter(|| {
                        let mut acc = 0.0;
                        for &date in &exercise_dates {
                            acc += black_box(
                                accrued_interest_amount(
                                    black_box(&schedule),
                                    black_box(date),
                                    black_box(&cfg),
                                )
                                .expect("valid accrued query")
                                .amount(),
                            );
                        }
                        black_box(acc)
                    });
                } else {
                    b.iter(|| {
                        // One reusable index is deliberately prepared inside each operation.
                        let index = AccrualIndex::build(black_box(&schedule), black_box(&cfg))
                            .expect("valid accrual index");
                        let mut acc = 0.0;
                        for &date in &exercise_dates {
                            acc += black_box(
                                index
                                    .accrued_at(black_box(date))
                                    .expect("valid indexed accrued query")
                                    .amount(),
                            );
                        }
                        black_box(acc)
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
            let cfg = AccrualConfig::default();
            let schedule = fixtures::build_monthly(base, y);
            checks::fixed_bullet(&schedule, base, y, n as usize, false);
            let index = AccrualIndex::build(&schedule, &cfg).expect("valid accrual index");
            assert_eq!(index.get_currency(), Currency::USD);
            let probe = base + time::Duration::days(400);
            checks::close(
                index
                    .accrued_at(probe)
                    .expect("valid indexed probe")
                    .amount(),
                checks::linear_accrued(&schedule, probe),
                1e-7,
            );
            drop(index);
            b.iter(|| {
                black_box(
                    AccrualIndex::build(black_box(&schedule), black_box(&cfg))
                        .expect("valid accrual index"),
                )
            });
        });
    }
    group.finish();
}

/// Pure cached `AccrualIndex::accrued_at` query sweep (index built outside timing).
fn bench_accrual_cached_query(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_accrual_cached_query");

    for years in [5i32, 10, 20, 40] {
        let n = (years * 12) as u64;
        group.throughput(Throughput::Elements(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &years, |b, &y| {
            let base = fixtures::base_date();
            let cfg = AccrualConfig::default();
            let schedule = fixtures::build_monthly(base, y);
            checks::fixed_bullet(&schedule, base, y, n as usize, false);
            let exercise_dates: Vec<Date> = (0..n)
                .map(|i| base + time::Duration::days((i as i64) * 30 + 15))
                .collect();
            assert_eq!(exercise_dates.len(), n as usize);
            assert!(exercise_dates.windows(2).all(|pair| pair[0] < pair[1]));
            let index = AccrualIndex::build(&schedule, &cfg).expect("valid accrual index");
            let mut expected_total = 0.0;
            let mut actual_total = 0.0;
            for &date in &exercise_dates {
                let expected = checks::linear_accrued(&schedule, date);
                let actual = index.accrued_at(date).expect("valid cached query").amount();
                checks::close(actual, expected, 1e-7);
                expected_total += expected;
                actual_total += actual;
            }
            checks::close(actual_total, expected_total, 1e-6);
            b.iter(|| {
                let mut acc = 0.0;
                for &date in black_box(&exercise_dates) {
                    acc += black_box(
                        black_box(&index)
                            .accrued_at(black_box(date))
                            .expect("valid cached query")
                            .amount(),
                    );
                }
                black_box(acc)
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
            checks::floating_bullet(&schedule, base, y, n as usize, true);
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
            checks::floating_bullet(&schedule, base, y, n as usize, false);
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
            checks::amortization_path(&schedule, n, base);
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

fn bench_aggregate_cashflows_checked_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_aggregate_cashflows_checked");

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
            let expected: Decimal = flows
                .iter()
                .try_fold(Decimal::ZERO, |acc, (_, m)| {
                    acc.checked_add(m.amount_decimal())
                })
                .expect("exact decimal sum");
            let preflight =
                aggregate_cashflows_checked(&flows, Currency::USD).expect("valid checked sum");
            assert_eq!(preflight.currency(), Currency::USD);
            assert_eq!(preflight.amount_decimal(), expected);
            b.iter(|| {
                black_box(
                    aggregate_cashflows_checked(black_box(&flows), black_box(Currency::USD))
                        .expect("valid checked sum"),
                )
            });
        });
    }
    group.finish();
}

struct LadderFixture {
    schedule: CashFlowSchedule,
    dates: Vec<Date>,
    kind_strings: Vec<String>,
    amounts: Vec<f64>,
    pvs: Vec<f64>,
}

fn make_checked_ladder_fixture(n: usize) -> LadderFixture {
    let base = fixtures::base_date();
    let schedule = make_sized_schedule(base, n);
    assert_eq!(schedule.get_flows().len(), n);
    let dates: Vec<Date> = schedule
        .get_flows()
        .iter()
        .map(|cf| cf.get_date())
        .collect();
    let kind_strings: Vec<String> = schedule
        .get_flows()
        .iter()
        .map(|cf| cf.get_kind().to_string())
        .collect();
    let kinds: Vec<&str> = kind_strings.iter().map(String::as_str).collect();
    let amounts: Vec<f64> = schedule
        .get_flows()
        .iter()
        .map(|cf| cf.get_amount().amount())
        .collect();
    let pvs: Vec<f64> = amounts.iter().map(|a| a * 0.85).collect();
    let slice_out =
        calendar_year_ladder(&dates, &kinds, &amounts, &pvs).expect("valid slice ladder");
    let sched_out = schedule
        .calendar_year_ladder(&pvs)
        .expect("valid schedule ladder");
    assert_eq!(slice_out, sched_out);
    assert!(!slice_out.is_empty());
    assert!(slice_out.windows(2).all(|w| w[0].year < w[1].year));
    let expected_principal = if n == 42 { 0.0 } else { 1_000_000.0 };
    let expected_non_principal: f64 = schedule.coupons().map(|cf| cf.get_amount().amount()).sum();
    let total_principal: f64 = slice_out.iter().map(|r| r.principal).sum();
    let total_non_principal: f64 = slice_out.iter().map(|r| r.non_principal).sum();
    let total_pv: f64 = slice_out.iter().map(|r| r.pv).sum();
    checks::close(total_principal, expected_principal, 1e-4);
    checks::close(total_non_principal, expected_non_principal, 1e-4);
    checks::close(
        total_pv,
        (expected_principal + expected_non_principal) * 0.85,
        1e-4,
    );
    drop(kinds);
    drop((slice_out, sched_out));
    LadderFixture {
        schedule,
        dates,
        kind_strings,
        amounts,
        pvs,
    }
}

fn bench_calendar_year_ladder_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_calendar_year_ladder");

    for n in [42usize, 360, 1_000] {
        group.throughput(Throughput::Elements(n as u64));

        group.bench_with_input(BenchmarkId::new("slice", n), &n, |b, &n| {
            let LadderFixture {
                schedule,
                dates,
                kind_strings,
                amounts,
                pvs,
            } = make_checked_ladder_fixture(n);
            drop(schedule);
            let kinds: Vec<&str> = kind_strings.iter().map(String::as_str).collect();
            b.iter(|| {
                black_box(
                    calendar_year_ladder(
                        black_box(&dates),
                        black_box(&kinds),
                        black_box(&amounts),
                        black_box(&pvs),
                    )
                    .expect("valid slice ladder"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("schedule", n), &n, |b, &n| {
            let LadderFixture {
                schedule,
                dates,
                kind_strings,
                amounts,
                pvs,
            } = make_checked_ladder_fixture(n);
            drop((dates, kind_strings, amounts));
            b.iter(|| {
                black_box(
                    black_box(&schedule)
                        .calendar_year_ladder(black_box(&pvs))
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
                assert_eq!(table.row_count, n);
                assert_eq!(table.columns.len(), 10);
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
                assert_eq!(table.row_count, n);
                assert_eq!(table.columns.len(), 11);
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
                })
                .collect();
            rows.reverse();
            assert!(!rows.windows(2).all(|w| w[0].date <= w[1].date));
            let notional = schedule.get_notional().clone();
            let day_count = schedule.get_day_count();
            let meta = schedule.get_meta().clone();
            let rebuilt =
                CashFlowSchedule::from_rows(&rows, notional.clone(), day_count, meta.clone())
                    .expect("valid from_rows");
            rebuilt.validate().expect("valid rebuilt schedule");
            assert_eq!(rebuilt.get_flows(), schedule.get_flows());
            drop((rebuilt, schedule));
            b.iter_batched(
                || (notional.clone(), meta.clone()),
                |(n, m)| {
                    black_box(
                        CashFlowSchedule::from_rows(
                            black_box(&rows),
                            black_box(n),
                            black_box(day_count),
                            black_box(m),
                        )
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
    bench_aggregate_cashflows_checked_scaling,
    bench_calendar_year_ladder_scaling,
    bench_to_table_and_from_rows_scaling,
);
criterion_main!(benches);
