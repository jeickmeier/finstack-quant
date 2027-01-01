//! Equity non-option instrument pricing benchmarks.
//!
//! Covers:
//! - [`Equity`]: spot equity PV.
//! - [`EquityTotalReturnSwap`]: floating financing vs equity total return.
//! - [`EquityFuture`]: cost-of-carry future pricing.
//! - [`VarianceSwap`]: fair-strike via Carr-Madan replication.
//! - [`VolatilityIndexFuture`]: VIX-style forward contract.
//! - [`EquityFutureOption`]: options on listed equity/volatility-index futures.

#[path = "../../benches/support/mod.rs"]
mod support;
#[path = "support/variance_swap.rs"]
mod variance_swap;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    PreparedVarianceSchedule, VariancePayment, VariancePhase,
};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{FinancingLegSpec, TrsScheduleSpec};
use finstack_quant_valuations_core::instruments::{
    FutureOptionModel, FutureOptionPremiumStyle, FutureOptionSettlement, FutureOptionTerms,
    ListedFutureTerms,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_equity::EquityUnderlyingParams;
use finstack_quant_valuations_equity::equity_future::EquityFuture;
use finstack_quant_valuations_equity::equity_future_option::EquityFutureOption;
use finstack_quant_valuations_equity::equity_trs::EquityTotalReturnSwap;
use finstack_quant_valuations_equity::spot::Equity;
use finstack_quant_valuations_equity::variance_swap::VarianceSwap;
use finstack_quant_valuations_equity::vol_index_future::VolatilityIndexFuture;
use rust_decimal::Decimal;
use std::hint::black_box;
use time::Month;
use time::macros::date;
use variance_swap::{
    base_date, create_equity_market, create_equity_market_at, variance_strip_market, variance_swap,
};

fn sample_equity() -> Equity {
    Equity::new("SPX-EQ", "SPX", Currency::USD, 100.0, "USD-OIS")
        .with_spot_id("SPX")
        .with_div_yield_id("SPX-DIVYIELD")
}

fn equity_trs(tenor_years: i32) -> EquityTotalReturnSwap {
    let base = base_date();
    let start = base + time::Duration::days(2);
    let end = start + time::Duration::days(365 * tenor_years as i64);

    let notional = Money::new(10_000_000.0, Currency::USD).expect("valid money fixture");
    let underlying = EquityUnderlyingParams::new("SPX-TRS", "SPX-SPOT", notional.currency())
        .with_div_yield_id(PriceId::new("SPX-DIV-YIELD"));

    let financing = FinancingLegSpec::new(
        "USD-OIS",
        "USD-SOFR-3M",
        "USD-SOFR-3M",
        2,
        Decimal::try_from(25.0).expect("spread bp"),
        DayCount::Act360,
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
    );

    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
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
        .expect("valid schedule conventions"),
    );

    EquityTotalReturnSwap::builder()
        .id(format!("EQ-TRS-{tenor_years}Y").into())
        .notional(notional)
        .underlying(underlying)
        .financing_leg(financing)
        .schedule(schedule)
        .side(PayReceive::Receive)
        .dividend_settlement(
            finstack_quant_valuations_equity::equity_trs::TrsDividendSettlement::OnDividendDate,
        )
        .build()
        .unwrap()
}

fn equity_future(settlement: Date, last_trade: Date, label: &str) -> EquityFuture {
    EquityFuture::builder()
        .id(InstrumentId::new(label))
        .underlying_ticker("SPX".to_string())
        .underlying_currency(Currency::USD)
        .terms(
            ListedFutureTerms::new(
                10.0,
                50.0,
                Currency::USD,
                4500.0,
                last_trade,
                settlement,
                Position::Long,
            )
            .unwrap(),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .div_yield_id_opt(Some("SPX-DIVYIELD".into()))
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(pv: &Money) {
    assert_eq!(pv.currency(), Currency::USD);
    assert!(pv.amount().is_finite());
}

fn bench_equity_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_pv");
    group.bench_function("spx_spot", |b| {
        let market = create_equity_market();
        let as_of = base_date();
        let equity = sample_equity();
        support::bench(
            b,
            || {
                equity
                    .value(black_box(&market), black_box(as_of))
                    .expect("spot equity PV")
            },
            check_usd,
        );
    });
    group.finish();
}

fn bench_equity_trs_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_trs_pv");
    {
        let years = 3;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{years}Y")),
            &years,
            |b, _| {
                // The January 3 financing period resets two US business days
                // earlier, across New Year's Day. The December 31 Term SOFR
                // fixing is a synthetic 2% annual rate, before the 25 bp spread.
                let fixing = ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    vec![(date!(2024 - 12 - 31), 0.02)],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("published three-month Term SOFR");
                let market = create_equity_market().insert_series(fixing);
                let as_of = base_date();
                let trs = equity_trs(years);
                support::bench(
                    b,
                    || {
                        trs.value(black_box(&market), black_box(as_of))
                            .expect("equity total-return-swap PV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

fn bench_equity_future_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_future_pv");
    group.bench_function("near_expiry", |b| {
        let market = create_equity_market();
        let as_of = base_date();
        let near_settlement = Date::from_calendar_date(2025, Month::June, 20).unwrap();
        let near_last = Date::from_calendar_date(2025, Month::June, 19).unwrap();
        let near = equity_future(near_settlement, near_last, "ES-NEAR");
        support::bench(
            b,
            || {
                near.value(black_box(&market), black_box(as_of))
                    .expect("cost-of-carry equity future PV")
            },
            check_usd,
        );
    });
    group.finish();
}

fn variance_history(swap: &VarianceSwap) -> ScalarTimeSeries {
    ScalarTimeSeries::new(
        "SPX",
        vec![
            (date!(2025 - 01 - 02), 4900.0),
            (date!(2025 - 01 - 03), 4950.0),
            (date!(2025 - 01 - 06), 5000.0),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("published series")
    .with_authority(swap.publication.authority())
    .expect("authority")
}

fn bench_variance_swap_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("variance_swap_pv");
    let jan2 = date!(2025 - 01 - 02);
    let jan3 = date!(2025 - 01 - 03);
    let jan6 = date!(2025 - 01 - 06);
    let jul1 = date!(2025 - 07 - 01);
    // One strip expiry prices at most its quoted strikes plus 130 option values: 135 on
    // the five-strike grid, 8,000 and 7,999 on the two dense ones.
    for (id, start, end, expiries) in [
        ("short_forward", jan2, jan3, 2),
        ("long_forward", jul1, date!(2025 - 07 - 02), 2),
        ("6M", jan2, jul1, 125),
        ("cap_1000000", jan2, jul1, 125),
        ("near_cap_999875", jan2, jul1, 125),
    ] {
        let as_of = base_date();
        let swap = variance_swap(start, end, as_of);
        group.bench_function(format!("prepare/{id}"), |b| {
            support::bench(
                b,
                || {
                    PreparedVarianceSchedule::prepare(
                        swap.observation_dates().expect("schedule"),
                        as_of,
                        swap.realized_var_method,
                        &swap.publication,
                    )
                    .expect("prepared schedule")
                },
                |schedule| {
                    let endpoints = schedule.replication_endpoints().expect("expiry count");
                    assert_eq!(endpoints, expiries);
                },
            );
        });
        group.bench_function(id, |b| {
            let market = match id {
                "cap_1000000" => variance_strip_market(8935),
                "near_cap_999875" => variance_strip_market(8934),
                _ => create_equity_market(),
            };
            support::bench(
                b,
                || {
                    swap.value(black_box(&market), black_box(as_of))
                        .expect("Carr-Madan equity variance-swap PV")
                },
                check_usd,
            );
        });
    }
    // A quoted volatility replaces the option strips.
    group.bench_function("flat_6M", |b| {
        let mut swap = variance_swap(jan2, jul1, base_date());
        swap.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.28);
        let market = create_equity_market();
        support::bench(
            b,
            || {
                swap.value(black_box(&market), base_date())
                    .expect("flat PV")
            },
            check_usd,
        );
    });
    // Every strike is below the forward, so the first strip fails.
    group.bench_function("reject_one_sided", |b| {
        let swap = variance_swap(jan2, jan3, base_date());
        let market = variance_strip_market(1100);
        b.iter(|| {
            black_box(
                swap.value(black_box(&market), base_date())
                    .expect_err("one-sided strike grid"),
            )
        });
    });
    // 125 expiries of 8,001 option values, then 101 of 9,901: the second is one over the cap.
    for (id, end, last_strike) in [
        ("reject_1000125", jul1, 8936),
        ("reject_1000001", date!(2025 - 05 - 27), 10836),
    ] {
        group.bench_function(id, |b| {
            let market = variance_strip_market(last_strike);
            let swap = variance_swap(jan2, end, base_date());
            b.iter(|| {
                black_box(
                    swap.value(black_box(&market), base_date())
                        .expect_err("work exceeds cap"),
                )
            });
        });
    }
    for (id, phase) in [
        ("before", VariancePhase::BeforeClose),
        ("released", VariancePhase::Released),
    ] {
        group.bench_function(format!("status/{id}"), |b| {
            let mut swap = variance_swap(jan2, jan6, jan3);
            swap.publication.phase = phase;
            let market = MarketContext::new().insert_series(variance_history(&swap));
            b.iter(|| {
                black_box(
                    swap.realized_fraction_by_observations(black_box(&market), jan3)
                        .expect("fraction"),
                )
            });
        });
    }
    group.bench_function("status/missing", |b| {
        let swap = variance_swap(jan2, jan6, jan3);
        let series = ScalarTimeSeries::new(
            "SPX",
            vec![(date!(2025 - 01 - 02), 4900.)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap()
        .with_authority(swap.publication.authority())
        .unwrap();
        let market = MarketContext::new().insert_series(series);
        b.iter(|| {
            black_box(
                swap.realized_fraction_by_observations(black_box(&market), jan3)
                    .expect_err("eligible close absent"),
            )
        });
    });
    group.bench_function("seasoned_two_lookups_135_options", |b| {
        let swap = variance_swap(jan2, jan6, jan3);
        let market = create_equity_market_at(jan3).insert_series(variance_history(&swap));
        support::bench(
            b,
            || swap.value(black_box(&market), jan3).expect("seasoned PV"),
            check_usd,
        );
    });
    for (id, payment, flows) in [
        ("fixed_three_lookups", VariancePayment::Unpaid, 1),
        (
            "discharged_no_lookups",
            VariancePayment::Discharged { date: jan6 },
            0,
        ),
    ] {
        let mut swap = variance_swap(jan2, jan6, jan6);
        swap.payment = payment;
        let mut market = MarketContext::new();
        if payment == VariancePayment::Unpaid {
            market = market.insert_series(variance_history(&swap));
        }
        group.bench_function(id, |b| {
            support::bench(
                b,
                || swap.value(black_box(&market), jan6).expect("fixed PV"),
                check_usd,
            );
        });
        group.bench_function(format!("export/{id}"), |b| {
            support::bench(
                b,
                || {
                    swap.cashflow_schedule(black_box(&market), jan6)
                        .expect("settlement schedule")
                },
                |schedule| assert_eq!(schedule.get_flows().len(), flows),
            );
        });
    }
    // Cash due in one year, so the DV01 is not zero.
    group.bench_function("fixed_dv01", |b| {
        let mut swap = variance_swap(jan2, jan6, jan6);
        swap.settlement_date = date!(2026 - 01 - 06);
        let market = create_equity_market_at(jan6).insert_series(variance_history(&swap));
        support::bench(
            b,
            || {
                swap.price_with_metrics(
                    black_box(&market),
                    jan6,
                    &[MetricId::Dv01],
                    Default::default(),
                )
                .expect("signed DV01")
            },
            |result| assert!(result.metric(MetricId::Dv01).is_some_and(f64::is_finite)),
        );
    });
    group.finish();
}

// Volatility index benchmarks

/// Benchmark three-month VIX future pricing.
///
/// Measures the vol index forward curve interpolation and discount factor
/// lookup required to mark a VIX futures position to market.
fn bench_vol_index_future_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("vol_index_future/tenor");
    {
        let (label, months) = ("3M", 3_i64);
        group.bench_with_input(BenchmarkId::from_parameter(label), &label, |b, _| {
            let market = create_equity_market();
            let as_of = base_date();
            let expiry = as_of + time::Duration::days(months * 30);
            let fut = VolatilityIndexFuture::builder()
                .id(InstrumentId::new(format!("VIX-FUT-{label}")))
                .terms(
                    ListedFutureTerms::new(
                        5.405_405_405_405_405, // USD 100,000 at 18.5 points with a 1,000 multiplier
                        1_000.0,
                        Currency::USD,
                        18.5,
                        expiry,
                        expiry,
                        Position::Long,
                    )
                    .unwrap(),
                )
                .vol_index_curve_id(CurveId::new("VIX"))
                .attributes(Attributes::new())
                .build()
                .unwrap();
            support::bench(
                b,
                || {
                    fut.value(black_box(&market), black_box(as_of))
                        .expect("volatility-index future PV")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

/// Benchmark a listed volatility-future call via Black-76.
///
/// Measures Black-76 evaluation with an explicit flat vol-of-vol quote and
/// discount factor interpolation for an option on a volatility index.
fn bench_equity_future_option_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_future_option/type");
    {
        let (label, opt_type) = ("call", OptionType::Call);
        group.bench_with_input(BenchmarkId::from_parameter(label), &label, |b, _| {
            let market = create_equity_market();
            let as_of = base_date();
            let expiry = as_of + time::Duration::days(90);
            let terms = FutureOptionTerms::builder()
                .underlying("VIX-FUT".to_string())
                .futures_price(20.0)
                .strike(20.0)
                .contracts(100.0)
                .multiplier(100.0)
                .currency(Currency::USD)
                .option_type(opt_type)
                .position(Position::Long)
                .exercise_style(ExerciseStyle::European)
                .expiry(expiry)
                .settlement(FutureOptionSettlement::Cash {
                    payment_date: expiry,
                })
                .model(FutureOptionModel::Black76)
                .premium_style(FutureOptionPremiumStyle::PremiumPaid)
                .day_count(DayCount::Act365F)
                .discount_curve_id(CurveId::new("USD-OIS"))
                .build()
                .unwrap();
            let opt = EquityFutureOption::builder()
                .id(InstrumentId::new(format!("VIX-OPT-{label}")))
                .terms(terms)
                .instrument_pricing_overrides(
                    InstrumentPricingOverrides::default().with_implied_volatility(0.80),
                )
                .attributes(Attributes::new())
                .build()
                .unwrap();
            support::bench(
                b,
                || {
                    opt.value(black_box(&market), black_box(as_of))
                        .expect("Black-76 equity future-option PV")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

criterion_group!(
    equity_pricing,
    bench_equity_pv,
    bench_equity_trs_pv,
    bench_equity_future_pv,
    bench_variance_swap_pv,
    bench_vol_index_future_pv,
    bench_equity_future_option_pv,
);
criterion_main!(equity_pricing);
