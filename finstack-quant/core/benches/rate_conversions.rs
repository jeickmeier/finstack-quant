//! Benchmarks for interest rate compounding convention conversions.
//!
//! Tests performance of:
//! - Simple to periodic rate conversions
//! - Periodic to continuous rate conversions
//! - Round-trip conversions
//! - Batch conversion scenarios
//!
//! Each selected case checks its complete output before timing against a
//! fixed Decimal reference, independently of the production
//! discount-factor round trip. Batch output allocation remains timed.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::{Compounding, z_spread_discount_factor};
use std::hint::black_box;

fn assert_rate(actual: f64, expected: f64) {
    assert!(actual.is_finite() && expected.is_finite());
    assert!(
        (actual - expected).abs() <= 1e-12,
        "converted rate {actual} differs from reference {expected}"
    );
}

fn checked_conversion(
    from: Compounding,
    rate: f64,
    years: f64,
    to: Compounding,
    expected: f64,
) -> f64 {
    let actual = from
        .convert_rate(rate, years, &to)
        .expect("valid bench conversion");
    assert_rate(actual, expected);
    actual
}

fn bench_simple_to_periodic(c: &mut Criterion) {
    let mut group = c.benchmark_group("simple_to_periodic");

    let test_cases = [
        ("short_period", 0.05, 0.25, 0.0503125),        // 3 months
        ("half_year", 0.05, 0.5, 0.05),                 // 6 months
        ("one_year", 0.05, 1.0, 0.049390153191919674),  // 1 year
        ("five_year", 0.05, 5.0, 0.045130365127145855), // 5 years
    ];

    for (name, rate, yf, expected) in test_cases {
        group.bench_function(name, |b| {
            checked_conversion(
                Compounding::Simple,
                rate,
                yf,
                Compounding::SEMI_ANNUAL,
                expected,
            );
            b.iter(|| {
                let result = Compounding::Simple.convert_rate(
                    black_box(rate),
                    black_box(yf),
                    &Compounding::SEMI_ANNUAL,
                );
                let _ = black_box(result);
            })
        });
    }

    group.finish();
}

fn bench_periodic_to_continuous(c: &mut Criterion) {
    let mut group = c.benchmark_group("periodic_to_continuous");

    let conventions = [
        (
            "annual",
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            0.048790164169432,
        ),
        ("semiannual", Compounding::SEMI_ANNUAL, 0.049385225180743),
        ("quarterly", Compounding::QUARTERLY, 0.049690079994228614),
        ("monthly", Compounding::MONTHLY, 0.049896121783964305),
    ];

    for (name, conv, expected) in conventions {
        group.bench_function(name, |b| {
            checked_conversion(conv, 0.05, 1.0, Compounding::Continuous, expected);
            b.iter(|| {
                let result =
                    conv.convert_rate(black_box(0.05), black_box(1.0), &Compounding::Continuous);
                let _ = black_box(result);
            })
        });
    }

    group.finish();
}

fn bench_continuous_to_periodic(c: &mut Criterion) {
    let mut group = c.benchmark_group("continuous_to_periodic");

    let conventions = [
        (
            "annual",
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            0.05127109637602404,
        ),
        ("semiannual", Compounding::SEMI_ANNUAL, 0.05063024104885768),
        ("quarterly", Compounding::QUARTERLY, 0.05031380616253751),
        ("monthly", Compounding::MONTHLY, 0.05010431149342236),
    ];

    for (name, conv, expected) in conventions {
        group.bench_function(name, |b| {
            checked_conversion(Compounding::Continuous, 0.05, 1.0, conv, expected);
            b.iter(|| {
                let result =
                    Compounding::Continuous.convert_rate(black_box(0.05), black_box(1.0), &conv);
                let _ = black_box(result);
            })
        });
    }

    group.finish();
}

fn bench_simple_continuous_direct(c: &mut Criterion) {
    let mut group = c.benchmark_group("simple_continuous_direct");

    let year_fractions = [
        ("3m", 0.25, 0.049690079994228614, 0.05031380616253751),
        ("6m", 0.5, 0.049385225180743, 0.05063024104885768),
        ("1y", 1.0, 0.04879016416943201, 0.05127109637602404),
        ("5y", 5.0, 0.04462871026284195, 0.0568050833375483),
    ];
    for (name, yf, continuous, simple) in year_fractions {
        group.bench_function(format!("to_continuous_{}", name), |b| {
            checked_conversion(
                Compounding::Simple,
                0.05,
                yf,
                Compounding::Continuous,
                continuous,
            );
            b.iter(|| {
                let result = Compounding::Simple.convert_rate(
                    black_box(0.05),
                    black_box(yf),
                    &Compounding::Continuous,
                );
                let _ = black_box(result);
            })
        });

        group.bench_function(format!("from_continuous_{}", name), |b| {
            checked_conversion(
                Compounding::Continuous,
                0.05,
                yf,
                Compounding::Simple,
                simple,
            );
            b.iter(|| {
                let result = Compounding::Continuous.convert_rate(
                    black_box(0.05),
                    black_box(yf),
                    &Compounding::Simple,
                );
                let _ = black_box(result);
            })
        });
    }

    group.finish();
}

fn bench_round_trip_conversions(c: &mut Criterion) {
    let mut group = c.benchmark_group("round_trip");

    group.bench_function("periodic_continuous_periodic", |b| {
        let continuous = checked_conversion(
            Compounding::SEMI_ANNUAL,
            0.05,
            1.0,
            Compounding::Continuous,
            0.049385225180743,
        );
        checked_conversion(
            Compounding::Continuous,
            continuous,
            1.0,
            Compounding::SEMI_ANNUAL,
            0.05,
        );
        b.iter(|| {
            let continuous = Compounding::SEMI_ANNUAL
                .convert_rate(black_box(0.05), black_box(1.0), &Compounding::Continuous)
                .expect("valid bench conversion");
            let back = Compounding::Continuous
                .convert_rate(
                    black_box(continuous),
                    black_box(1.0),
                    &Compounding::SEMI_ANNUAL,
                )
                .expect("valid bench conversion");
            black_box(back);
        })
    });

    group.bench_function("simple_periodic_simple", |b| {
        let periodic = checked_conversion(
            Compounding::Simple,
            0.05,
            1.0,
            Compounding::SEMI_ANNUAL,
            0.049390153191919674,
        );
        checked_conversion(
            Compounding::SEMI_ANNUAL,
            periodic,
            1.0,
            Compounding::Simple,
            0.05,
        );
        b.iter(|| {
            let periodic = Compounding::Simple
                .convert_rate(black_box(0.05), black_box(1.0), &Compounding::SEMI_ANNUAL)
                .expect("valid bench conversion");
            let back = Compounding::SEMI_ANNUAL
                .convert_rate(black_box(periodic), black_box(1.0), &Compounding::Simple)
                .expect("valid bench conversion");
            black_box(back);
        })
    });

    group.bench_function("simple_continuous_simple", |b| {
        let continuous = checked_conversion(
            Compounding::Simple,
            0.05,
            1.0,
            Compounding::Continuous,
            0.048790164169432,
        );
        checked_conversion(
            Compounding::Continuous,
            continuous,
            1.0,
            Compounding::Simple,
            0.05,
        );
        b.iter(|| {
            let continuous = Compounding::Simple
                .convert_rate(black_box(0.05), black_box(1.0), &Compounding::Continuous)
                .expect("valid bench conversion");
            let back = Compounding::Continuous
                .convert_rate(black_box(continuous), black_box(1.0), &Compounding::Simple)
                .expect("valid bench conversion");
            black_box(back);
        })
    });

    group.finish();
}

fn bench_batch_conversions(c: &mut Criterion) {
    let mut group = c.benchmark_group("batch_conversions");

    {
        let size = 100;
        group.bench_with_input(
            BenchmarkId::new("periodic_to_continuous", size),
            &size,
            |b, &size| {
                let rates: Vec<f64> = (0..size).map(|i| 0.01 + (i as f64) * 0.0001).collect();
                let results: Vec<_> = rates
                    .iter()
                    .map(|&rate| {
                        Compounding::SEMI_ANNUAL
                            .convert_rate(rate, 1.0, &Compounding::Continuous)
                            .expect("valid bench conversion")
                    })
                    .collect();
                assert_eq!(rates.len(), size);
                assert_eq!(results.len(), size);
                let expected: Vec<[f64; 2]> =
                    serde_json::from_str(include_str!("data/rates.json")).expect("rate table");
                assert_eq!(expected.len(), results.len());
                for (row, &actual) in expected.iter().zip(&results) {
                    assert_rate(actual, row[0]);
                }
                drop(results);

                b.iter(|| {
                    let results: Vec<_> = rates
                        .iter()
                        .map(|&rate| {
                            Compounding::SEMI_ANNUAL.convert_rate(
                                rate,
                                1.0,
                                &Compounding::Continuous,
                            )
                        })
                        .collect();
                    black_box(results);
                })
            },
        );

        group.bench_with_input(
            BenchmarkId::new("simple_to_periodic", size),
            &size,
            |b, &size| {
                let rates: Vec<f64> = (0..size).map(|i| 0.01 + (i as f64) * 0.0001).collect();
                let results: Vec<_> = rates
                    .iter()
                    .map(|&rate| {
                        Compounding::Simple
                            .convert_rate(rate, 1.0, &Compounding::SEMI_ANNUAL)
                            .expect("valid bench conversion")
                    })
                    .collect();
                assert_eq!(rates.len(), size);
                assert_eq!(results.len(), size);
                let expected: Vec<[f64; 2]> =
                    serde_json::from_str(include_str!("data/rates.json")).expect("rate table");
                assert_eq!(expected.len(), results.len());
                for (row, &actual) in expected.iter().zip(&results) {
                    assert_rate(actual, row[1]);
                }
                drop(results);

                b.iter(|| {
                    let results: Vec<_> = rates
                        .iter()
                        .map(|&rate| {
                            Compounding::Simple.convert_rate(rate, 1.0, &Compounding::SEMI_ANNUAL)
                        })
                        .collect();
                    black_box(results);
                })
            },
        );
    }

    group.finish();
}

fn bench_market_scenarios(c: &mut Criterion) {
    let mut group = c.benchmark_group("market_scenarios");

    // Scalar conversion only; curve construction is outside this workload.
    group.bench_function("treasury_to_continuous", |b| {
        checked_conversion(
            Compounding::SEMI_ANNUAL,
            0.025,
            1.0,
            Compounding::Continuous,
            0.024845039997114307,
        );
        b.iter(|| {
            let continuous = Compounding::SEMI_ANNUAL.convert_rate(
                black_box(0.025),
                black_box(1.0),
                &Compounding::Continuous,
            );
            let _ = black_box(continuous);
        })
    });

    // Scalar money-market quote conversion; no swap is priced here.
    group.bench_function("libor_to_swap_rate", |b| {
        checked_conversion(
            Compounding::Simple,
            0.035,
            0.25,
            Compounding::SEMI_ANNUAL,
            0.035153125,
        );
        b.iter(|| {
            let swap = Compounding::Simple.convert_rate(
                black_box(0.035),
                black_box(0.25),
                &Compounding::SEMI_ANNUAL,
            );
            let _ = black_box(swap);
        })
    });

    // Scalar annual quote conversion; no bond or option is priced here.
    group.bench_function("corporate_to_continuous", |b| {
        checked_conversion(
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            0.05,
            1.0,
            Compounding::Continuous,
            0.048790164169432,
        );
        b.iter(|| {
            let continuous = Compounding::Periodic(std::num::NonZeroU32::MIN).convert_rate(
                black_box(0.05),
                black_box(1.0),
                &Compounding::Continuous,
            );
            let _ = black_box(continuous);
        })
    });

    // Scalar continuous quote conversion; no future is priced here.
    group.bench_function("continuous_to_futures", |b| {
        checked_conversion(
            Compounding::Continuous,
            0.04,
            1.0,
            Compounding::QUARTERLY,
            0.04020066833667223,
        );
        b.iter(|| {
            let futures = Compounding::Continuous.convert_rate(
                black_box(0.04),
                black_box(1.0),
                &Compounding::QUARTERLY,
            );
            let _ = black_box(futures);
        })
    });

    group.finish();
}

fn bench_negative_rates(c: &mut Criterion) {
    let mut group = c.benchmark_group("negative_rates");

    // Modern markets sometimes have negative rates
    group.bench_function("negative_periodic_to_continuous", |b| {
        checked_conversion(
            Compounding::SEMI_ANNUAL,
            -0.005,
            1.0,
            Compounding::Continuous,
            -0.005006260436237061,
        );
        b.iter(|| {
            let continuous = Compounding::SEMI_ANNUAL.convert_rate(
                black_box(-0.005),
                black_box(1.0),
                &Compounding::Continuous,
            );
            let _ = black_box(continuous);
        })
    });

    group.bench_function("negative_round_trip", |b| {
        let continuous = checked_conversion(
            Compounding::SEMI_ANNUAL,
            -0.005,
            1.0,
            Compounding::Continuous,
            -0.005006260436237061,
        );
        checked_conversion(
            Compounding::Continuous,
            continuous,
            1.0,
            Compounding::SEMI_ANNUAL,
            -0.005,
        );
        b.iter(|| {
            let continuous = Compounding::SEMI_ANNUAL
                .convert_rate(black_box(-0.005), black_box(1.0), &Compounding::Continuous)
                .expect("valid bench conversion");
            let back = Compounding::Continuous
                .convert_rate(
                    black_box(continuous),
                    black_box(1.0),
                    &Compounding::SEMI_ANNUAL,
                )
                .expect("valid bench conversion");
            black_box(back);
        })
    });

    group.finish();
}

fn bench_rate_from_df(c: &mut Criterion) {
    let mut group = c.benchmark_group("rate_from_df");
    let t = 2.5_f64;
    let df = 0.8824969025845955;

    for (name, conv, expected) in [
        ("simple", Compounding::Simple, 0.05325938122673053),
        (
            "periodic_semiannual",
            Compounding::SEMI_ANNUAL,
            0.05063024104885768,
        ),
        ("continuous", Compounding::Continuous, 0.05),
    ] {
        group.bench_function(name, |b| {
            let actual = conv.rate_from_df(df, t).expect("rate_from_df preflight");
            assert_rate(actual, expected);
            let roundtrip = conv.df_from_rate(actual, t).expect("df roundtrip");
            assert_rate(roundtrip, df);
            b.iter(|| {
                black_box(
                    conv.rate_from_df(black_box(df), black_box(t))
                        .expect("rate_from_df"),
                )
            });
        });
    }

    group.finish();
}

fn bench_df_from_rate(c: &mut Criterion) {
    let mut group = c.benchmark_group("df_from_rate");
    let rate = 0.05_f64;
    let t = 2.5_f64;

    for (name, conv, expected) in [
        ("simple", Compounding::Simple, 0.8888888888888888),
        (
            "periodic_semiannual",
            Compounding::SEMI_ANNUAL,
            0.8838542876095173,
        ),
        ("continuous", Compounding::Continuous, 0.8824969025845955),
    ] {
        group.bench_function(name, |b| {
            let actual = conv.df_from_rate(rate, t).expect("df_from_rate preflight");
            assert!(actual > 0.0 && actual <= 1.0);
            assert_rate(actual, expected);
            b.iter(|| {
                black_box(
                    conv.df_from_rate(black_box(rate), black_box(t))
                        .expect("df_from_rate"),
                )
            });
        });
    }

    group.finish();
}

fn bench_z_spread_discount_factor(c: &mut Criterion) {
    let mut group = c.benchmark_group("z_spread_discount_factor");
    let t = 5.0_f64;
    let df_base = 0.8187307530779818;
    let z = 0.015_f64;

    for (name, conv, expected) in [
        ("continuous", Compounding::Continuous, 0.7595721232249685),
        (
            "periodic_semiannual",
            Compounding::SEMI_ANNUAL,
            0.7609055852048159,
        ),
        ("simple", Compounding::Simple, 0.771365220958941),
    ] {
        group.bench_function(name, |b| {
            let actual =
                z_spread_discount_factor(df_base, t, z, conv).expect("z_spread_df preflight");
            assert!(actual > 0.0 && actual < df_base);
            assert_rate(actual, expected);
            b.iter(|| {
                black_box(
                    z_spread_discount_factor(
                        black_box(df_base),
                        black_box(t),
                        black_box(z),
                        black_box(conv),
                    )
                    .expect("z_spread_df"),
                )
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_simple_to_periodic,
    bench_periodic_to_continuous,
    bench_continuous_to_periodic,
    bench_simple_continuous_direct,
    bench_round_trip_conversions,
    bench_batch_conversions,
    bench_market_scenarios,
    bench_negative_rates,
    bench_rate_from_df,
    bench_df_from_rate,
    bench_z_spread_discount_factor,
);
criterion_main!(benches);
