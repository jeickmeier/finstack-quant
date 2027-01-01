//! Bond pricing benchmarks: PV, yield, duration, DV01, spreads, callable trees and
//! OAS, daily call windows, and stochastic-hazard least-squares Monte Carlo.
//!
//! The hazard curve has ten knots.

#[path = "support/bond.rs"]
mod bond;
#[path = "../../benches/support/mod.rs"]
mod support;

use bond::{
    AS_OF, create_hazard_market, create_market, create_stochastic_hazard_callable,
    create_test_bond, january_first,
};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use std::hint::black_box;

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(value: &Money) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(value.amount().is_finite());
}

fn check_metrics(result: &ValuationResult, metrics: &[MetricId]) {
    check_usd(&result.value);
    for metric in metrics {
        assert!(
            result.metric(metric.clone()).is_some_and(f64::is_finite),
            "{metric}"
        );
    }
}

fn bench_bond_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_pv");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let bond = create_test_bond(*tenor);
                support::bench(
                    b,
                    || {
                        bond.value(black_box(&market), black_box(AS_OF))
                            .expect("bond PV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

fn bench_street_coupon_slots(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_street_coupon_slots");
    for years in [1, 5, 30] {
        group.bench_function(BenchmarkId::from_parameter(years * 12), |b| {
            let market = create_market();
            let mut bond = create_test_bond(years);
            bond.cashflow_spec = CashflowSpec::fixed(0.05, Tenor::monthly(), DayCount::Thirty360)
                .expect("monthly fixed cash");
            bond.quote_compounding = finstack_quant_core::math::Compounding::MONTHLY;
            bond.settlement_convention = None;
            bond.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);
            support::bench(
                b,
                || {
                    bond.price_with_metrics(
                        &market,
                        bond.issue_date,
                        &[MetricId::Ytm],
                        Default::default(),
                    )
                    .expect("par monthly Street yield")
                },
                |result| check_metrics(result, &[MetricId::Ytm]),
            );
        });
    }
    group.finish();
}

fn bench_bond_ytm(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_ytm_solve");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let mut bond = create_test_bond(*tenor);
                bond.instrument_pricing_overrides =
                    InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);
                let metrics = [MetricId::Ytm];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_metrics(result, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn bench_bond_duration(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_duration");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let bond = create_test_bond(*tenor);
                let metrics = [MetricId::DurationMod, MetricId::Convexity];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_metrics(result, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn bench_bond_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_dv01");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let bond = create_test_bond(*tenor);
                let metrics = [MetricId::Dv01];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_metrics(result, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn bench_bond_yield_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_yield_dv01");
    for tenor in [2, 5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = create_market();
                let mut bond = create_test_bond(*tenor);
                bond.instrument_pricing_overrides =
                    InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.25);
                let metrics = [MetricId::YieldDv01];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(&metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metrics")
                    },
                    |result| check_metrics(result, &metrics),
                );
            },
        );
    }
    group.finish();
}

fn tree_market() -> MarketContext {
    let (kappa, sigma) = finstack_quant_models::rates::hull_white::hw1f_scalar_keys("USD-OIS");
    create_market()
        .insert_price(kappa, MarketScalar::unitless(0.03).expect("HW1F kappa"))
        .insert_price(sigma, MarketScalar::unitless(0.01).expect("HW1F sigma"))
}

fn create_callable_bond(maturity_years: i32) -> Bond {
    let mut bond = create_test_bond(maturity_years);
    let call_dates = match maturity_years {
        5 => [2027, 2028],
        10 => [2030, 2031],
        30 => [2040, 2041],
        _ => unreachable!("benchmark maturities"),
    };
    bond.call_put = Some(CallPutSchedule {
        calls: call_dates
            .into_iter()
            .zip([101.0, 100.5])
            .map(|(year, price_pct_of_par)| {
                let date = january_first(year);
                CallPut {
                    start: date,
                    end: date,
                    price_pct_of_par,
                    make_whole: None,
                }
            })
            .collect(),
        puts: Vec::new(),
    });
    bond
}

fn quoted_at_99(mut bond: Bond) -> Bond {
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(99.0);
    bond
}

fn create_floating_note(maturity_years: i32) -> Bond {
    let maturity = january_first(2025 + maturity_years);
    let mut bond = Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: format!("FRN-{}Y", maturity_years).into(),
            notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: AS_OF,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .expect("Bond::floating_with_convention should succeed with valid parameters");
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.25);
    bond
}

fn bench_callable_bond_tree_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_tree_pricing");
    for tenor in [5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = tree_market();
                let bond = create_callable_bond(*tenor);
                support::bench(
                    b,
                    || {
                        bond.value(black_box(&market), black_box(AS_OF))
                            .expect("callable tree PV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

/// OAS through the production metric (prepared tree, Brent on OAS).
fn bench_tree_oas_solver(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_tree_oas");
    for tenor in [5, 10, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Y", tenor)),
            &tenor,
            |b, tenor| {
                let market = tree_market();
                let bond = quoted_at_99(create_callable_bond(*tenor));
                let metrics = [MetricId::Oas];
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            &metrics,
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("tree OAS")
                    },
                    |result| check_metrics(result, &metrics),
                );
            },
        );
    }
    group.finish();
}

/// OAS metric on a 10Y callable at an explicit 100-step Hull-White tree.
fn bench_tree_step_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("tree_step_scaling");
    let steps = 100;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{}steps", steps)),
        &steps,
        |b, steps| {
            let market = tree_market();
            let mut bond = quoted_at_99(create_callable_bond(10));
            bond.instrument_pricing_overrides.model_config.tree_steps = Some(*steps);
            let metrics = [MetricId::Oas];
            support::bench(
                b,
                || {
                    bond.price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        &metrics,
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("100-step tree OAS")
                },
                |result| check_metrics(result, &metrics),
            );
        },
    );
    group.finish();
}

fn bench_spread_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_spread_metrics");
    for (label, metric) in [
        ("z_spread_10Y", MetricId::ZSpread),
        ("i_spread_10Y", MetricId::ISpread),
        ("asw_par_10Y", MetricId::ASWPar),
        ("asw_market_10Y", MetricId::ASWMarket),
    ] {
        group.bench_function(label, |b| {
            let market = create_market();
            let mut bond = create_test_bond(10);
            bond.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.25);
            let metrics = [metric.clone()];
            support::bench(
                b,
                || {
                    bond.price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect(label)
                },
                |result| check_metrics(result, &metrics),
            );
        });
    }
    group.bench_function("discount_margin_5Y", |b| {
        let market = create_market();
        let frn = create_floating_note(5);
        let metrics = [MetricId::DiscountMargin];
        support::bench(
            b,
            || {
                frn.price_with_metrics(
                    black_box(&market),
                    black_box(AS_OF),
                    black_box(&metrics),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("discount margin")
            },
            |result| check_metrics(result, &metrics),
        );
    });
    group.finish();
}

const BOND_LSMC_BENCH_PATHS: usize = 64;

/// Exercise the actual stochastic rates-credit LSMC path. Each case carries
/// an inclusive multi-year call window, so the engine builds daily exercise
/// opportunities. Routine runs use 64 paths to keep the full benchmark suite
/// bounded; the path count is included in every benchmark name.
fn bench_stochastic_hazard_callable_lsmc(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_stochastic_hazard_lsmc_10_knots");
    let paths = BOND_LSMC_BENCH_PATHS;
    for tenor in [5, 10] {
        for (case, floating_pik) in [
            ("fixed_daily_call", false),
            ("floating_pik_daily_call", true),
        ] {
            let id = format!("{case}_{tenor}Y_{paths}paths");
            group.bench_function(id, |b| {
                let market = create_hazard_market();
                let bond = create_stochastic_hazard_callable(tenor, floating_pik, paths);
                support::bench(
                    b,
                    || {
                        bond.value(black_box(&market), black_box(AS_OF))
                            .expect("stochastic hazard bond")
                    },
                    check_usd,
                );
            });
        }
    }
    group.finish();
}

/// A 10Y bond callable at par every day of a 5-year window (2030-2035),
/// priced on the Hull-White tree and through the production OAS metric.
fn create_call_window_bond() -> Bond {
    let mut bond = create_test_bond(10);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: january_first(2030),
            end: january_first(2035),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond
}

fn bench_call_window(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_call_window");
    group.bench_function("tree_pv_5y_window", |b| {
        let market = tree_market();
        let unquoted = create_call_window_bond();
        support::bench(
            b,
            || {
                unquoted
                    .value(black_box(&market), black_box(AS_OF))
                    .expect("call-window tree PV")
            },
            check_usd,
        );
    });
    for (label, metrics) in [
        (
            "workout_metrics_5y_window",
            vec![
                MetricId::Ytw,
                MetricId::ISpread,
                MetricId::ZSpread,
                MetricId::DurationMac,
                MetricId::DurationMod,
                MetricId::Convexity,
                MetricId::YieldDv01,
                MetricId::ASWMarket,
            ],
        ),
        ("oas_metric_5y_window", vec![MetricId::Oas]),
    ] {
        group.bench_function(label, |b| {
            let market = tree_market();
            let quoted = quoted_at_99(create_call_window_bond());
            support::bench(
                b,
                || {
                    quoted
                        .price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            &metrics,
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect(label)
                },
                |result| check_metrics(result, &metrics),
            );
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_street_coupon_slots,
    bench_bond_pv,
    bench_bond_ytm,
    bench_bond_duration,
    bench_bond_dv01,
    bench_bond_yield_dv01,
    bench_callable_bond_tree_pv,
    bench_tree_oas_solver,
    bench_tree_step_scaling,
    bench_spread_metrics,
    bench_stochastic_hazard_callable_lsmc,
    bench_call_window
);
criterion_main!(benches);
