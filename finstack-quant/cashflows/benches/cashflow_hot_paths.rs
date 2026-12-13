//! Checked full-call cashflow benchmarks at representative fixed sizes.
//!
//! Fixture creation and independent output checks run only for selected cases.
//! Extraction-plus-NPV and clone-plus-merge deliberately retain their original
//! setup, allocation and destruction work inside the measured operation.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/checks.rs"]
mod checks;
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/history_workloads.rs"]
mod history_workloads;

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_cashflows::accrual::{AccrualConfig, ExCouponRule, accrued_interest_amount};
use finstack_quant_cashflows::aggregation::{
    aggregate_by_period, aggregate_cashflows_checked, calendar_year_ladder, repayment_life,
};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, BuildPeriodsParams, CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
    CouponType, FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec, FloatingLegCompounding,
    Notional, PrepaymentApplicationOrder, PrincipalEventSpec, PrincipalExchange, RollRule,
    ScheduleParams, StepUpCouponSpec, build_periods, merge_cashflow_schedules,
};
use finstack_quant_cashflows::{
    CashflowProvider, CashflowScheduleBuildSpec, CashflowScheduleSource, DatedFlowJson,
    ScheduleBuildOpts, schedule_from_classified_flows,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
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
        let notional = raw.get_notional().initial;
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

fn bench_build_fixed_schedule(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_fixed");
    group.throughput(Throughput::Elements(20));
    group.bench_function("5y_q", |b| {
        let base = fixtures::base_date();
        checks::fixed_bullet(
            &fixtures::make_fixed_schedule(base, 5, Tenor::quarterly()),
            base,
            5,
            20,
            true,
        );
        b.iter(|| {
            black_box(fixtures::make_fixed_schedule(
                black_box(base),
                black_box(5),
                black_box(Tenor::quarterly()),
            ))
        });
    });
    group.finish();
}

fn bench_aggregate_by_period(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_aggregate_by_period");
    group.throughput(Throughput::Elements(120));
    group.bench_function("120inputs_20periods_20included", |b| {
        let base = fixtures::base_date();
        let flows = fixtures::make_dated_flows(120, base);
        let periods = fixtures::make_quarterly_periods(base, 20);
        assert_eq!(flows.len(), 120);
        assert_eq!(periods.len(), 20);
        let preflight = aggregate_by_period(&flows, &periods).expect("valid nominal aggregation");
        let mut included = 0;
        let mut occupied = 0;
        for period in &periods {
            let count = flows
                .iter()
                .filter(|(date, _)| period.start <= *date && *date < period.end)
                .count();
            included += count;
            if count == 0 {
                assert!(!preflight.contains_key(&period.id));
            } else {
                occupied += 1;
                let by_currency = preflight.get(&period.id).expect("occupied nominal bucket");
                assert_eq!(by_currency.len(), 1);
                let amount = by_currency.get(&Currency::USD).expect("USD aggregation");
                assert_eq!(amount.currency(), Currency::USD);
                checks::close(amount.amount(), count as f64 * 10_000.0, 0.0);
            }
        }
        assert_eq!(included, 20);
        assert_eq!(preflight.len(), occupied);
        for (index, (date, amount)) in flows.iter().enumerate() {
            assert_eq!(*date, base + time::Duration::days((index as i64 + 1) * 90));
            assert_eq!(amount.currency(), Currency::USD);
            checks::close(amount.amount(), 10_000.0, 0.0);
        }
        drop(preflight);
        b.iter(|| {
            black_box(
                aggregate_by_period(black_box(&flows), black_box(&periods))
                    .expect("valid nominal aggregation"),
            )
        });
    });

    group.throughput(Throughput::Elements(1_000));
    for (label, is_presorted) in [
        ("1000inputs_40periods_4ccy_presorted", true),
        ("1000inputs_40periods_4ccy_unsorted", false),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &is_presorted,
            |b, &is_presorted| {
                let base = fixtures::base_date();
                let periods = fixtures::make_quarterly_periods(base, 40);
                let presorted = fixtures::make_dense_multicurrency_flows(&periods, 25);
                let flows: Vec<(Date, Money)> = if is_presorted {
                    presorted
                } else {
                    (0..1_000).map(|i| presorted[(i * 397) % 1_000]).collect()
                };
                assert_eq!(flows.len(), 1_000);
                assert_eq!(periods.len(), 40);
                assert_eq!(flows.windows(2).all(|w| w[0].0 <= w[1].0), is_presorted);
                let preflight = aggregate_by_period(&flows, &periods)
                    .expect("valid dense multi-currency aggregation");
                assert_eq!(preflight.len(), 40);
                assert_eq!(preflight.rows().len(), 160);
                let mut included = 0usize;
                for period in &periods {
                    let mut expected_by_ccy: BTreeMap<Currency, Decimal> = BTreeMap::new();
                    for &(date, amount) in &flows {
                        if period.start <= date && date < period.end {
                            included += 1;
                            let entry = expected_by_ccy
                                .entry(amount.currency())
                                .or_insert(Decimal::ZERO);
                            *entry = entry
                                .checked_add(amount.amount_decimal())
                                .expect("exact decimal sum");
                        }
                    }
                    assert_eq!(expected_by_ccy.len(), 4);
                    let actual_by_ccy = preflight.get(&period.id).expect("occupied period");
                    assert_eq!(actual_by_ccy.len(), 4);
                    for (ccy, expected_dec) in expected_by_ccy {
                        let actual = actual_by_ccy.get(&ccy).expect("currency present in period");
                        assert_eq!(actual.currency(), ccy);
                        assert_eq!(actual.amount_decimal(), expected_dec);
                    }
                }
                assert_eq!(included, 1_000);
                drop(preflight);
                b.iter(|| {
                    black_box(
                        aggregate_by_period(black_box(&flows), black_box(&periods))
                            .expect("valid dense multi-currency aggregation"),
                    )
                });
            },
        );
    }
    group.finish();
}

fn bench_aggregate_precise(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_aggregate_precise");
    group.throughput(Throughput::Elements(120));
    group.bench_function("120", |b| {
        let flows = fixtures::make_dated_flows(120, fixtures::base_date());
        let preflight = aggregate_cashflows_checked(&flows, Currency::USD).unwrap();
        assert_eq!(preflight.currency(), Currency::USD);
        checks::close(preflight.amount(), 1_200_000.0, 0.0);
        b.iter(|| {
            black_box(
                aggregate_cashflows_checked(black_box(&flows), black_box(Currency::USD))
                    .expect("valid single-currency sum"),
            )
        });
    });
    group.finish();
}

fn bench_npv(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_extract_and_npv");
    group.throughput(Throughput::Elements(12));
    group.bench_function("5y_semiannual_12rows", |b| {
        let base = fixtures::base_date();
        let market = fixtures::make_discount_market(base);
        let disc = market.get_discount("USD-OIS").unwrap();
        let schedule = fixtures::make_fixed_schedule(base, 5, Tenor::semi_annual());
        checks::fixed_bullet(&schedule, base, 5, 10, true);
        let flows = schedule.dated_flows().unwrap();
        assert_eq!(flows.len(), 12);
        for (row, flow) in flows.iter().zip(schedule.get_flows()) {
            assert_eq!(*row, (flow.get_date(), flow.get_amount()));
        }
        let expected: f64 = flows
            .iter()
            .filter(|(date, _)| *date > base)
            .map(|(date, amount)| {
                amount.amount() * disc.df_between_dates(base, *date).expect("fixture DF")
            })
            .sum();
        let preflight =
            finstack_quant_core::cashflow::npv(disc.as_ref(), base, &flows, false).unwrap();
        assert_eq!(preflight.currency(), Currency::USD);
        checks::close(preflight.amount(), expected, 1e-6);
        drop(flows);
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
    group.finish();
}

fn bench_merge_schedules(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_clone_and_merge_schedules");
    group.throughput(Throughput::Elements(240));
    group.bench_function("20schedules_240rows", |b| {
        let base = fixtures::base_date();
        let schedules: Vec<_> = (0..20)
            .map(|_| fixtures::make_fixed_schedule(base, 5, Tenor::semi_annual()))
            .collect();
        for schedule in &schedules {
            checks::fixed_bullet(schedule, base, 5, 10, true);
        }
        let preflight = merge_cashflow_schedules(
            schedules.clone(),
            fixtures::notional(20_000_000.0),
            DayCount::Act365F,
        )
        .expect("valid schedule fixture");
        checks::rows(&preflight, 240);
        assert_eq!(preflight.coupons().count(), 200);
        assert_eq!(preflight.get_meta().issue_date, Some(base));
        assert_eq!(
            preflight.get_meta().maturity,
            schedules[0].get_meta().maturity
        );
        assert_eq!(
            preflight.get_meta().calendar_ids,
            vec!["weekends_only".to_string()]
        );
        assert!(preflight.get_meta().projected_fixings.is_empty());
        for input in schedules[0].get_flows() {
            assert_eq!(
                preflight
                    .get_flows()
                    .iter()
                    .filter(|row| row.get_date() == input.get_date()
                        && row.get_kind() == input.get_kind()
                        && row.get_amount() == input.get_amount())
                    .count(),
                20
            );
        }
        drop(preflight);
        b.iter(|| {
            black_box(
                merge_cashflow_schedules(
                    black_box(schedules.clone()),
                    Notional::par(black_box(20_000_000.0), black_box(Currency::USD))
                        .expect("valid merged notional"),
                    black_box(DayCount::Act365F),
                )
                .expect("valid schedule fixture"),
            )
        });
    });
    group.finish();
}

fn bench_merge_schedules_heterogeneous(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_merge_schedules_heterogeneous");
    for count in [20usize, 100] {
        let expected_rows = fixtures::heterogeneous_schedule_row_count(count);
        group.throughput(Throughput::Elements(expected_rows as u64));
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            let base = fixtures::base_date();
            let schedules = fixtures::make_heterogeneous_multicurrency_schedules(base, count);
            let total_rows: usize = schedules.iter().map(|s| s.get_flows().len()).sum();
            assert_eq!(total_rows, expected_rows);
            let mut expected_by_ccy: BTreeMap<Currency, usize> = BTreeMap::new();
            for schedule in &schedules {
                for flow in schedule.get_flows() {
                    *expected_by_ccy
                        .entry(flow.get_amount().currency())
                        .or_insert(0) += 1;
                }
            }
            assert_eq!(expected_by_ccy.len(), 4);
            let preflight = merge_cashflow_schedules(
                schedules.clone(),
                Notional::par(0.0, Currency::USD).expect("valid representative notional"),
                DayCount::Act365F,
            )
            .expect("valid heterogeneous merge");
            preflight.validate().expect("valid merged schedule");
            assert_eq!(preflight.get_flows().len(), total_rows);
            assert!(
                preflight
                    .get_flows()
                    .windows(2)
                    .all(|w| w[0].get_date() <= w[1].get_date())
            );
            assert!(preflight.get_meta().untracked_principal);
            assert_eq!(
                preflight.get_meta().representation,
                CashflowRepresentation::Projected
            );
            assert_eq!(
                preflight.get_meta().calendar_ids,
                vec!["gblo", "jpto", "target2", "usny"]
            );
            assert_eq!(preflight.get_meta().issue_date, None);
            assert_eq!(preflight.get_meta().maturity, None);
            let mut actual_by_ccy: BTreeMap<Currency, usize> = BTreeMap::new();
            for flow in preflight.get_flows() {
                *actual_by_ccy
                    .entry(flow.get_amount().currency())
                    .or_insert(0) += 1;
            }
            assert_eq!(actual_by_ccy, expected_by_ccy);
            drop(preflight);

            b.iter_batched(
                || schedules.clone(),
                |batch| {
                    black_box(
                        merge_cashflow_schedules(
                            black_box(batch),
                            Notional::par(black_box(0.0), black_box(Currency::USD))
                                .expect("valid representative notional"),
                            black_box(DayCount::Act365F),
                        )
                        .expect("valid heterogeneous merge"),
                    )
                },
                BatchSize::LargeInput,
            );
        });
    }
    group.finish();
}

fn bench_outstanding_by_date(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_outstanding_by_date");
    group.throughput(Throughput::Elements(40));
    group.bench_function("40", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_amortizing_schedule(base, 40);
        checks::amortization_path(&schedule, 40, base);
        b.iter(|| {
            black_box(
                black_box(&schedule)
                    .outstanding_by_date()
                    .expect("valid balance replay"),
            )
        });
    });
    group.finish();
}

fn bench_repayment_life(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_repayment_life");
    group.throughput(Throughput::Elements(40));
    group.bench_function("40", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_amortizing_schedule(base, 40);
        checks::amortization_path(&schedule, 40, base);
        let repayments = schedule.dated_flows().expect("amortization cash");
        let life = repayment_life(repayments.iter().copied(), base, Currency::USD, false)
            .expect("valid repayments")
            .expect("eligible repayments");
        checks::close(life, 90.0 / 365.0 * 41.0 / 2.0, 1e-12);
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
            let base = fixtures::base_date();
            let repayments = fixtures::make_fractional_repayments(base, n);
            assert_eq!(repayments.len(), n);
            for (date, amount) in &repayments {
                assert!(*date > base);
                assert_eq!(amount.currency(), Currency::USD);
                assert!(amount.amount_decimal().scale() >= 4);
                assert_ne!(amount.amount_decimal().mantissa() % 10, 0);
            }
            let life = repayment_life(repayments.iter().copied(), base, Currency::USD, false)
                .expect("valid fractional repayments")
                .expect("non-empty fractional repayments");
            let (weighted_days, total) =
                repayments
                    .iter()
                    .fold((0.0_f64, 0.0_f64), |(wd, tot), (date, amount)| {
                        let amt = amount.amount();
                        (wd + amt * (*date - base).whole_days() as f64, tot + amt)
                    });
            checks::close(life, weighted_days / (365.0 * total), 1e-11);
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

fn bench_schedule_lifecycle(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_schedule_lifecycle");

    group.throughput(Throughput::Elements(721));
    group.bench_function("validate_30y_m_721rows", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_amortizing_monthly_schedule(
            base,
            360,
            PrincipalExchange::InitialAndFinal,
            0,
        );
        schedule.validate().expect("valid 30Y monthly schedule");
        assert_eq!(schedule.get_flows().len(), 721);
        b.iter(|| {
            black_box(
                black_box(&schedule)
                    .validate()
                    .expect("valid 30Y monthly schedule"),
            )
        });
    });

    group.throughput(Throughput::Elements(158));
    group.bench_function("dated_flows_10y_m_pik_158rows", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 10);
        let split_steps = [
            (base.add_months(24).expect("2y split"), CouponType::Pik),
            (
                base.add_months(60).expect("5y split"),
                CouponType::Split {
                    cash_fraction: dec!(0.5),
                    pik_fraction: dec!(0.5),
                },
            ),
            (maturity, CouponType::Cash),
        ];
        let schedule = CashFlowSchedule::builder()
            .principal(
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                base,
                maturity,
            )
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.08),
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
            })
            .payment_split_program(&split_steps)
            .build(None)
            .expect("valid 10Y monthly PIK/split schedule");
        assert_eq!(schedule.get_flows().len(), 158);
        let dated = schedule.dated_flows().expect("valid dated flows");
        assert_eq!(dated.len(), 98);
        let expected: Vec<(Date, Money)> = schedule
            .get_flows()
            .iter()
            .filter(|f| f.get_kind().is_cash_settlement())
            .map(|f| (f.get_date(), f.get_amount()))
            .collect();
        assert_eq!(dated, expected);
        drop((dated, expected));
        b.iter(|| {
            black_box(
                black_box(&schedule)
                    .dated_flows()
                    .expect("valid dated flows"),
            )
        });
    });

    group.throughput(Throughput::Elements(360));
    group.bench_function("outstanding_at_dates_30y_m_360q", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_amortizing_monthly_schedule(
            base,
            360,
            PrincipalExchange::InitialAndFinal,
            0,
        );
        let query_dates: Vec<Date> = (0..360)
            .map(|i| {
                base.add_months(i as i32).expect("valid query month") + time::Duration::days(10)
            })
            .collect();
        assert!(query_dates.windows(2).all(|w| w[0] < w[1]));
        let balances = schedule
            .outstanding_at_dates(&query_dates)
            .expect("valid balance snapshots");
        assert_eq!(balances.len(), 360);
        checks::close(balances[0].amount(), 1_000_000.0, 1e-6);
        assert!(balances.windows(2).all(|w| w[0].amount() >= w[1].amount()));
        checks::close(balances[359].amount(), 1_000_000.0 / 360.0, 1e-4);
        drop(balances);
        b.iter(|| {
            black_box(
                black_box(&schedule)
                    .outstanding_at_dates(black_box(&query_dates))
                    .expect("valid balance snapshots"),
            )
        });
    });

    group.throughput(Throughput::Elements(721));
    group.bench_function("balances_by_flow_30y_m_721rows", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_amortizing_monthly_schedule(
            base,
            360,
            PrincipalExchange::InitialAndFinal,
            0,
        );
        let balances = schedule
            .balances_by_flow()
            .expect("valid per-flow balances");
        assert_eq!(balances.len(), 721);
        assert!(balances.iter().all(Option::is_some));
        let (issue_before, issue_after) = balances[0].expect("issue balance");
        checks::close(issue_before.amount(), 1_000_000.0, 1e-6);
        checks::close(issue_after.amount(), 1_000_000.0, 1e-6);
        for (flow, entry) in schedule.get_flows().iter().zip(&balances) {
            let (before, after) = entry.expect("row balance");
            if flow.get_kind() == CFKind::Fixed {
                checks::close(before.amount(), after.amount(), 1e-9);
            }
        }
        let (_, final_after) = balances
            .last()
            .expect("last balance")
            .expect("final balance");
        checks::close(final_after.amount(), 0.0, 1e-6);
        drop(balances);
        b.iter(|| {
            black_box(
                black_box(&schedule)
                    .balances_by_flow()
                    .expect("valid per-flow balances"),
            )
        });
    });

    group.throughput(Throughput::Elements(721));
    group.bench_function("normalize_public_seasoned_30y_m", |b| {
        let base = fixtures::base_date();
        let raw = fixtures::make_amortizing_monthly_schedule(
            base,
            360,
            PrincipalExchange::InitialAndFinal,
            2,
        );
        assert_eq!(raw.get_flows().len(), 721);
        let as_of = Date::from_calendar_date(2040, Month::January, 16).expect("valid as_of date");
        let market = MarketContext::new();
        let preflight_source = PrebuiltScheduleSource::new(raw.clone());
        let normalized = preflight_source
            .cashflow_schedule(&market, as_of)
            .expect("valid normalized seasoned schedule");
        normalized
            .validate()
            .expect("valid normalized seasoned schedule");
        assert!(normalized.get_flows().iter().all(|f| f.get_date() >= as_of));
        assert!(matches!(
            normalized.get_notional().amort,
            AmortizationSpec::None
        ));
        checks::close(normalized.get_notional().initial.amount(), 500_000.0, 1e-6);
        assert_eq!(normalized.get_flows().len(), 362);
        let pending_zeroed = normalized
            .get_flows()
            .iter()
            .filter(|f| {
                f.get_kind() == CFKind::Amortization
                    && f.get_principal_delta()
                        .is_some_and(|delta| delta.amount() == 0.0)
            })
            .count();
        assert_eq!(pending_zeroed, 1);
        checks::close(
            normalized
                .outstanding_by_date()
                .expect("valid normalized balances")
                .last()
                .expect("final normalized balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop((normalized, preflight_source));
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

    group.throughput(Throughput::Elements(721));
    group.bench_function("schedule_from_classified_flows_721rows", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_amortizing_monthly_schedule(
            base,
            360,
            PrincipalExchange::InitialAndFinal,
            0,
        );
        let canonical_flows = schedule.get_flows().to_vec();
        assert_eq!(canonical_flows.len(), 721);
        let shuffled_flows: Vec<_> = (0..721)
            .map(|i| canonical_flows[(i * 257) % 721].clone())
            .collect();
        assert!(
            !shuffled_flows
                .windows(2)
                .all(|w| w[0].get_date() <= w[1].get_date())
        );
        let meta = CashFlowMeta {
            issue_date: Some(base),
            maturity: Some(fixtures::maturity_of(base, 30)),
            calendar_ids: vec!["weekends_only".to_string()],
            ..Default::default()
        };
        let opts = ScheduleBuildOpts {
            notional_hint: Some(Money::new(1_000_000.0, Currency::USD).expect("valid notional")),
            meta,
        };
        let rebuilt =
            schedule_from_classified_flows(shuffled_flows.clone(), DayCount::Act365F, opts.clone())
                .expect("valid schedule_from_classified_flows");
        rebuilt.validate().expect("valid rebuilt schedule");
        assert_eq!(rebuilt.get_flows(), canonical_flows.as_slice());
        checks::close(
            rebuilt
                .outstanding_by_date()
                .expect("valid rebuilt balances")
                .last()
                .expect("final rebuilt balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop((rebuilt, canonical_flows, schedule));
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

    group.throughput(Throughput::Elements(721));
    group.bench_function("from_flows_721rows", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_amortizing_monthly_schedule(
            base,
            360,
            PrincipalExchange::InitialAndFinal,
            0,
        );
        let canonical_flows = schedule.get_flows().to_vec();
        assert_eq!(canonical_flows.len(), 721);
        let shuffled_flows: Vec<_> = (0..721)
            .map(|i| canonical_flows[(i * 257) % 721].clone())
            .collect();
        assert!(
            !shuffled_flows
                .windows(2)
                .all(|w| w[0].get_date() <= w[1].get_date())
        );
        let notional = Notional::par(1_000_000.0, Currency::USD).expect("valid notional");
        let meta = CashFlowMeta {
            issue_date: Some(base),
            maturity: Some(fixtures::maturity_of(base, 30)),
            calendar_ids: vec!["weekends_only".to_string()],
            ..Default::default()
        };
        let rebuilt = CashFlowSchedule::from_flows(
            shuffled_flows.clone(),
            notional.clone(),
            DayCount::Act365F,
            meta.clone(),
        )
        .expect("valid from_flows");
        rebuilt.validate().expect("valid rebuilt schedule");
        assert_eq!(rebuilt.get_flows(), canonical_flows.as_slice());
        checks::close(
            rebuilt
                .outstanding_by_date()
                .expect("valid rebuilt balances")
                .last()
                .expect("final rebuilt balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop((rebuilt, canonical_flows, schedule));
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

    group.finish();
}

fn bench_build_periods(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_periods");

    group.throughput(Throughput::Elements(21));
    group.bench_function("imm_short_front_5y", |b| {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid start");
        let end = Date::from_calendar_date(2030, Month::March, 20).expect("valid IMM end");
        let params = BuildPeriodsParams {
            start,
            end,
            frequency: Tenor::quarterly(),
            stub: StubKind::ShortFront,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            reset_lag_days: Some(2),
            adjust_accrual_dates: true,
            roll_rule: RollRule::Imm,
        };
        let preflight = build_periods(params).expect("valid IMM short-front periods");
        assert_eq!(preflight.len(), 21);
        assert_eq!(preflight[0].unadjusted_start, start);
        assert_eq!(
            preflight[0].unadjusted_end,
            Date::from_calendar_date(2025, Month::March, 19).expect("valid IMM date")
        );
        assert_eq!(preflight.last().expect("last period").unadjusted_end, end);
        assert!(
            preflight
                .iter()
                .all(|p| p.reset_date.is_some() && p.accrual_year_fraction > 0.0)
        );
        drop(preflight);
        b.iter(|| black_box(build_periods(black_box(params)).expect("valid IMM short-front")));
    });

    group.throughput(Throughput::Elements(120));
    group.bench_function("imm_long_front_30y", |b| {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid start");
        let end = Date::from_calendar_date(2055, Month::March, 17).expect("valid IMM end");
        let params = BuildPeriodsParams {
            start,
            end,
            frequency: Tenor::quarterly(),
            stub: StubKind::LongFront,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            reset_lag_days: Some(2),
            adjust_accrual_dates: true,
            roll_rule: RollRule::Imm,
        };
        let preflight = build_periods(params).expect("valid IMM long-front periods");
        assert_eq!(preflight.len(), 120);
        assert_eq!(preflight[0].unadjusted_start, start);
        assert_eq!(
            preflight[0].unadjusted_end,
            Date::from_calendar_date(2025, Month::June, 18).expect("valid IMM date")
        );
        assert_eq!(preflight.last().expect("last period").unadjusted_end, end);
        assert!(
            preflight
                .iter()
                .all(|p| p.reset_date.is_some() && p.accrual_year_fraction > 0.0)
        );
        drop(preflight);
        b.iter(|| black_box(build_periods(black_box(params)).expect("valid IMM long-front")));
    });

    group.throughput(Throughput::Elements(21));
    group.bench_function("eom_short_back_5y", |b| {
        let start = Date::from_calendar_date(2025, Month::January, 31).expect("valid EOM start");
        let end = Date::from_calendar_date(2030, Month::March, 15).expect("valid off-EOM end");
        let params = BuildPeriodsParams {
            start,
            end,
            frequency: Tenor::quarterly(),
            stub: StubKind::ShortBack,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny",
            end_of_month: true,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };
        let preflight = build_periods(params).expect("valid EOM short-back periods");
        assert_eq!(preflight.len(), 21);
        let last = preflight.last().expect("last period");
        assert_eq!(
            last.unadjusted_start,
            Date::from_calendar_date(2030, Month::January, 31).expect("valid EOM date")
        );
        assert_eq!(last.unadjusted_end, end);
        assert!(last.accrual_year_fraction < 0.25);
        drop(preflight);
        b.iter(|| black_box(build_periods(black_box(params)).expect("valid EOM short-back")));
    });

    group.throughput(Throughput::Elements(120));
    group.bench_function("eom_long_back_30y", |b| {
        let start = Date::from_calendar_date(2025, Month::January, 31).expect("valid EOM start");
        let end = Date::from_calendar_date(2055, Month::March, 15).expect("valid off-EOM end");
        let params = BuildPeriodsParams {
            start,
            end,
            frequency: Tenor::quarterly(),
            stub: StubKind::LongBack,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny",
            end_of_month: true,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };
        let preflight = build_periods(params).expect("valid EOM long-back periods");
        assert_eq!(preflight.len(), 120);
        let last = preflight.last().expect("last period");
        assert_eq!(
            last.unadjusted_start,
            Date::from_calendar_date(2054, Month::October, 31).expect("valid EOM date")
        );
        assert_eq!(last.unadjusted_end, end);
        assert!(last.accrual_year_fraction > 0.25);
        drop(preflight);
        b.iter(|| black_box(build_periods(black_box(params)).expect("valid EOM long-back")));
    });

    group.finish();
}

fn bench_build_floating(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_floating");
    group.throughput(Throughput::Elements(20));
    group.bench_function("term_5y_q", |b| {
        let base = fixtures::base_date();
        let market = fixtures::make_forward_market(base);
        checks::floating_bullet(
            &fixtures::build_floating_term(base, 5, &market),
            base,
            5,
            20,
            false,
        );
        b.iter(|| {
            black_box(fixtures::build_floating_term(
                black_box(base),
                black_box(5),
                black_box(&market),
            ))
        });
    });
    for (label, lookback_days) in [
        ("overnight_arrears_5y_q", 0),
        ("overnight_lookback5_5y_q", 5),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &lookback_days,
            |b, &lookback_days| {
                let base = fixtures::base_date();
                let market = fixtures::make_forward_market(base);
                let method = FloatingLegCompounding::CompoundedInArrears { lookback_days };
                let preflight = fixtures::build_overnight(base, 5, method, &market);
                checks::floating_bullet(&preflight, base, 5, 20, true);
                let mut first_observation = base;
                for _ in 0..lookback_days {
                    first_observation -= time::Duration::days(1);
                    while DateExt::is_weekend(first_observation) {
                        first_observation -= time::Duration::days(1);
                    }
                }
                assert_eq!(
                    preflight
                        .get_meta()
                        .projected_fixings
                        .first()
                        .expect("first raw fixing")
                        .date,
                    first_observation
                );
                drop(preflight);
                b.iter(|| {
                    black_box(fixtures::build_overnight(
                        black_box(base),
                        black_box(5),
                        black_box(method),
                        black_box(&market),
                    ))
                });
            },
        );
    }
    group.finish();
}

fn bench_build_structured(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_build_structured");

    group.throughput(Throughput::Elements(20));
    group.bench_function("amortizing_linear_5y_q", |b| {
        let base = fixtures::base_date();
        let preflight = fixtures::build_amortizing_linear(base, 5);
        checks::rows(&preflight, 41);
        checks::fixed_amounts(&preflight);
        assert_eq!(preflight.coupons().count(), 20);
        let principal: Vec<_> = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Amortization)
            .collect();
        assert_eq!(principal.len(), 20);
        for flow in principal {
            checks::close(flow.get_amount().amount(), 50_000.0, 1e-8);
        }
        checks::close(
            preflight
                .outstanding_by_date()
                .unwrap()
                .last()
                .expect("final amortization")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop(preflight);
        b.iter(|| {
            black_box(fixtures::build_amortizing_linear(
                black_box(base),
                black_box(5),
            ))
        });
    });

    group.throughput(Throughput::Elements(20));
    group.bench_function("fixed_plus_periodic_fee_5y_q", |b| {
        let base = fixtures::base_date();
        let preflight = fixtures::build_fixed_with_periodic_fee(base, 5);
        checks::rows(&preflight, 42);
        checks::fixed_amounts(&preflight);
        assert_eq!(preflight.coupons().count(), 20);
        let fees: Vec<_> = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fee)
            .collect();
        assert_eq!(fees.len(), 20);
        for fee in fees {
            let accrual = fee.get_accrual().as_ref().expect("fee accrual metadata");
            assert_eq!(accrual.get_day_count(), DayCount::Act360);
            checks::close(
                fee.get_amount().amount(),
                1_000_000.0
                    * 0.0025
                    * (accrual.get_end() - accrual.get_start()).whole_days() as f64
                    / 360.0,
                1e-7,
            );
        }
        drop(preflight);
        b.iter(|| {
            black_box(fixtures::build_fixed_with_periodic_fee(
                black_box(base),
                black_box(5),
            ))
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("step_up_10y_q", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 10);
        let spec = StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: dec!(0.04),
            step_schedule: vec![
                (base.add_months(24).expect("2y step"), dec!(0.05)),
                (base.add_months(48).expect("4y step"), dec!(0.06)),
                (base.add_months(72).expect("6y step"), dec!(0.07)),
                (base.add_months(96).expect("8y step"), dec!(0.08)),
            ],
            schedule: fixtures::weekends_params(Tenor::quarterly()),
        };
        let build = |spec: &StepUpCouponSpec| {
            CashFlowSchedule::builder()
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    maturity,
                )
                .step_up_cf(spec.clone())
                .build(None)
                .expect("valid step-up schedule")
        };
        let preflight = build(&spec);
        checks::rows(&preflight, 42);
        assert_eq!(preflight.coupons().count(), 40);
        let expected_rates = [0.04, 0.05, 0.06, 0.07, 0.08];
        for (i, coupon) in preflight.coupons().enumerate() {
            checks::close(
                coupon.get_rate().expect("step-up coupon rate"),
                expected_rates[i / 8],
                1e-14,
            );
        }
        drop(preflight);
        b.iter(|| black_box(build(black_box(&spec))));
    });

    group.throughput(Throughput::Elements(34));
    group.bench_function("fixed_to_float_10y", |b| {
        let base = fixtures::base_date();
        let switch = fixtures::maturity_of(base, 3);
        let maturity = fixtures::maturity_of(base, 10);
        let market = fixtures::make_forward_market(base);
        let fixed_spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.055),
            schedule: ScheduleParams {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        };
        let floating_spec = fixtures::term_float_spec(Tenor::quarterly());
        let build = |fixed: &FixedCouponSpec,
                     floating: &finstack_quant_cashflows::builder::FloatingCouponSpec,
                     market: &MarketContext| {
            CashFlowSchedule::builder()
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    maturity,
                )
                .fixed_to_float(switch, fixed.clone(), floating.clone())
                .build(Some(market))
                .expect("valid fixed-to-float schedule")
        };
        let preflight = build(&fixed_spec, &floating_spec, &market);
        checks::rows(&preflight, 36);
        let fixed_count = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fixed)
            .count();
        let float_count = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Floating)
            .count();
        let notional_count = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Notional)
            .count();
        assert_eq!((fixed_count, float_count, notional_count), (6, 28, 2));
        assert_eq!(preflight.get_meta().projected_fixings.len(), 28);
        drop(preflight);
        b.iter(|| {
            black_box(build(
                black_box(&fixed_spec),
                black_box(&floating_spec),
                black_box(&market),
            ))
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("float_margin_steps_10y_q", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 10);
        let market = fixtures::make_forward_market(base);
        let base_spec = fixtures::term_float_spec(Tenor::quarterly());
        let steps: Vec<(Date, Decimal)> = (1..=8_i32)
            .map(|y| {
                (
                    base.add_months(y * 12).expect("valid margin step date"),
                    Decimal::from(200 + i64::from(y) * 25),
                )
            })
            .collect();
        let build = |steps: &[(Date, Decimal)],
                     base_spec: &finstack_quant_cashflows::builder::FloatingCouponSpec,
                     market: &MarketContext| {
            CashFlowSchedule::builder()
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    maturity,
                )
                .float_margin_steps(steps, base_spec.clone())
                .build(Some(market))
                .expect("valid float margin steps schedule")
        };
        let preflight = build(&steps, &base_spec, &market);
        checks::rows(&preflight, 42);
        assert_eq!(preflight.coupons().count(), 40);
        assert_eq!(preflight.get_meta().projected_fixings.len(), 40);
        let first_rate = preflight
            .coupons()
            .next()
            .expect("first coupon")
            .get_rate()
            .expect("first coupon rate");
        let last_rate = preflight
            .coupons()
            .last()
            .expect("last coupon")
            .get_rate()
            .expect("last coupon rate");
        checks::close(first_rate, 0.065, 1e-3);
        checks::close(last_rate, 0.085, 1e-3);
        drop(preflight);
        b.iter(|| {
            black_box(build(
                black_box(&steps),
                black_box(&base_spec),
                black_box(&market),
            ))
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("pik_split_program_10y_q", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 10);
        let steps = [
            (base.add_months(24).expect("2y split"), CouponType::Pik),
            (
                base.add_months(60).expect("5y split"),
                CouponType::Split {
                    cash_fraction: dec!(0.5),
                    pik_fraction: dec!(0.5),
                },
            ),
            (maturity, CouponType::Cash),
        ];
        let fixed_spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.09),
            schedule: fixtures::weekends_params(Tenor::quarterly()),
        };
        let build = |spec: &FixedCouponSpec, steps: &[(Date, CouponType)]| {
            CashFlowSchedule::builder()
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    maturity,
                )
                .fixed_cf(spec.clone())
                .payment_split_program(steps)
                .build(None)
                .expect("valid PIK/split program schedule")
        };
        let preflight = build(&fixed_spec, &steps);
        checks::rows(&preflight, 54);
        let pik_flows: Vec<_> = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Pik)
            .collect();
        let fixed_flows = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fixed)
            .count();
        assert_eq!(pik_flows.len(), 20);
        assert_eq!(fixed_flows, 32);
        for pik in pik_flows {
            checks::close(pik.get_amount().amount(), 0.0, 0.0);
            assert!(
                pik.get_principal_delta()
                    .expect("PIK principal delta")
                    .amount()
                    > 0.0
            );
        }
        let redemption = preflight
            .get_flows()
            .iter()
            .rev()
            .find(|f| f.get_kind() == CFKind::Notional)
            .expect("maturity redemption");
        assert!(redemption.get_amount().amount() > 1_000_000.0);
        checks::close(
            preflight
                .outstanding_by_date()
                .expect("valid PIK balances")
                .last()
                .expect("final PIK balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop(preflight);
        b.iter(|| black_box(build(black_box(&fixed_spec), black_box(&steps))));
    });

    group.throughput(Throughput::Elements(20));
    group.bench_function("ddtl_draws_and_prepayments_5y_q", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 5);
        let draw_events = [
            PrincipalEventSpec {
                date: Date::from_calendar_date(2025, Month::May, 15).expect("valid draw 1"),
                payment_date: Date::from_calendar_date(2025, Month::May, 15).expect("valid draw 1"),
                delta: Money::new(3_000_000.0, Currency::USD).expect("valid draw amount"),
                settlement_cash: None,
                kind: CFKind::Notional,
                cap_to_outstanding: false,
                application_order: None,
            },
            PrincipalEventSpec {
                date: Date::from_calendar_date(2025, Month::November, 15).expect("valid draw 2"),
                payment_date: Date::from_calendar_date(2025, Month::November, 15)
                    .expect("valid draw 2"),
                delta: Money::new(3_000_000.0, Currency::USD).expect("valid draw amount"),
                settlement_cash: None,
                kind: CFKind::Notional,
                cap_to_outstanding: false,
                application_order: None,
            },
        ];
        let prepay_events = [
            PrincipalEventSpec {
                date: Date::from_calendar_date(2026, Month::August, 15).expect("valid prepay 1"),
                payment_date: Date::from_calendar_date(2026, Month::August, 15)
                    .expect("valid prepay 1"),
                delta: Money::new(-500_000.0, Currency::USD).expect("valid prepay amount"),
                settlement_cash: None,
                kind: CFKind::PrePayment,
                cap_to_outstanding: false,
                application_order: Some(PrepaymentApplicationOrder::InverseOrder),
            },
            PrincipalEventSpec {
                date: Date::from_calendar_date(2027, Month::August, 15).expect("valid prepay 2"),
                payment_date: Date::from_calendar_date(2027, Month::August, 15)
                    .expect("valid prepay 2"),
                delta: Money::new(-500_000.0, Currency::USD).expect("valid prepay amount"),
                settlement_cash: None,
                kind: CFKind::PrePayment,
                cap_to_outstanding: false,
                application_order: Some(PrepaymentApplicationOrder::ProRata),
            },
            PrincipalEventSpec {
                date: Date::from_calendar_date(2028, Month::August, 15).expect("valid prepay 3"),
                payment_date: Date::from_calendar_date(2028, Month::August, 15)
                    .expect("valid prepay 3"),
                delta: Money::new(-500_000.0, Currency::USD).expect("valid prepay amount"),
                settlement_cash: None,
                kind: CFKind::PrePayment,
                cap_to_outstanding: false,
                application_order: Some(PrepaymentApplicationOrder::ForwardOrder),
            },
        ];
        let fixed_spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.075),
            schedule: fixtures::weekends_params(Tenor::quarterly()),
        };
        let fee_spec = FeeSpec::PeriodicBp {
            base: FeeBase::Undrawn {
                commitment: Money::new(10_000_000.0, Currency::USD).expect("valid commitment"),
            },
            bp: dec!(50),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".to_string(),
            stub: StubKind::None,
            accrual_basis: FeeAccrualBasis::TimeWeightedAverage,
        };
        let build = |draws: &[PrincipalEventSpec],
                     prepays: &[PrincipalEventSpec],
                     fixed: &FixedCouponSpec,
                     fee: &FeeSpec| {
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(
                    Money::new(4_000_000.0, Currency::USD).expect("valid initial draw"),
                    base,
                    maturity,
                )
                .amortization(AmortizationSpec::LinearTo {
                    final_notional: Money::new(2_000_000.0, Currency::USD)
                        .expect("valid final notional"),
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
            builder.build(None).expect("valid DDTL schedule")
        };
        let preflight = build(&draw_events, &prepay_events, &fixed_spec, &fee_spec);
        preflight.validate().expect("valid DDTL schedule");
        let notional_flows = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Notional)
            .count();
        let prepay_flows: Vec<_> = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::PrePayment)
            .collect();
        let coupon_flows = preflight.coupons().count();
        let fee_flows = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Fee)
            .count();
        let amort_flows = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Amortization)
            .count();
        assert_eq!(notional_flows, 4);
        assert_eq!(prepay_flows.len(), 3);
        checks::close(
            prepay_flows.iter().map(|f| f.get_amount().amount()).sum(),
            1_500_000.0,
            1e-6,
        );
        assert!(coupon_flows > 20);
        assert!(fee_flows > 20);
        assert!(amort_flows > 0 && amort_flows < 20);
        checks::close(
            preflight
                .outstanding_by_date()
                .expect("valid DDTL balances")
                .last()
                .expect("final DDTL balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop(preflight);
        b.iter(|| {
            black_box(build(
                black_box(&draw_events),
                black_box(&prepay_events),
                black_box(&fixed_spec),
                black_box(&fee_spec),
            ))
        });
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("amortizing_weighted_schedule_10y_q", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 10);
        let weights: Vec<f64> = (0..40).map(|i| [1.0, 2.0, 2.0, 1.0][i % 4]).collect();
        let amort = AmortizationSpec::WeightedSchedule {
            start: None,
            end: None,
            weights,
            final_notional: Some(Money::new(200_000.0, Currency::USD).expect("valid balloon")),
        };
        let fixed_spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: fixtures::weekends_params(Tenor::quarterly()),
        };
        let build = |amort: &AmortizationSpec, fixed: &FixedCouponSpec| {
            CashFlowSchedule::builder()
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    maturity,
                )
                .amortization(amort.clone())
                .fixed_cf(fixed.clone())
                .build(None)
                .expect("valid weighted amortization schedule")
        };
        let preflight = build(&amort, &fixed_spec);
        checks::rows(&preflight, 82);
        let amort_sum: f64 = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Amortization)
            .map(|f| f.get_amount().amount())
            .sum();
        checks::close(amort_sum, 800_000.0, 1e-6);
        let balloon = preflight
            .get_flows()
            .iter()
            .rev()
            .find(|f| f.get_kind() == CFKind::Notional)
            .expect("maturity balloon");
        checks::close(balloon.get_amount().amount(), 200_000.0, 1e-6);
        checks::close(
            preflight
                .outstanding_by_date()
                .expect("valid weighted balances")
                .last()
                .expect("final weighted balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop(preflight);
        b.iter(|| black_box(build(black_box(&amort), black_box(&fixed_spec))));
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("amortizing_linear_between_10y_q", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 10);
        let amort = AmortizationSpec::LinearBetween {
            start: base.add_months(24).expect("valid IO end date"),
            end: maturity,
        };
        let fixed_spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: fixtures::weekends_params(Tenor::quarterly()),
        };
        let build = |amort: &AmortizationSpec, fixed: &FixedCouponSpec| {
            CashFlowSchedule::builder()
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    maturity,
                )
                .amortization(amort.clone())
                .fixed_cf(fixed.clone())
                .build(None)
                .expect("valid linear-between amortization schedule")
        };
        let preflight = build(&amort, &fixed_spec);
        checks::rows(&preflight, 73);
        let amort_flows: Vec<_> = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Amortization)
            .collect();
        assert_eq!(amort_flows.len(), 32);
        for flow in &amort_flows {
            checks::close(flow.get_amount().amount(), 31_250.0, 1e-6);
        }
        checks::close(
            amort_flows.iter().map(|f| f.get_amount().amount()).sum(),
            1_000_000.0,
            1e-6,
        );
        checks::close(
            preflight
                .outstanding_by_date()
                .expect("valid linear-between balances")
                .last()
                .expect("final linear-between balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop(preflight);
        b.iter(|| black_box(build(black_box(&amort), black_box(&fixed_spec))));
    });

    group.throughput(Throughput::Elements(40));
    group.bench_function("amortizing_custom_principal_10y_q", |b| {
        let base = fixtures::base_date();
        let maturity = fixtures::maturity_of(base, 10);
        let items: Vec<(Date, Money)> = (1..=20_i32)
            .map(|k| {
                (
                    base.add_months(k * 6).expect("valid custom amort date"),
                    Money::new(40_000.0, Currency::USD).expect("valid custom amort amount"),
                )
            })
            .collect();
        let amort = AmortizationSpec::CustomPrincipal { items };
        let fixed_spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: fixtures::weekends_params(Tenor::quarterly()),
        };
        let build = |amort: &AmortizationSpec, fixed: &FixedCouponSpec| {
            CashFlowSchedule::builder()
                .principal(
                    Money::new(1_000_000.0, Currency::USD).expect("valid notional"),
                    base,
                    maturity,
                )
                .amortization(amort.clone())
                .fixed_cf(fixed.clone())
                .build(None)
                .expect("valid custom principal amortization schedule")
        };
        let preflight = build(&amort, &fixed_spec);
        checks::rows(&preflight, 62);
        let amort_sum: f64 = preflight
            .get_flows()
            .iter()
            .filter(|f| f.get_kind() == CFKind::Amortization)
            .map(|f| f.get_amount().amount())
            .sum();
        checks::close(amort_sum, 800_000.0, 1e-6);
        let balloon = preflight
            .get_flows()
            .iter()
            .rev()
            .find(|f| f.get_kind() == CFKind::Notional)
            .expect("maturity balloon");
        checks::close(balloon.get_amount().amount(), 200_000.0, 1e-6);
        checks::close(
            preflight
                .outstanding_by_date()
                .expect("valid custom principal balances")
                .last()
                .expect("final custom principal balance")
                .1
                .amount(),
            0.0,
            1e-6,
        );
        drop(preflight);
        b.iter(|| black_box(build(black_box(&amort), black_box(&fixed_spec))));
    });

    group.finish();
}

fn bench_json_bridge(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_json_bridge");
    group.throughput(Throughput::Elements(22));
    group.bench_function("build_5y_q", |b| {
        let spec_json = fixtures::five_year_fixed_json();
        let preflight_schedule = serde_json::from_str::<CashflowScheduleBuildSpec>(spec_json)
            .expect("valid JSON spec")
            .build(None, None)
            .expect("valid JSON schedule build");
        checks::fixed_bullet(&preflight_schedule, fixtures::base_date(), 5, 20, true);
        let preflight_json =
            serde_json::to_string(&preflight_schedule).expect("serialize built schedule");
        let roundtrip: CashFlowSchedule =
            serde_json::from_str(&preflight_json).expect("round-trip built schedule JSON");
        checks::fixed_bullet(&roundtrip, fixtures::base_date(), 5, 20, true);
        drop((roundtrip, preflight_json, preflight_schedule));
        b.iter(|| {
            let spec: CashflowScheduleBuildSpec =
                serde_json::from_str(black_box(spec_json)).expect("valid JSON spec");
            let schedule = spec.build(None, None).expect("valid JSON schedule build");
            black_box(serde_json::to_string(&schedule).expect("serialize built schedule"))
        });
    });
    group.bench_function("validate_5y_q", |b| {
        let schedule =
            serde_json::from_str::<CashflowScheduleBuildSpec>(fixtures::five_year_fixed_json())
                .expect("valid JSON spec")
                .build(None, None)
                .expect("valid JSON schedule build");
        let schedule_json = serde_json::to_string(&schedule).expect("serialize fixture schedule");
        let parsed: CashFlowSchedule =
            serde_json::from_str(&schedule_json).expect("deserialize and validate JSON schedule");
        checks::fixed_bullet(&parsed, fixtures::base_date(), 5, 20, true);
        let reserialized = serde_json::to_string(&parsed).expect("reserialize validated schedule");
        assert_eq!(reserialized, schedule_json);
        drop((reserialized, parsed, schedule));
        b.iter(|| {
            // CashFlowSchedule::deserialize delegates to CashFlowSchedule::from_flows,
            // which canonically sorts rows and runs CashFlowSchedule::validate().
            let parsed: CashFlowSchedule =
                serde_json::from_str(black_box(&schedule_json)).expect("valid JSON schedule");
            black_box(serde_json::to_string(&parsed).expect("serialize validated schedule"))
        });
    });
    group.bench_function("dated_flows_5y_q", |b| {
        let schedule =
            serde_json::from_str::<CashflowScheduleBuildSpec>(fixtures::five_year_fixed_json())
                .expect("valid JSON spec")
                .build(None, None)
                .expect("valid JSON schedule build");
        checks::fixed_bullet(&schedule, fixtures::base_date(), 5, 20, true);
        let preflight_rows: Vec<DatedFlowJson> = schedule
            .dated_flows()
            .expect("valid dated flows")
            .into_iter()
            .map(DatedFlowJson::from)
            .collect();
        assert_eq!(preflight_rows.len(), 22);
        for (row, flow) in preflight_rows.iter().zip(schedule.get_flows()) {
            assert_eq!((row.date, row.amount), (flow.get_date(), flow.get_amount()));
            assert_eq!(row.amount.currency(), Currency::USD);
        }
        let preflight_json = serde_json::to_string(&preflight_rows).expect("serialize dated flows");
        let decoded: Vec<DatedFlowJson> =
            serde_json::from_str(&preflight_json).expect("decode dated flows JSON");
        assert_eq!(decoded.len(), 22);
        for (row, flow) in decoded.iter().zip(schedule.get_flows()) {
            assert_eq!((row.date, row.amount), (flow.get_date(), flow.get_amount()));
        }
        drop((decoded, preflight_json, preflight_rows));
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
    group.finish();
}

fn bench_calendar_year_ladder(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_calendar_year_ladder");
    group.throughput(Throughput::Elements(42));
    group.bench_function("10y_q_42rows", |b| {
        let base = fixtures::base_date();
        let schedule = fixtures::make_fixed_schedule(base, 10, Tenor::quarterly());
        checks::fixed_bullet(&schedule, base, 10, 40, true);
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
        for (label, flow) in kinds.iter().zip(schedule.get_flows()) {
            assert_eq!(label.parse::<CFKind>().unwrap(), flow.get_kind());
        }
        let amounts: Vec<f64> = schedule
            .get_flows()
            .iter()
            .map(|cf| cf.get_amount().amount())
            .collect();
        let pvs: Vec<f64> = amounts.iter().map(|amount| amount * 0.85).collect();
        let preflight = calendar_year_ladder(&dates, &kinds, &amounts, &pvs)
            .expect("canonical ladder kind labels");
        assert_eq!(preflight.len(), 11);
        for (index, row) in preflight.iter().enumerate() {
            assert_eq!(row.year, 2025 + index as i32);
            let principal = schedule
                .get_flows()
                .iter()
                .filter(|flow| {
                    flow.get_date().year() == row.year && flow.get_kind() == CFKind::Notional
                })
                .map(|flow| flow.get_amount().amount())
                .sum::<f64>();
            let coupon = schedule
                .coupons()
                .filter(|flow| flow.get_date().year() == row.year)
                .map(|flow| flow.get_amount().amount())
                .sum::<f64>();
            checks::close(row.principal, principal, 1e-7);
            checks::close(row.non_principal, coupon, 1e-7);
            checks::close(row.pv, (principal + coupon) * 0.85, 1e-7);
        }
        checks::close(preflight.iter().map(|row| row.principal).sum(), 0.0, 0.0);
        let expected_coupons =
            1_000_000.0 * 0.06 * (fixtures::maturity_of(base, 10) - base).whole_days() as f64
                / 365.0;
        checks::close(
            preflight.iter().map(|row| row.non_principal).sum(),
            expected_coupons,
            1e-6,
        );
        drop(preflight);
        b.iter(|| {
            black_box(
                calendar_year_ladder(
                    black_box(&dates),
                    black_box(&kinds),
                    black_box(&amounts),
                    black_box(&pvs),
                )
                .expect("valid calendar-year ladder"),
            )
        });
    });
    group.finish();
}

fn bench_accrued_variants(c: &mut Criterion) {
    let mut group = c.benchmark_group("cashflow_accrued_variants");
    group.throughput(Throughput::Elements(20));
    for (label, active) in [
        ("ex_coupon_rule_outside_window_usny_5y", false),
        ("ex_coupon_active_negative_usny_5y", true),
    ] {
        group.bench_with_input(BenchmarkId::from_parameter(label), &active, |b, &active| {
            let base = fixtures::base_date();
            let schedule = fixtures::make_fixed_schedule(base, 5, Tenor::quarterly());
            checks::fixed_bullet(&schedule, base, 5, 20, true);
            let payment = Date::from_calendar_date(2026, Month::April, 15).unwrap();
            let as_of = if active {
                payment - time::Duration::days(1)
            } else {
                base + time::Duration::days(400)
            };
            let rule = ExCouponRule {
                days_before_coupon: 7,
                calendar_id: Some("usny".into()),
            };
            assert_eq!(rule.is_ex_coupon(payment, as_of).unwrap(), active);
            let expected = if active {
                -1_000_000.0 * 0.06 / 365.0
            } else {
                checks::linear_accrued(&schedule, as_of)
            };
            let cfg = AccrualConfig {
                ex_coupon: Some(rule),
            };
            let preflight = accrued_interest_amount(&schedule, as_of, &cfg)
                .unwrap()
                .amount();
            checks::close(preflight, expected, 1e-7);
            assert_eq!(preflight < 0.0, active);
            b.iter(|| {
                black_box(
                    accrued_interest_amount(
                        black_box(&schedule),
                        black_box(as_of),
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

fn bench_history_builds(c: &mut Criterion) {
    for leg in [
        history_workloads::Leg::Term,
        history_workloads::Leg::Overnight,
    ] {
        let mut group = c.benchmark_group(leg.group());
        group.throughput(Throughput::Elements(history_workloads::COUPONS as u64));
        for case in history_workloads::cases(leg) {
            group.bench_with_input(
                BenchmarkId::from_parameter(case.suffix()),
                &case,
                |b, &case| {
                    let fixture =
                        history_workloads::fixture(case, history_workloads::mixed_cutoff());
                    let output = fixture
                        .builder
                        .build_as_of(&fixture.market, fixture.as_of)
                        .expect("valid mixed-history floating build");
                    drop(history_workloads::check(&fixture, &output));
                    drop(output);
                    let history_workloads::Fixture {
                        builder,
                        market,
                        as_of,
                        required_history,
                        history,
                        ..
                    } = fixture;
                    drop(required_history);
                    drop(history);
                    b.iter(|| {
                        black_box(
                            black_box(&builder)
                                .build_as_of(black_box(&market), black_box(as_of))
                                .expect("valid mixed-history floating build"),
                        )
                    });
                },
            );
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
    bench_calendar_year_ladder,
    bench_accrued_variants,
    bench_aggregate_by_period,
    bench_aggregate_precise,
    bench_npv,
    bench_merge_schedules,
    bench_merge_schedules_heterogeneous,
    bench_outstanding_by_date,
    bench_repayment_life,
    bench_schedule_lifecycle,
    bench_build_periods,
    bench_history_builds,
);
criterion_main!(benches);
