//! Complete cashflow calls: schedule builds, structured programs, the JSON
//! bridge, period aggregation, merging and the schedule lifecycle.
//!
//! Each selected case builds its input before timing. Extraction-plus-NPV and
//! clone-plus-merge deliberately keep their setup, allocation and destruction
//! work inside the measured operation. Exact cash totals, balance replay,
//! payment-year ladders and plain floating builds are in `cashflow_scaling.rs`.

#[path = "support/common.rs"]
mod common;
#[path = "support/schedules.rs"]
mod schedules;
#[path = "support/usd_market.rs"]
mod usd_market;

use common::{base_date, curve_base, forward_curve, maturity_of, schedule_params, usd};
use criterion::measurement::WallTime;
use criterion::{
    BatchSize, BenchmarkGroup, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main,
};
use finstack_quant_cashflows::accrual::{AccrualConfig, ExCouponRule, accrued_interest_amount};
use finstack_quant_cashflows::aggregation::{aggregate_by_period, repayment_life};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, BuildPeriodsParams, CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
    CouponType, FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec, FloatingCouponSpec,
    FloatingLegCompounding, FloatingRateSpec, Notional, PrepaymentApplicationOrder,
    PrincipalEventSpec, PrincipalExchange, RollRule, ScheduleParams, StepUpCouponSpec,
    build_periods, merge_cashflow_schedules,
};
use finstack_quant_cashflows::{
    CashflowProvider, CashflowScheduleBuildSpec, CashflowScheduleSource, DatedFlowJson,
};
use finstack_quant_core::cashflow::{CFKind, CashFlow};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, Period, StubKind, Tenor,
    build_periods as build_calendar_periods, third_wednesday,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use schedules::{fixed_schedule, fixed_spec, require_rows, term_float_spec};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::Mutex;
use time::Month;

struct PrebuiltScheduleSource {
    notional: Money,
    raw: Mutex<Option<CashFlowSchedule>>,
}

impl PrebuiltScheduleSource {
    fn new(raw: CashFlowSchedule) -> Self {
        let notional = raw.get_opening().expect("tracked principal").balance;
        Self {
            notional,
            raw: Mutex::new(Some(raw)),
        }
    }
}

impl CashflowScheduleSource for PrebuiltScheduleSource {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.raw
            .lock()
            .expect("unpoisoned benchmark schedule mutex")
            .take()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "benchmark schedule source already consumed".into(),
                )
            })
    }
}

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid bench date")
}

fn count_kind(schedule: &CashFlowSchedule, kind: CFKind) -> usize {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == kind)
        .count()
}

fn quarterly_fee(base: FeeBase, bp: Decimal, accrual_basis: FeeAccrualBasis) -> FeeSpec {
    FeeSpec::PeriodicBp {
        base,
        bp,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: "weekends_only".to_string(),
        stub: StubKind::None,
        accrual_basis,
    }
}

/// PIK for the first fifth of the term, half PIK until the middle, then cash.
fn pik_split_steps(base: Date, years: i32) -> [(Date, CouponType); 3] {
    [
        (
            base.add_months(12 * years / 5).expect("valid PIK end"),
            CouponType::Pik,
        ),
        (
            base.add_months(6 * years).expect("valid split end"),
            CouponType::Split {
                cash_fraction: dec!(0.5),
                pik_fraction: dec!(0.5),
            },
        ),
        (maturity_of(base, years), CouponType::Cash),
    ]
}

fn bench_build_fixed_schedule(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_fixed");
    for years in [5i32, 10, 30] {
        let coupons = (4 * years) as usize;
        group.throughput(Throughput::Elements(coupons as u64));
        group.bench_function(format!("{years}y_q"), |b| {
            let base = base_date();
            require_rows(
                &fixed_schedule(base, years, Tenor::quarterly()),
                coupons + 2,
            );
            b.iter(|| {
                black_box(fixed_schedule(
                    black_box(base),
                    black_box(years),
                    black_box(Tenor::quarterly()),
                ))
            });
        });
    }
    group.finish();
}

fn quarterly_periods(years: i32) -> Vec<Period> {
    let last = format!("{}Q4", 2024 + years);
    build_calendar_periods(&format!("2025Q1..{last}"), Some(&last))
        .expect("valid quarterly periods")
        .into_periods()
}

/// `per_period` flows three days apart in every period, cycling four currencies.
fn dense_multicurrency_flows(periods: &[Period], per_period: usize) -> Vec<(Date, Money)> {
    const CURRENCIES: [Currency; 4] = [Currency::USD, Currency::EUR, Currency::GBP, Currency::JPY];
    let mut flows = Vec::with_capacity(periods.len() * per_period);
    for (index, period) in periods.iter().enumerate() {
        for slot in 0..per_period {
            let ordinal = index * per_period + slot;
            let cents = 100_000_i64 + ((ordinal as i64 * 37) % 50_000);
            flows.push((
                period.get_start() + time::Duration::days(3 * slot as i64),
                Money::from_decimal(Decimal::new(cents, 2), CURRENCIES[ordinal % 4]),
            ));
        }
    }
    flows
}

fn bench_aggregate_by_period(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_aggregate_by_period");
    // A 5-year report over 30 years of quarterly cash.
    group.throughput(Throughput::Elements(120));
    group.bench_function("120inputs_20periods_20included", |b| {
        let base = base_date();
        let flows: Vec<(Date, Money)> = (1..=120)
            .map(|i| {
                (
                    base + time::Duration::days(90 * i),
                    usd(10_000.0 - 75.0 * i as f64),
                )
            })
            .collect();
        let periods = quarterly_periods(5);
        assert_eq!(flows.len(), 120);
        assert_eq!(periods.len(), 20);
        b.iter(|| {
            black_box(
                aggregate_by_period(black_box(&flows), black_box(&periods))
                    .expect("valid nominal aggregation"),
            )
        });
    });

    for years in [5i32, 10, 30] {
        let n_periods = (4 * years) as usize;
        let inputs = 25 * n_periods;
        group.throughput(Throughput::Elements(inputs as u64));
        for (label, is_presorted) in [("presorted", true), ("unsorted", false)] {
            group.bench_with_input(
                BenchmarkId::from_parameter(format!(
                    "{inputs}inputs_{n_periods}periods_4ccy_{label}"
                )),
                &is_presorted,
                |b, &is_presorted| {
                    let periods = quarterly_periods(years);
                    let presorted = dense_multicurrency_flows(&periods, 25);
                    let flows: Vec<(Date, Money)> = if is_presorted {
                        presorted
                    } else {
                        (0..inputs).map(|i| presorted[(i * 397) % inputs]).collect()
                    };
                    assert_eq!(flows.len(), inputs);
                    assert_eq!(periods.len(), n_periods);
                    assert_eq!(flows.windows(2).all(|w| w[0].0 <= w[1].0), is_presorted);
                    b.iter(|| {
                        black_box(
                            aggregate_by_period(black_box(&flows), black_box(&periods))
                                .expect("valid dense multi-currency aggregation"),
                        )
                    });
                },
            );
        }
    }
    group.finish();
}

fn bench_npv(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_extract_and_npv");
    for years in [5i32, 10, 30] {
        let rows = (2 * years + 2) as usize;
        group.throughput(Throughput::Elements(rows as u64));
        group.bench_function(format!("{years}y_semiannual_{rows}rows_curve25"), |b| {
            let base = base_date();
            let market = usd_market::discount_market(base);
            let disc = market.get_discount("USD-OIS").expect("discount curve");
            let schedule = fixed_schedule(base, years, Tenor::semi_annual());
            assert_eq!(
                schedule.dated_flows().expect("valid dated cash").len(),
                rows
            );
            b.iter(|| {
                let flows = black_box(&schedule)
                    .dated_flows()
                    .expect("valid dated cash extraction");
                black_box(
                    finstack_quant_core::cashflow::npv(
                        black_box(disc.as_ref()),
                        black_box(base),
                        black_box(&flows),
                        black_box(false),
                    )
                    .expect("valid extracted-cash NPV"),
                )
            });
        });
    }
    group.finish();
}

fn bench_merge_schedules(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_clone_and_merge_schedules");
    for count in [5usize, 20, 100] {
        let rows = 12 * count;
        let notional = 1_000_000.0 * count as f64;
        group.throughput(Throughput::Elements(rows as u64));
        group.bench_function(format!("{count}schedules_{rows}rows"), |b| {
            let schedules: Vec<_> = (0..count)
                .map(|_| fixed_schedule(base_date(), 5, Tenor::semi_annual()))
                .collect();
            for schedule in &schedules {
                require_rows(schedule, 12);
            }
            b.iter(|| {
                black_box(
                    merge_cashflow_schedules(
                        black_box(schedules.clone()),
                        Notional::par(black_box(notional), black_box(Currency::USD))
                            .expect("valid merged notional"),
                        black_box(DayCount::Act365F),
                    )
                    .expect("valid schedule fixture"),
                )
            });
        });
    }
    group.finish();
}

/// Legs that vary in currency, calendar, issue, tenor, frequency, rate and
/// size; a third amortize and a third pay a fee.
fn heterogeneous_multicurrency_schedules(base: Date, count: usize) -> Vec<CashFlowSchedule> {
    const CURRENCIES: [Currency; 4] = [Currency::USD, Currency::EUR, Currency::GBP, Currency::JPY];
    const CALENDARS: [&str; 4] = ["usny", "target2", "gblo", "jpto"];

    (0..count)
        .map(|i| {
            let ccy = CURRENCIES[i % 4];
            let cal = CALENDARS[i % 4];
            let issue = base + time::Duration::days((i % 7) as i64 * 15);
            let maturity = maturity_of(issue, 3 + (i % 5) as i32);
            let (frequency, day_count) = if i % 2 == 0 {
                (Tenor::quarterly(), DayCount::Act360)
            } else {
                (Tenor::semi_annual(), DayCount::Act365F)
            };
            let principal = Money::new(500_000.0 + (i % 5) as f64 * 250_000.0, ccy)
                .expect("valid leg principal");
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(principal, issue, maturity)
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.03) + Decimal::new((i % 9) as i64 * 25, 4),
                    schedule: ScheduleParams {
                        calendar_id: cal.into(),
                        ..schedule_params(frequency, day_count)
                    },
                });
            if i % 3 == 1 {
                let _ = builder.amortization(AmortizationSpec::LinearTo {
                    final_notional: Money::zero(ccy),
                });
            } else if i % 3 == 2 {
                let _ = builder.fee(FeeSpec::PeriodicBp {
                    base: FeeBase::Drawn,
                    bp: dec!(25),
                    frequency,
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: cal.to_string(),
                    stub: StubKind::None,
                    accrual_basis: FeeAccrualBasis::PointInTime,
                });
            }
            let built = builder.build(None, None).expect("valid heterogeneous leg");
            let mut meta = built.get_meta().clone();
            meta.untracked_principal = true;
            if i % 3 == 0 {
                meta.representation = CashflowRepresentation::Projected;
            }
            let notional = built.get_notional().clone();
            let dc = built.get_day_count();
            CashFlowSchedule::from_flows(built.into_flows(), notional, dc, meta)
                .expect("valid untracked multi-currency leg")
        })
        .collect()
}

fn bench_merge_schedules_heterogeneous(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_merge_schedules_heterogeneous");
    // Input rows in total and in USD, EUR, GBP and JPY.
    for (count, rows, [usd, eur, gbp, jpy]) in [
        (20usize, 529usize, [176, 94, 169, 90]),
        (100, 2_663, [866, 457, 890, 450]),
        (500, 13_329, [4_376, 2_294, 4_369, 2_290]),
    ] {
        group.throughput(Throughput::Elements(rows as u64));
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            let schedules = heterogeneous_multicurrency_schedules(base_date(), count);
            let expected_by_ccy = BTreeMap::from([
                (Currency::USD, usd),
                (Currency::EUR, eur),
                (Currency::GBP, gbp),
                (Currency::JPY, jpy),
            ]);
            for (currency, expected) in &expected_by_ccy {
                assert_eq!(
                    schedules
                        .iter()
                        .flat_map(|schedule| schedule.get_flows())
                        .filter(|flow| flow.get_amount().currency() == *currency)
                        .count(),
                    *expected
                );
            }

            b.iter_batched(
                || schedules.clone(),
                |batch| {
                    black_box(
                        merge_cashflow_schedules(black_box(batch))
                            .expect("valid heterogeneous merge"),
                    )
                },
                BatchSize::LargeInput,
            );
        });
    }
    group.finish();
}

/// Monthly repayments whose amounts carry 4, 6 or 8 significant decimals.
fn fractional_repayments(base: Date, n: usize) -> Vec<(Date, Money)> {
    const TAILS: [i64; 4] = [1, 3, 7, 9];
    (0..n)
        .map(|i| {
            let date = base
                .add_months((i + 1) as i32)
                .expect("valid repayment date");
            let scale = [4_u32, 6, 8][i % 3];
            let unit = 10_i64.pow(scale);
            let fraction = ((i as i64 * 1_373 + 17) % (unit / 10)) * 10 + TAILS[i % 4];
            let mantissa = (1_500 + (i as i64) * 7) * unit + fraction;
            (
                date,
                Money::from_decimal(Decimal::new(mantissa, scale), Currency::USD),
            )
        })
        .collect()
}

fn bench_repayment_life(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_repayment_life");
    group.throughput(Throughput::Elements(40));
    group.bench_function("40", |b| {
        let base = base_date();
        let schedule = schedules::installment_schedule(base, 40);
        let repayments = schedule.dated_flows().expect("installment cash");
        assert_eq!(repayments.len(), 40);
        b.iter(|| {
            black_box(
                repayment_life(
                    black_box(&repayments).iter().copied(),
                    black_box(base),
                    black_box(Currency::USD),
                    black_box(false),
                )
                .expect("valid repayments"),
            )
        });
    });

    for n in [40usize, 120, 360] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("fractional", n), &n, |b, &n| {
            let base = base_date();
            let repayments = fractional_repayments(base, n);
            assert_eq!(repayments.len(), n);
            for (date, amount) in &repayments {
                assert!(*date > base);
                assert_eq!(amount.currency(), Currency::USD);
                assert!(amount.amount_decimal().scale() >= 4);
                assert_ne!(amount.amount_decimal().mantissa() % 10, 0);
            }
            b.iter(|| {
                black_box(
                    repayment_life(
                        black_box(&repayments).iter().copied(),
                        black_box(base),
                        black_box(Currency::USD),
                        black_box(false),
                    )
                    .expect("valid fractional repayments"),
                )
            });
        });
    }
    group.finish();
}

fn amortizing_loan(base: Date, years: i32, payment_lag_days: i32) -> CashFlowSchedule {
    schedules::amortizing_monthly_schedule(
        base,
        12 * years,
        PrincipalExchange::InitialAndFinal,
        payment_lag_days,
    )
}

/// The rows of a monthly amortizing loan, out of date order.
fn shuffled_loan_flows(base: Date, years: i32, rows: usize) -> Vec<CashFlow> {
    let schedule = amortizing_loan(base, years, 0);
    let flows = schedule.get_flows();
    assert_eq!(flows.len(), rows);
    let shuffled: Vec<_> = (0..rows).map(|i| flows[(i * 257) % rows].clone()).collect();
    assert!(
        !shuffled
            .windows(2)
            .all(|w| w[0].get_date() <= w[1].get_date())
    );
    shuffled
}

fn loan_meta(base: Date, years: i32) -> CashFlowMeta {
    CashFlowMeta {
        issue_date: Some(base),
        maturity: Some(maturity_of(base, years)),
        calendar_ids: vec!["weekends_only".to_string()],
        ..Default::default()
    }
}

fn bench_schedule_lifecycle(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_schedule_lifecycle");

    for years in [5i32, 10, 30] {
        let months = (12 * years) as usize;
        let rows = 2 * months + 1;

        group.throughput(Throughput::Elements(rows as u64));
        group.bench_function(format!("validate_{years}y_m_{rows}rows"), |b| {
            let schedule = amortizing_loan(base_date(), years, 0);
            schedule.validate().expect("valid monthly schedule");
            assert_eq!(schedule.get_flows().len(), rows);
            b.iter(|| {
                black_box(&schedule)
                    .validate()
                    .expect("valid monthly schedule")
            });
        });

        group.throughput(Throughput::Elements(months as u64));
        group.bench_function(format!("outstanding_at_dates_{years}y_m_{months}q"), |b| {
            let base = base_date();
            let schedule = amortizing_loan(base, years, 0);
            let query_dates: Vec<Date> = (0..12 * years)
                .map(|i| base.add_months(i).expect("valid query month") + time::Duration::days(10))
                .collect();
            assert!(query_dates.windows(2).all(|w| w[0] < w[1]));
            let balances = schedule
                .outstanding_at_dates(&query_dates)
                .expect("valid balance snapshots");
            assert_eq!(balances.len(), months);
            drop(balances);
            b.iter(|| {
                black_box(
                    black_box(&schedule)
                        .outstanding_at_dates(black_box(&query_dates))
                        .expect("valid balance snapshots"),
                )
            });
        });

        group.throughput(Throughput::Elements(rows as u64));
        group.bench_function(format!("balances_by_flow_{years}y_m_{rows}rows"), |b| {
            let schedule = amortizing_loan(base_date(), years, 0);
            let balances = schedule
                .balances_by_flow()
                .expect("valid per-flow balances");
            assert_eq!(balances.len(), rows);
            assert!(balances.iter().all(Option::is_some));
            drop(balances);
            b.iter(|| {
                black_box(
                    black_box(&schedule)
                        .balances_by_flow()
                        .expect("valid per-flow balances"),
                )
            });
        });

        group.bench_function(format!("normalize_public_seasoned_{years}y_m"), |b| {
            let base = base_date();
            let raw = amortizing_loan(base, years, 2);
            assert_eq!(raw.get_flows().len(), rows);
            // Half-way, while the last coupon is still waiting out its payment lag.
            let as_of =
                base.add_months(6 * years).expect("valid mid-life month") + time::Duration::DAY;
            let market = MarketContext::new();
            let normalized = PrebuiltScheduleSource::new(raw.clone())
                .cashflow_schedule(&market, as_of)
                .expect("valid normalized seasoned schedule");
            assert_eq!(normalized.get_flows().len(), months + 2);
            drop(normalized);
            b.iter_batched(
                || PrebuiltScheduleSource::new(raw.clone()),
                |source| {
                    black_box(
                        black_box(&source)
                            .cashflow_schedule(black_box(&market), black_box(as_of))
                            .expect("valid normalized seasoned schedule"),
                    )
                },
                BatchSize::LargeInput,
            );
        });

        group.bench_function(format!("schedule_from_classified_flows_{rows}rows"), |b| {
            let base = base_date();
            let shuffled_flows = shuffled_loan_flows(base, years, rows);
            let opts = ScheduleBuildOpts {
                notional_hint: Some(usd(1_000_000.0)),
                meta: loan_meta(base, years),
            };
            b.iter_batched(
                || (shuffled_flows.clone(), opts.clone()),
                |(flows, opts)| {
                    black_box(
                        schedule_from_classified_flows(
                            black_box(flows),
                            black_box(DayCount::Act365F),
                            black_box(opts),
                        )
                        .expect("valid schedule_from_classified_flows"),
                    )
                },
                BatchSize::LargeInput,
            );
        });

        group.bench_function(format!("from_flows_{rows}rows"), |b| {
            let base = base_date();
            let shuffled_flows = shuffled_loan_flows(base, years, rows);
            let notional = Notional::par(1_000_000.0, Currency::USD).expect("valid notional");
            let meta = loan_meta(base, years);
            b.iter_batched(
                || (shuffled_flows.clone(), notional.clone(), meta.clone()),
                |(flows, notional, meta)| {
                    black_box(
                        CashFlowSchedule::from_flows(
                            black_box(flows),
                            black_box(notional),
                            black_box(DayCount::Act365F),
                            black_box(meta),
                        )
                        .expect("valid from_flows"),
                    )
                },
                BatchSize::LargeInput,
            );
        });
    }

    for years in [5i32, 10, 15] {
        let pik_months = 12 * years / 5;
        let rows = (18 * years - pik_months + 2) as usize;
        group.throughput(Throughput::Elements(rows as u64));
        group.bench_function(format!("dated_flows_{years}y_m_pik_{rows}rows"), |b| {
            let base = base_date();
            let schedule = CashFlowSchedule::builder()
                .principal(usd(1_000_000.0), base, maturity_of(base, years))
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.08),
                    schedule: ScheduleParams {
                        business_day_convention: BusinessDayConvention::Unadjusted,
                        ..schedule_params(Tenor::monthly(), DayCount::Act365F)
                    },
                })
                .payment_split_program(&pik_split_steps(base, years))
                .build(None, None)
                .expect("valid monthly PIK/split schedule");
            assert_eq!(schedule.get_flows().len(), rows);
            b.iter(|| {
                black_box(
                    black_box(&schedule)
                        .dated_flows()
                        .expect("valid dated flows"),
                )
            });
        });
    }

    group.finish();
}

fn bench_build_periods(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_periods");

    for (label, stub, imm) in [
        ("imm_short_front", StubKind::ShortFront, true),
        ("imm_long_front", StubKind::LongFront, true),
        ("eom_short_back", StubKind::ShortBack, false),
        ("eom_long_back", StubKind::LongBack, false),
    ] {
        for years in [5i32, 10, 30] {
            let is_short = matches!(stub, StubKind::ShortFront | StubKind::ShortBack);
            let n_periods = (4 * years) as usize + usize::from(is_short);
            group.throughput(Throughput::Elements(n_periods as u64));
            group.bench_function(format!("{label}_{years}y"), |b| {
                let regular = BuildPeriodsParams {
                    start: date(2025, Month::January, 31),
                    end: date(2025 + years, Month::March, 15),
                    frequency: Tenor::quarterly(),
                    stub,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: "usny",
                    end_of_month: true,
                    day_count: DayCount::ActActIsma,
                    payment_lag_days: 0,
                    reset_lag_days: None,
                    adjust_accrual_dates: false,
                    roll_rule: RollRule::None,
                };
                let params = if imm {
                    BuildPeriodsParams {
                        start: base_date(),
                        end: third_wednesday(Month::March, 2025 + years).expect("valid IMM end"),
                        end_of_month: false,
                        day_count: DayCount::Act360,
                        payment_lag_days: 2,
                        reset_lag_days: Some(2),
                        adjust_accrual_dates: true,
                        roll_rule: RollRule::Imm,
                        ..regular
                    }
                } else {
                    regular
                };
                assert_eq!(
                    build_periods(params).expect("valid stub periods").len(),
                    n_periods
                );
                b.iter(|| black_box(build_periods(black_box(params)).expect("valid stub periods")));
            });
        }
    }

    group.finish();
}

fn bench_build_floating(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_floating");
    for years in [5i32, 10, 30] {
        let coupons = (4 * years) as usize;
        group.throughput(Throughput::Elements(coupons as u64));
        group.bench_function(format!("overnight_lookback5_{years}y_q_curve25"), |b| {
            let base = base_date();
            let market = common::forward_market(base);
            let method = FloatingLegCompounding::CompoundedInArrears { lookback_days: 5 };
            require_rows(
                &schedules::overnight_schedule(base, years, method, &market),
                coupons + 2,
            );
            b.iter(|| {
                black_box(schedules::overnight_schedule(
                    black_box(base),
                    black_box(years),
                    black_box(method),
                    black_box(&market),
                ))
            });
        });
    }
    group.finish();
}

/// 6% quarterly loan of USD 1mm repaid under `amort`.
fn amortizing_schedule(
    base: Date,
    years: i32,
    amort: &AmortizationSpec,
    fixed: &FixedCouponSpec,
) -> CashFlowSchedule {
    CashFlowSchedule::builder()
        .principal(usd(1_000_000.0), base, maturity_of(base, years))
        .amortization(amort.clone())
        .fixed_cf(fixed.clone())
        .build(None, None)
        .expect("valid amortizing schedule")
}

fn bench_build_amortizing(group: &mut BenchmarkGroup<WallTime>) {
    for years in [5i32, 10, 30] {
        let coupons = (4 * years) as usize;
        group.throughput(Throughput::Elements(coupons as u64));

        group.bench_function(format!("amortizing_linear_{years}y_q"), |b| {
            let base = base_date();
            let build = |base: Date, years: i32| {
                CashFlowSchedule::builder()
                    .principal(usd(1_000_000.0), base, maturity_of(base, years))
                    .amortization(AmortizationSpec::LinearTo {
                        final_notional: usd(0.0),
                    })
                    .fixed_cf(fixed_spec(Tenor::quarterly()))
                    .build(None, None)
                    .expect("valid linear amortization schedule")
            };
            let schedule = build(base, years);
            require_rows(&schedule, 2 * coupons + 1);
            assert_eq!(schedule.coupons().count(), coupons);
            assert_eq!(count_kind(&schedule, CFKind::Amortization), coupons);
            drop(schedule);
            b.iter(|| black_box(build(black_box(base), black_box(years))));
        });

        let base = base_date();
        let maturity = maturity_of(base, years);
        for (label, repayments, amort) in [
            (
                "amortizing_weighted_schedule",
                coupons,
                AmortizationSpec::WeightedSchedule {
                    start: None,
                    end: None,
                    weights: (0..coupons).map(|i| [1.0, 2.0, 2.0, 1.0][i % 4]).collect(),
                    final_notional: Some(usd(200_000.0)),
                },
            ),
            (
                // Two interest-only years.
                "amortizing_linear_between",
                coupons - 8,
                AmortizationSpec::LinearBetween {
                    start: base.add_months(24).expect("valid IO end date"),
                    end: maturity,
                },
            ),
            (
                // 80% repaid semiannually, the rest at maturity.
                "amortizing_custom_principal",
                coupons / 2,
                AmortizationSpec::CustomPrincipal {
                    items: (1..=2 * years)
                        .map(|k| {
                            (
                                base.add_months(6 * k).expect("valid repayment date"),
                                usd(f64::from(800_000 / (2 * years))),
                            )
                        })
                        .collect(),
                },
            ),
        ] {
            group.bench_function(format!("{label}_{years}y_q"), |b| {
                let fixed = fixed_spec(Tenor::quarterly());
                let schedule = amortizing_schedule(base, years, &amort, &fixed);
                assert_eq!(count_kind(&schedule, CFKind::Amortization), repayments);
                drop(schedule);
                b.iter(|| {
                    black_box(amortizing_schedule(
                        base,
                        years,
                        black_box(&amort),
                        black_box(&fixed),
                    ))
                });
            });
        }
    }
}

/// Delayed-draw loan with two draws in the first year, one prepayment each
/// August from the second year, and an undrawn fee on a USD 10mm commitment.
fn bench_build_ddtl(group: &mut BenchmarkGroup<WallTime>) {
    let event = |date: Date, amount: f64, kind, application_order| PrincipalEventSpec {
        date,
        payment_date: date,
        delta: usd(amount),
        settlement_cash: None,
        kind,
        cap_to_outstanding: false,
        application_order,
    };
    for years in [3i32, 5, 7] {
        group.throughput(Throughput::Elements(4 * years as u64));
        group.bench_function(format!("ddtl_draws_and_prepayments_{years}y_q"), |b| {
            let base = base_date();
            let maturity = maturity_of(base, years);
            let draw_events = [Month::May, Month::November]
                .map(|month| event(date(2025, month, 15), 3_000_000.0, CFKind::Notional, None));
            let prepay_events: Vec<_> = (0..years - 2)
                .zip(
                    [
                        PrepaymentApplicationOrder::InverseOrder,
                        PrepaymentApplicationOrder::ProRata,
                        PrepaymentApplicationOrder::ForwardOrder,
                    ]
                    .into_iter()
                    .cycle(),
                )
                .map(|(i, order)| {
                    event(
                        date(2026 + i, Month::August, 15),
                        -500_000.0,
                        CFKind::PrePayment,
                        Some(order),
                    )
                })
                .collect();
            let fixed = FixedCouponSpec {
                rate: dec!(0.075),
                ..fixed_spec(Tenor::quarterly())
            };
            let fee = quarterly_fee(
                FeeBase::Undrawn {
                    commitment: usd(10_000_000.0),
                },
                dec!(50),
                FeeAccrualBasis::TimeWeightedAverage,
            );
            let build = |draws: &[PrincipalEventSpec],
                         prepays: &[PrincipalEventSpec],
                         fixed: &FixedCouponSpec,
                         fee: &FeeSpec| {
                let mut builder = CashFlowSchedule::builder();
                let _ = builder
                    .principal(usd(4_000_000.0), base, maturity)
                    .amortization(AmortizationSpec::LinearTo {
                        final_notional: usd(2_000_000.0),
                    })
                    .prepayment_application_order(PrepaymentApplicationOrder::InverseOrder)
                    .fixed_cf(fixed.clone())
                    .fee(fee.clone());
                for event in draws {
                    let _ = builder.add_principal_event(event.clone());
                }
                for event in prepays {
                    let _ = builder.add_principal_event(event.clone());
                }
                builder.build(None, None).expect("valid DDTL schedule")
            };
            b.iter(|| {
                black_box(build(
                    black_box(&draw_events),
                    black_box(&prepay_events),
                    black_box(&fixed),
                    black_box(&fee),
                ))
            });
        });
    }
}

fn bench_build_structured(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_structured");
    bench_build_amortizing(&mut group);
    bench_build_ddtl(&mut group);

    for years in [5i32, 10, 30] {
        let coupons = (4 * years) as usize;
        group.throughput(Throughput::Elements(coupons as u64));

        group.bench_function(format!("fixed_plus_periodic_fee_{years}y_q"), |b| {
            let base = base_date();
            let build = |base: Date, years: i32| {
                CashFlowSchedule::builder()
                    .principal(usd(1_000_000.0), base, maturity_of(base, years))
                    .fixed_cf(fixed_spec(Tenor::quarterly()))
                    .fee(quarterly_fee(
                        FeeBase::Drawn,
                        dec!(25),
                        FeeAccrualBasis::default(),
                    ))
                    .build(None, None)
                    .expect("valid fee schedule")
            };
            let schedule = build(base, years);
            require_rows(&schedule, 2 * coupons + 2);
            assert_eq!(schedule.coupons().count(), coupons);
            assert_eq!(count_kind(&schedule, CFKind::Fee), coupons);
            drop(schedule);
            b.iter(|| black_box(build(black_box(base), black_box(years))));
        });

        // 25 bp step every two years.
        group.bench_function(format!("step_up_{years}y_q"), |b| {
            let base = base_date();
            let maturity = maturity_of(base, years);
            let spec = StepUpCouponSpec {
                coupon_type: CouponType::Cash,
                initial_rate: dec!(0.04),
                step_schedule: (1..=(years - 1) / 2)
                    .map(|k| {
                        (
                            maturity_of(base, 2 * k),
                            dec!(0.04) + dec!(0.0025) * Decimal::from(k),
                        )
                    })
                    .collect(),
                schedule: schedule_params(Tenor::quarterly(), DayCount::Act365F),
            };
            let build = |spec: &StepUpCouponSpec| {
                CashFlowSchedule::builder()
                    .principal(usd(1_000_000.0), base, maturity)
                    .step_up_cf(spec.clone())
                    .build(None, None)
                    .expect("valid step-up schedule")
            };
            let schedule = build(&spec);
            require_rows(&schedule, coupons + 2);
            assert_eq!(schedule.coupons().count(), coupons);
            drop(schedule);
            b.iter(|| black_box(build(black_box(&spec))));
        });
    }

    for (years, fixed_years) in [(5i32, 2i32), (10, 3), (30, 10)] {
        let fixed_coupons = (2 * fixed_years) as usize;
        let float_coupons = (4 * (years - fixed_years)) as usize;
        group.throughput(Throughput::Elements((fixed_coupons + float_coupons) as u64));
        group.bench_function(format!("fixed_to_float_{years}y_curve25"), |b| {
            let base = base_date();
            let switch = maturity_of(base, fixed_years);
            let maturity = maturity_of(base, years);
            let market = common::forward_market(base);
            let fixed_spec = FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.055),
                schedule: schedule_params(Tenor::semi_annual(), DayCount::Thirty360),
            };
            let floating_spec = term_float_spec(Tenor::quarterly());
            let build =
                |fixed: &FixedCouponSpec, floating: &FloatingCouponSpec, market: &MarketContext| {
                    CashFlowSchedule::builder()
                        .principal(usd(1_000_000.0), base, maturity)
                        .fixed_to_float(switch, fixed.clone(), floating.clone())
                        .build(Some(market), Some(curve_base(base)))
                        .expect("valid fixed-to-float schedule")
                };
            let schedule = build(&fixed_spec, &floating_spec, &market);
            require_rows(&schedule, fixed_coupons + float_coupons + 2);
            assert_eq!(count_kind(&schedule, CFKind::Fixed), fixed_coupons);
            assert_eq!(count_kind(&schedule, CFKind::Floating), float_coupons);
            assert_eq!(count_kind(&schedule, CFKind::Notional), 2);
            assert_eq!(schedule.get_meta().projected_fixings.len(), float_coupons);
            drop(schedule);
            b.iter(|| {
                black_box(build(
                    black_box(&fixed_spec),
                    black_box(&floating_spec),
                    black_box(&market),
                ))
            });
        });
    }

    for years in [5i32, 7, 10] {
        let coupons = (4 * years) as usize;
        group.throughput(Throughput::Elements(coupons as u64));
        // 25 bp margin step every year until two years before maturity.
        group.bench_function(format!("float_margin_steps_{years}y_q_curve25"), |b| {
            let base = base_date();
            let maturity = maturity_of(base, years);
            let market = common::forward_market(base);
            let base_spec = term_float_spec(Tenor::quarterly());
            let steps: Vec<(Date, Decimal)> = (1..=years - 2)
                .map(|k| (maturity_of(base, k), Decimal::from(200 + 25 * k)))
                .collect();
            let build = |steps: &[(Date, Decimal)],
                         base_spec: &FloatingCouponSpec,
                         market: &MarketContext| {
                CashFlowSchedule::builder()
                    .principal(usd(1_000_000.0), base, maturity)
                    .float_margin_steps(steps, base_spec.clone())
                    .build(Some(market), Some(curve_base(base)))
                    .expect("valid float margin steps schedule")
            };
            let schedule = build(&steps, &base_spec, &market);
            require_rows(&schedule, coupons + 2);
            assert_eq!(schedule.coupons().count(), coupons);
            assert_eq!(schedule.get_meta().projected_fixings.len(), coupons);
            drop(schedule);
            b.iter(|| {
                black_box(build(
                    black_box(&steps),
                    black_box(&base_spec),
                    black_box(&market),
                ))
            });
        });
    }

    for years in [5i32, 10, 15] {
        let coupons = (4 * years) as usize;
        group.throughput(Throughput::Elements(coupons as u64));
        group.bench_function(format!("pik_split_program_{years}y_q"), |b| {
            let base = base_date();
            let maturity = maturity_of(base, years);
            let steps = pik_split_steps(base, years);
            let fixed = FixedCouponSpec {
                rate: dec!(0.09),
                ..fixed_spec(Tenor::quarterly())
            };
            let build = |spec: &FixedCouponSpec, steps: &[(Date, CouponType)]| {
                CashFlowSchedule::builder()
                    .principal(usd(1_000_000.0), base, maturity)
                    .fixed_cf(spec.clone())
                    .payment_split_program(steps)
                    .build(None, None)
                    .expect("valid PIK/split program schedule")
            };
            b.iter(|| black_box(build(black_box(&fixed), black_box(&steps))));
        });
    }

    group.finish();
}

/// JSON build spec of the 6% quarterly bullet that `fixed_schedule` builds.
fn fixed_spec_json(years: i32) -> String {
    format!(
        r#"{{
      "notional": {{
        "initial": {{ "amount": "1000000", "currency": "USD" }},
        "amort": "none"
      }},
      "issue_date": "2025-01-15",
      "maturity": "{}-01-15",
      "coupon_program": [{{
        "kind": "fixed",
        "spec": {{
          "coupon_type": "cash",
          "rate": "0.06",
          "frequency": {{ "count": 3, "unit": "months" }},
          "day_count": "act_365f",
          "business_day_convention": "modified_following",
          "calendar_id": "weekends_only",
          "stub": "none",
          "end_of_month": false,
          "payment_lag_days": 0
        }}
      }}]
    }}"#,
        2025 + years
    )
}

fn bench_json_bridge(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_json_bridge");
    for years in [5i32, 10, 30] {
        let rows = (4 * years + 2) as usize;
        group.throughput(Throughput::Elements(rows as u64));
        group.bench_function(format!("build_{years}y_q"), |b| {
            let spec_json = fixed_spec_json(years);
            let schedule = serde_json::from_str::<CashflowScheduleBuildSpec>(&spec_json)
                .expect("valid JSON spec")
                .build(None, None)
                .expect("valid JSON schedule build");
            require_rows(&schedule, rows);
            drop(schedule);
            b.iter(|| {
                let spec: CashflowScheduleBuildSpec =
                    serde_json::from_str(black_box(&spec_json)).expect("valid JSON spec");
                let schedule = spec.build(None, None).expect("valid JSON schedule build");
                black_box(serde_json::to_string(&schedule).expect("serialize built schedule"))
            });
        });
        group.bench_function(format!("validate_{years}y_q"), |b| {
            let schedule = fixed_schedule(base_date(), years, Tenor::quarterly());
            require_rows(&schedule, rows);
            let schedule_json =
                serde_json::to_string(&schedule).expect("serialize fixture schedule");
            b.iter(|| {
                // CashFlowSchedule::deserialize delegates to CashFlowSchedule::from_flows,
                // which canonically sorts rows and runs CashFlowSchedule::validate().
                let parsed: CashFlowSchedule =
                    serde_json::from_str(black_box(&schedule_json)).expect("valid JSON schedule");
                black_box(serde_json::to_string(&parsed).expect("serialize validated schedule"))
            });
        });
        group.bench_function(format!("dated_flows_{years}y_q"), |b| {
            let schedule = fixed_schedule(base_date(), years, Tenor::quarterly());
            assert_eq!(
                schedule.dated_flows().expect("valid dated flows").len(),
                rows
            );
            b.iter(|| {
                let rows: Vec<DatedFlowJson> = black_box(&schedule)
                    .dated_flows()
                    .expect("valid dated flows")
                    .into_iter()
                    .map(DatedFlowJson::from)
                    .collect();
                black_box(serde_json::to_string(&rows).expect("serialize dated flows"))
            });
        });
    }
    group.finish();
}

fn bench_accrued_variants(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_accrued_variants");
    group.throughput(Throughput::Elements(20));
    let base = base_date();
    for (label, as_of) in [
        (
            "ex_coupon_rule_outside_window_usny_5y",
            base + time::Duration::days(400),
        ),
        (
            // One day before the April 15, 2026 coupon.
            "ex_coupon_active_negative_usny_5y",
            date(2026, Month::April, 14),
        ),
    ] {
        group.bench_with_input(BenchmarkId::from_parameter(label), &as_of, |b, &as_of| {
            let schedule = fixed_schedule(base, 5, Tenor::quarterly());
            let cfg = AccrualConfig {
                ex_coupon: Some(ExCouponRule {
                    days_before_coupon: 7,
                    calendar_id: Some("usny".into()),
                }),
            };
            b.iter(|| {
                black_box(
                    accrued_interest(
                        black_box(&schedule),
                        black_box(as_of),
                        finstack_quant_core::currency::Currency::USD,
                        black_box(&cfg),
                    )
                    .expect("valid ex-coupon accrual")
                    .amount(),
                )
            });
        });
    }
    group.finish();
}

/// Builds of a 16-year quarterly loan half a year after issue. `pieces` equal
/// coupon windows cover the loan, and `history` weekday fixings precede the
/// valuation date.
fn bench_history_builds(c: &mut Criterion) {
    const COUPONS: u64 = 64;
    const MONTHS: i32 = 192;
    for (group_name, index_id, compounding) in [
        ("ccm_build_term_history", "CCM-TERM", None),
        (
            "ccm_build_overnight_history",
            "CCM-ON",
            Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
        ),
    ] {
        let mut group = c.benchmark_group(group_name);
        group.throughput(Throughput::Elements(COUPONS));
        for (pieces, history) in [(16, 250), (16, 1_250), (16, 2_500), (1, 2_500), (4, 2_500)] {
            group.bench_function(format!("mixed_p{pieces}_hist{history}"), |b| {
                let issue = base_date();
                let as_of = date(2025, Month::July, 16);
                let fixings = ScalarTimeSeries::new(
                    format!("FIXING:{index_id}"),
                    usd_market::weekday_fixings(as_of - time::Duration::DAY, history),
                    Some(Currency::USD),
                    SeriesInterpolation::Linear,
                    SeriesExtrapolation::Error,
                )
                .expect("valid fixing series");
                let market = MarketContext::new()
                    .insert(forward_curve(
                        index_id,
                        curve_base(issue),
                        None,
                        common::rising_rate,
                    ))
                    .expect("insert forward curve")
                    .insert_series(fixings);
                let spec = match compounding {
                    None => term_float_spec(Tenor::quarterly()),
                    Some(method) => schedules::overnight_float_spec(Tenor::quarterly(), method),
                };
                let spec = FloatingCouponSpec {
                    rate_spec: FloatingRateSpec {
                        index_id: index_id.into(),
                        forward_curve_id: index_id.into(),
                        ..spec.rate_spec
                    },
                    ..spec
                };
                let month = |months: i32| issue.add_months(months).expect("valid window date");
                let mut builder = CashFlowSchedule::builder();
                let _ = builder.principal(usd(1_000_000.0), issue, month(MONTHS));
                for piece in 0..pieces {
                    let _ = builder.add_floating_window(
                        month(MONTHS * piece / pieces),
                        month(MONTHS * (piece + 1) / pieces),
                        spec.clone(),
                    );
                }
                b.iter(|| {
                    black_box(
                        black_box(&builder)
                            .build(Some(black_box(&market)), Some(black_box(as_of)))
                            .expect("valid mixed-history floating build"),
                    )
                });
            });
        }
        group.finish();
    }
}

criterion_group!(
    benches,
    bench_build_fixed_schedule,
    bench_build_floating,
    bench_build_structured,
    bench_json_bridge,
    bench_accrued_variants,
    bench_aggregate_by_period,
    bench_npv,
    bench_merge_schedules,
    bench_merge_schedules_heterogeneous,
    bench_repayment_life,
    bench_schedule_lifecycle,
    bench_build_periods,
    bench_history_builds,
);
criterion_main!(benches);
