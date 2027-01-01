//! Cashflow generation benchmarks.
//!
//! Measures performance of:
//! - Fixed-rate schedule building
//! - Bond and floating/fixed swap cashflow generation
//! - Compensated aggregation of dated cashflows

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::aggregation::cash_total;
use finstack_quant_cashflows::builder::{CashFlowSchedule, CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
#[path = "../rates/tests/support/rates.rs"]
mod rates_support;
use rust_decimal_macros::dec;
use std::hint::black_box;
use time::Month;
mod support;

fn create_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (5.0, 0.88),
            (10.0, 0.70),
            (30.0, 0.40),
        ])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // 57 nodes to 30 years, denser at the short end. The zero rate rises from 4% to 5%.
    let mut points = vec![];
    let mut t: f64 = 0.0;
    for (end, step) in [(1.0, 0.125), (5.0, 0.25), (10.0, 0.3125), (30.0, 1.25)] {
        while t < end {
            t += step;
            points.push((t, 0.052 - 0.012 * (-t / 18.0).exp()));
        }
    }
    let fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base,
        &points,
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("projection curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

fn bench_bond_cashflow_generation(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_cashflow_generation");
    let tenor = 5;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{}Y", tenor)),
        &tenor,
        |b, _| {
            let market = create_market();
            let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
            let maturity = Date::from_calendar_date(2025 + tenor, Month::January, 1).unwrap();
            let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((format!("BOND-{}Y", tenor)).into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
            .expect("valid benchmark bond");
            support::bench(
                b,
                || {
                    bond.get_settlements(
                        black_box(&market),
                        black_box(issue),
                        black_box(issue),
                        true,
                    )
                    .expect("bond cashflow generation")
                },
                |flows| assert!(!flows.is_empty()),
            );
        },
    );
    group.finish();
}

fn bench_swap_cashflow_generation(c: &mut Criterion) {
    let mut group = c.benchmark_group("swap_cashflow_generation");
    let tenor = 5;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{}Y", tenor)),
        &tenor,
        |b, _| {
            let market = create_market();
            let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
            let end = Date::from_calendar_date(2025 + tenor, Month::January, 1).unwrap();
            let swap = rates_support::usd_irs_swap(
                InstrumentId::new(format!("IRS-{}Y", tenor)),
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                0.04,
                start,
                end,
                finstack_quant_valuations::instruments::PayReceive::Pay,
            )
            .expect("valid benchmark swap");
            support::bench(
                b,
                || {
                    swap.get_settlements(
                        black_box(&market),
                        black_box(start),
                        black_box(start),
                        true,
                    )
                    .expect("swap cashflow generation")
                },
                // Ten semiannual and twenty quarterly coupons.
                |flows| assert_eq!(flows.len(), 30),
            );
        },
    );
    group.finish();
}

fn bench_schedule_builder_fixed(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_builder_fixed");
    let tenor = 5;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{}Y", tenor)),
        &tenor,
        |b, _| {
            let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
            let maturity = Date::from_calendar_date(2025 + tenor, Month::January, 1).unwrap();
            let fixed_spec = FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: dec!(0.05),
                schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                    finstack_quant_cashflows::builder::ScheduleParamsInput {
                        frequency: Tenor::semi_annual(),
                        day_count: DayCount::Thirty360,
                        business_day_convention: BusinessDayConvention::Following,
                        calendar_id: Some("weekends_only".into()),
                        stub: StubKind::None,
                        grid: finstack_quant_core::dates::GridMode::Natural,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                    },
                )
                .expect("valid schedule conventions"),
            };
            let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
            support::bench(
                b,
                || {
                    let mut builder = CashFlowSchedule::builder();
                    let _ = builder
                        .principal(
                            black_box(init),
                            black_box(issue),
                            black_box(issue),
                            black_box(maturity),
                        )
                        .expect("valid principal")
                        .principal_exchange(
                            finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                        )
                        .expect("valid principal exchange")
                        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
                        .expect("valid amortization")
                        .fixed_cf(black_box(fixed_spec.clone()))
                        .expect("valid fixed cf");
                    builder.build(None, None).expect("fixed cashflow schedule")
                },
                |schedule| assert!(!schedule.get_flows().is_empty()),
            );
        },
    );
    group.finish();
}

fn bench_compensated_summation(c: &mut Criterion) {
    let mut group = c.benchmark_group("compensated_summation");
    let num_flows = 50;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{}flows", num_flows)),
        &num_flows,
        |b, _| {
            let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
            let flows: Vec<(Date, Money)> = (0..6 * num_flows)
                .step_by(6)
                .map(|months| {
                    let date = base.add_months(months).expect("semiannual fixture date");
                    (
                        date,
                        Money::new(1000.0, Currency::USD).expect("valid money fixture"),
                    )
                })
                .collect();
            b.iter(|| cash_total(black_box(&flows), Currency::USD).expect("cashflow aggregation"));
        },
    );
    group.finish();
}

criterion_group!(
    benches,
    bench_bond_cashflow_generation,
    bench_swap_cashflow_generation,
    bench_schedule_builder_fixed,
    bench_compensated_summation
);
criterion_main!(benches);
