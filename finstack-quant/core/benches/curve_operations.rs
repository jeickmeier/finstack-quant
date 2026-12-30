//! Benchmarks for term-structure queries and construction.
//!
//! Each selected case builds its curve before timing. Batches include
//! result-vector allocation/drop. Construction includes the supplied knot-vector
//! clone, validation, interpolation setup and curve drop, at 10, 50 and 250 knots.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable};
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve,
    NelsonSiegelModel, ParametricCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::{
    Compounding,
    interp::{ExtrapolationPolicy, InterpStyle},
};
use std::hint::black_box;
use time::{Duration, Month};

#[path = "support/curves.rs"]
mod curves;
use curves::flat_discount_knots;

const DISCOUNT_RATE: f64 = 0.04;
const CURVE_SIZES: [usize; 3] = [10, 50, 250];

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid fixture date")
}

fn create_discount_curve(num_points: usize, style: InterpStyle) -> DiscountCurve {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots(flat_discount_knots(DISCOUNT_RATE, num_points))
        .interp(style)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid positive discount fixture");
    require_points(&curve, num_points);
    curve
}

fn create_forward_curve(num_points: usize) -> ForwardCurve {
    ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base_date())
        .day_count(DayCount::Act360)
        .knots(flat_discount_knots(0.03, num_points))
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid forward fixture")
}

fn create_hazard_curve(num_points: usize) -> HazardCurve {
    HazardCurve::builder("CORP-AA")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots((1..=num_points).map(|i| (i as f64 * 0.5, 0.02)))
        .recovery_rate(0.40)
        .build()
        .expect("valid constant-hazard fixture")
}

fn require_finite(values: impl IntoIterator<Item = f64>) {
    assert!(values.into_iter().all(f64::is_finite));
}

fn require_points(curve: &DiscountCurve, num_points: usize) {
    assert_eq!(curve.len(), num_points);
    assert_eq!(curve.knots().len(), curve.dfs().len());
}

fn query_times(size: usize) -> Vec<f64> {
    (0..size).map(|i| i as f64 * 0.05).collect()
}

fn bench_discount_curve_df(c: &mut Criterion) {
    c.bench_function("curve_discount_df_single", |b| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        require_finite([curve.df(2.5).expect("df")]);
        b.iter(|| black_box(black_box(&curve).df(black_box(2.5)).expect("df")));
    });
    let mut group = c.benchmark_group("curve_discount_df_batch");
    let size = 100;
    group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        let times = query_times(size);
        require_finite(times.iter().map(|&time| curve.df(time).expect("df")));
        b.iter(|| {
            let dfs: Vec<_> = black_box(&times)
                .iter()
                .map(|&t| curve.df(t).expect("df"))
                .collect();
            black_box(dfs)
        });
    });
    group.finish();
}

fn bench_discount_curve_zero(c: &mut Criterion) {
    c.bench_function("curve_discount_zero_single", |b| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        require_finite([curve.zero_rate(2.5, Compounding::Continuous).expect("zero")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .zero_rate(black_box(2.5), Compounding::Continuous)
                    .expect("zero"),
            )
        });
    });
    let mut group = c.benchmark_group("curve_discount_zero_batch");
    let size = 100;
    group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        let times = query_times(size);
        require_finite(times[1..].iter().map(|&time| {
            curve
                .zero_rate(time, Compounding::Continuous)
                .expect("positive maturity")
        }));
        b.iter(|| {
            let zeros: Vec<_> = black_box(&times)
                .iter()
                .filter(|&&t| t > 0.0)
                .map(|&t| curve.zero_rate(t, Compounding::Continuous).expect("zero"))
                .collect();
            black_box(zeros)
        });
    });
    group.finish();
}

fn bench_discount_curve_forward(c: &mut Criterion) {
    c.bench_function("curve_discount_forward_single", |b| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        require_finite([curve.forward(1.0, 2.0).expect("valid forward interval")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .forward(black_box(1.0), black_box(2.0))
                    .expect("valid forward interval"),
            )
        });
    });
    let mut group = c.benchmark_group("curve_discount_forward_batch");
    let size = 100;
    group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        let times: Vec<_> = (0..size)
            .map(|i| {
                let start = i as f64 * 0.1;
                (start, start + 0.25)
            })
            .collect();
        require_finite(
            times
                .iter()
                .map(|&(start, end)| curve.forward(start, end).expect("valid forward interval")),
        );
        b.iter(|| {
            let forwards: Vec<_> = black_box(&times)
                .iter()
                .map(|&(start, end)| curve.forward(start, end).expect("valid forward interval"))
                .collect();
            black_box(forwards)
        });
    });
    group.finish();
}

fn bench_forward_curve(c: &mut Criterion) {
    c.bench_function("curve_forward_rate_single", |b| {
        let curve = create_forward_curve(20);
        assert_eq!(curve.knots().len(), 20);
        require_finite([curve.rate_between(2.5, 2.75, 0.25).expect("rate_between")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .rate_between(black_box(2.5), black_box(2.75), black_box(0.25))
                    .expect("rate_between"),
            )
        });
    });
    let mut group = c.benchmark_group("curve_forward_rate_batch");
    let size = 100;
    group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
        let curve = create_forward_curve(20);
        let times = query_times(size);
        assert_eq!(curve.knots().len(), 20);
        require_finite(
            times
                .iter()
                .map(|&time| curve.rate_between(time, time + 0.25, 0.25).expect("rate")),
        );
        b.iter(|| {
            let rates: Vec<_> = black_box(&times)
                .iter()
                .map(|&t| curve.rate_between(t, t + 0.25, 0.25).expect("rate"))
                .collect();
            black_box(rates)
        });
    });
    group.finish();
}

fn bench_hazard_curve(c: &mut Criterion) {
    c.bench_function("curve_survival_prob_single", |b| {
        let curve = create_hazard_curve(20);
        require_finite([curve.sp(2.5).expect("sp")]);
        b.iter(|| black_box(black_box(&curve).sp(black_box(2.5)).expect("sp")));
    });
    c.bench_function("curve_default_prob_single", |b| {
        let curve = create_hazard_curve(20);
        require_finite([curve
            .default_prob(1.0, 2.5)
            .expect("ordered default interval")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .default_prob(black_box(1.0), black_box(2.5))
                    .expect("ordered default interval"),
            )
        });
    });
    let mut group = c.benchmark_group("curve_hazard_survival_batch");
    let size = 100;
    group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
        let curve = create_hazard_curve(20);
        let times = query_times(size);
        require_finite(times.iter().map(|&time| curve.sp(time).expect("sp")));
        b.iter(|| {
            let probabilities: Vec<_> = black_box(&times)
                .iter()
                .map(|&t| curve.sp(t).expect("sp"))
                .collect();
            black_box(probabilities)
        });
    });
    group.finish();
}

fn bench_curve_interp_styles(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_interp_styles");
    for (name, style) in [
        ("linear", InterpStyle::Linear),
        ("log_linear", InterpStyle::LogLinear),
        ("CubicHermite", InterpStyle::CubicHermite),
        ("MonotoneConvex", InterpStyle::MonotoneConvex),
        (
            "PiecewiseQuadraticForward",
            InterpStyle::PiecewiseQuadraticForward,
        ),
    ] {
        group.bench_function(name, |b| {
            let curve = create_discount_curve(20, style);
            let times = query_times(100);
            require_finite(times.iter().map(|&time| curve.df(time).expect("df")));
            b.iter(|| {
                let dfs: Vec<_> = black_box(&times)
                    .iter()
                    .map(|&t| curve.df(t).expect("df"))
                    .collect();
                black_box(dfs)
            });
        });
    }
    group.finish();
}

fn bench_curve_building(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_building");
    for num_points in CURVE_SIZES {
        group.bench_with_input(
            BenchmarkId::new("discount_curve", num_points),
            &num_points,
            |b, &num_points| {
                let knots = flat_discount_knots(DISCOUNT_RATE, num_points);
                let build = || {
                    DiscountCurve::builder("USD-OIS")
                        .base_date(base_date())
                        .day_count(DayCount::Act365F)
                        .knots(black_box(knots.clone()))
                        .interp(InterpStyle::Linear)
                        .extrapolation(ExtrapolationPolicy::Extend)
                        .build()
                        .expect("valid discount build")
                };
                require_points(&build(), num_points);
                b.iter(|| black_box(build()));
            },
        );
    }

    for (name, style) in [
        ("discount_curve_cubic_hermite", InterpStyle::CubicHermite),
        (
            "discount_curve_monotone_convex",
            InterpStyle::MonotoneConvex,
        ),
        ("discount_curve_pqf", InterpStyle::PiecewiseQuadraticForward),
    ] {
        for num_points in CURVE_SIZES {
            group.bench_with_input(
                BenchmarkId::new(name, num_points),
                &num_points,
                |b, &num_points| {
                    let knots = flat_discount_knots(DISCOUNT_RATE, num_points);
                    let build = || {
                        DiscountCurve::builder("USD-OIS")
                            .base_date(base_date())
                            .day_count(DayCount::Act365F)
                            .knots(black_box(knots.clone()))
                            .interp(style)
                            .extrapolation(ExtrapolationPolicy::Extend)
                            .build()
                            .expect("valid discount build")
                    };
                    require_points(&build(), num_points);
                    b.iter(|| black_box(build()));
                },
            );
        }
    }

    group.finish();
}

fn bench_curve_date_queries(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_date_queries");

    group.bench_function("discount_df_on_date", |b| {
        let curve = create_discount_curve(20, InterpStyle::LogLinear);
        let date = base_date() + Duration::days(913);

        require_finite([curve.df_on_date(date).expect("df_on_date")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .df_on_date(black_box(date))
                    .expect("df_on_date"),
            )
        });
    });

    group.bench_function("discount_zero_rate_on_date", |b| {
        let curve = create_discount_curve(20, InterpStyle::LogLinear);
        let date = base_date() + Duration::days(913);
        require_finite([curve
            .zero_rate_on_date(date, Compounding::Continuous)
            .expect("zero_rate_on_date")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .zero_rate_on_date(black_box(date), Compounding::Continuous)
                    .expect("zero_rate_on_date"),
            )
        });
    });

    group.bench_function("forward_rate_between_dates", |b| {
        let curve = create_forward_curve(20);
        let start = base_date() + Duration::days(360);
        let end = start + Duration::days(90);
        let accrual = 0.25;
        require_finite([curve
            .rate_between_dates(start, end, accrual)
            .expect("rate_between_dates")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .rate_between_dates(black_box(start), black_box(end), black_box(accrual))
                    .expect("rate_between_dates"),
            )
        });
    });

    group.bench_function("hazard_sp_on_date", |b| {
        let curve = create_hazard_curve(20);
        let date = base_date() + Duration::days(913);

        require_finite([curve.sp_on_date(date).expect("sp_on_date")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .sp_on_date(black_box(date))
                    .expect("sp_on_date"),
            )
        });
    });

    group.finish();
}

fn bench_curve_discount_bumped_df(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_discount_bumped_df");

    group.bench_function("parallel_single", |b| {
        let base = create_discount_curve(20, InterpStyle::LogLinear);
        let bumped = base
            .apply_bump(BumpSpec::parallel_bp(10.0))
            .expect("parallel bump");
        let t = 4.5_f64;
        require_finite([bumped.df(t).expect("bumped df")]);
        b.iter(|| black_box(black_box(&bumped).df(black_box(t)).expect("bumped df")));
    });

    group.bench_with_input(
        BenchmarkId::new("parallel_batch", 100usize),
        &100usize,
        |b, &size| {
            let base = create_discount_curve(20, InterpStyle::LogLinear);
            let bumped = base
                .apply_bump(BumpSpec::parallel_bp(10.0))
                .expect("parallel bump");
            let times: Vec<f64> = (0..size).map(|i| i as f64 * 0.1).collect();
            require_finite(times.iter().map(|&t| bumped.df(t).expect("bumped df")));
            b.iter(|| {
                let dfs: Vec<_> = black_box(&times)
                    .iter()
                    .map(|&t| bumped.df(t).expect("bumped df"))
                    .collect();
                black_box(dfs)
            });
        },
    );

    group.bench_function("key_rate_single", |b| {
        let base = create_discount_curve(20, InterpStyle::LogLinear);
        let bumped = base
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(2.0),
                5.0,
                Some(7.0),
                10.0,
            ))
            .expect("key-rate bump");
        let t = 4.5_f64;

        require_finite([bumped.df(t).expect("key-rate df")]);
        b.iter(|| black_box(black_box(&bumped).df(black_box(t)).expect("key-rate df")));
    });

    group.bench_with_input(
        BenchmarkId::new("key_rate_batch", 100usize),
        &100usize,
        |b, &size| {
            let base = create_discount_curve(20, InterpStyle::LogLinear);
            let bumped = base
                .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                    Some(2.0),
                    5.0,
                    Some(7.0),
                    10.0,
                ))
                .expect("key-rate bump");
            let times: Vec<f64> = (0..size).map(|i| i as f64 * 0.1).collect();
            require_finite(times.iter().map(|&t| bumped.df(t).expect("key-rate df")));
            b.iter(|| {
                let dfs: Vec<_> = black_box(&times)
                    .iter()
                    .map(|&t| bumped.df(t).expect("key-rate df"))
                    .collect();
                black_box(dfs)
            });
        },
    );

    group.finish();
}

fn bench_curve_hazard_intervals(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_hazard_intervals");

    group.bench_with_input(
        BenchmarkId::new("default_prob_batch", 100usize),
        &100usize,
        |b, &size| {
            let curve = create_hazard_curve(20);
            let intervals: Vec<(f64, f64)> = (0..size)
                .map(|i| {
                    let t1 = i as f64 * 0.08;
                    (t1, t1 + 0.5)
                })
                .collect();
            require_finite(
                intervals
                    .iter()
                    .map(|&(t1, t2)| curve.default_prob(t1, t2).expect("default_prob")),
            );
            b.iter(|| {
                let probs: Vec<_> = black_box(&intervals)
                    .iter()
                    .map(|&(t1, t2)| curve.default_prob(t1, t2).expect("default_prob"))
                    .collect();
                black_box(probs)
            });
        },
    );

    group.finish();
}

fn bench_curve_parametric(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_parametric");

    group.bench_function("nss_condition", |b| {
        let curve = ParametricCurve::builder("USD-NSS")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::nss(0.045, -0.015, 0.01, -0.008, 1.5, 5.0).expect("NSS"))
            .build()
            .expect("NSS curve");
        let horizon = base_date() + Duration::days(365);
        b.iter(|| {
            black_box(&curve)
                .condition(black_box(horizon))
                .expect("condition")
        });
    });

    group.bench_function("ns_df", |b| {
        let model = NelsonSiegelModel::ns(0.045, -0.015, 0.01, 2.0).expect("NS model");
        let curve = ParametricCurve::builder("USD-NS")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("NS curve");
        let t = 5.0;
        require_finite([curve.df(t).expect("ns df")]);
        b.iter(|| black_box(black_box(&curve).df(black_box(t)).expect("ns df")));
    });

    group.bench_function("ns_zero_rate", |b| {
        let model = NelsonSiegelModel::ns(0.045, -0.015, 0.01, 2.0).expect("NS model");
        let curve = ParametricCurve::builder("USD-NS")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("NS curve");
        let t = 5.0;
        require_finite([curve
            .zero_rate(t, Compounding::Continuous)
            .expect("ns zero")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .zero_rate(black_box(t), Compounding::Continuous)
                    .expect("ns zero"),
            )
        });
    });

    group.bench_function("nss_df", |b| {
        let model = NelsonSiegelModel::nss(0.045, -0.015, 0.01, -0.008, 1.5, 5.0).expect("NSS");
        let curve = ParametricCurve::builder("USD-NSS")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("NSS curve");
        let t = 5.0;
        require_finite([curve.df(t).expect("nss df")]);
        b.iter(|| black_box(black_box(&curve).df(black_box(t)).expect("nss df")));
    });

    group.bench_function("nss_zero_rate", |b| {
        let model = NelsonSiegelModel::nss(0.045, -0.015, 0.01, -0.008, 1.5, 5.0).expect("NSS");
        let curve = ParametricCurve::builder("USD-NSS")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("NSS curve");
        let t = 5.0;
        require_finite([curve
            .zero_rate(t, Compounding::Continuous)
            .expect("nss zero")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .zero_rate(black_box(t), Compounding::Continuous)
                    .expect("nss zero"),
            )
        });
    });

    group.finish();
}

fn create_inflation_curve() -> InflationCurve {
    // CPI of 300 growing 2.5% a year.
    let knots = (0..20).map(|i| {
        let time = 0.5 * i as f64;
        (time, 300.0 * 1.025_f64.powf(time))
    });
    InflationCurve::builder("US-CPI")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("inflation curve")
}

fn bench_curve_inflation(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_inflation");

    group.bench_function("cpi_single", |b| {
        let curve = create_inflation_curve();
        let t = 3.25;
        require_finite([curve.cpi(t).expect("cpi")]);
        b.iter(|| black_box(black_box(&curve).cpi(black_box(t)).expect("cpi")));
    });

    group.bench_with_input(
        BenchmarkId::new("cpi_batch", 100usize),
        &100usize,
        |b, &size| {
            let curve = create_inflation_curve();
            let times = query_times(size);
            require_finite(times.iter().map(|&t| curve.cpi(t).expect("cpi")));
            b.iter(|| {
                let cpis: Vec<_> = black_box(&times)
                    .iter()
                    .map(|&t| curve.cpi(t).expect("cpi"))
                    .collect();
                black_box(cpis)
            });
        },
    );

    group.bench_function("inflation_rate_single", |b| {
        let curve = create_inflation_curve();
        require_finite([curve.inflation_rate(1.0, 4.0).expect("infl rate")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .inflation_rate(black_box(1.0), black_box(4.0))
                    .expect("infl rate"),
            )
        });
    });

    group.bench_with_input(
        BenchmarkId::new("inflation_rate_batch", 100usize),
        &100usize,
        |b, &size| {
            let curve = create_inflation_curve();
            let pairs: Vec<(f64, f64)> = (0..size)
                .map(|i| {
                    let t1 = i as f64 * 0.05;
                    (t1, t1 + 1.0)
                })
                .collect();
            require_finite(
                pairs
                    .iter()
                    .map(|&(t1, t2)| curve.inflation_rate(t1, t2).expect("infl rate")),
            );
            b.iter(|| {
                let rates: Vec<_> = black_box(&pairs)
                    .iter()
                    .map(|&(t1, t2)| curve.inflation_rate(t1, t2).expect("infl rate"))
                    .collect();
                black_box(rates)
            });
        },
    );

    group.finish();
}

fn create_price_curve() -> PriceCurve {
    let knots = (0..20).map(|i| {
        let time = 0.5 * i as f64;
        (time, 75.0 + 0.8 * time)
    });
    PriceCurve::builder("WTI-FWD")
        .kind(PriceCurveKind::Price)
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("price curve")
}

fn bench_curve_price(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_price");

    group.bench_function("price_single", |b| {
        let curve = create_price_curve();
        let t = 3.25;
        require_finite([curve.price(t).expect("price")]);
        b.iter(|| black_box(black_box(&curve).price(black_box(t)).expect("price")));
    });

    group.bench_with_input(
        BenchmarkId::new("price_batch", 100usize),
        &100usize,
        |b, &size| {
            let curve = create_price_curve();
            let times = query_times(size);
            require_finite(times.iter().map(|&t| curve.price(t).expect("price")));
            b.iter(|| {
                let prices: Vec<_> = black_box(&times)
                    .iter()
                    .map(|&t| curve.price(t).expect("price"))
                    .collect();
                black_box(prices)
            });
        },
    );

    group.finish();
}

fn bench_curve_base_correlation(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_base_correlation");
    let knots = [
        (3.0_f64, 0.22_f64),
        (7.0, 0.36),
        (10.0, 0.45),
        (15.0, 0.56),
        (30.0, 0.75),
    ];
    group.bench_function("get_correlation_single", |b| {
        let curve = BaseCorrelationCurve::builder("CDX-IG-5Y")
            .knots(knots)
            .build()
            .expect("base corr curve");
        let det = 12.5;
        require_finite([curve.get_correlation(det).expect("corr")]);
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .get_correlation(black_box(det))
                    .expect("corr"),
            )
        });
    });

    group.bench_with_input(
        BenchmarkId::new("get_correlation_batch", 100usize),
        &100usize,
        |b, &size| {
            let curve = BaseCorrelationCurve::builder("CDX-IG-5Y")
                .knots(knots)
                .build()
                .expect("base corr curve");
            let dets: Vec<f64> = (0..size).map(|i| 1.0 + i as f64 * 0.32).collect();
            require_finite(
                dets.iter()
                    .map(|&det| curve.get_correlation(det).expect("corr")),
            );
            b.iter(|| {
                let corrs: Vec<_> = black_box(&dets)
                    .iter()
                    .map(|&d| curve.get_correlation(d).expect("corr"))
                    .collect();
                black_box(corrs)
            });
        },
    );

    group.finish();
}

fn bench_curve_scalar_series(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_scalar_series");

    for (name, interp) in [
        ("get_value_step", SeriesInterpolation::Step),
        ("get_value_linear", SeriesInterpolation::Linear),
    ] {
        group.bench_with_input(BenchmarkId::new(name, 100usize), &100usize, |b, &size| {
            // Weekly observations every 7 days across 256 points.
            let obs: Vec<(Date, f64)> = (0..256)
                .map(|i| (base_date() + Duration::days(i * 7), 100.0 + 0.7 * i as f64))
                .collect();
            let series = ScalarTimeSeries::new(
                "BENCH-SERIES",
                obs,
                Some(Currency::USD),
                interp,
                SeriesExtrapolation::Error,
            )
            .expect("scalar series");
            let query_dates: Vec<Date> = (0..size)
                .map(|i| base_date() + Duration::days(i as i64 * 17 + 3))
                .collect();
            require_finite(
                query_dates
                    .iter()
                    .map(|&d| series.get_value(d).expect("get_value")),
            );
            b.iter(|| {
                let vals: Vec<_> = black_box(&query_dates)
                    .iter()
                    .map(|&d| series.get_value(d).expect("get_value"))
                    .collect();
                black_box(vals)
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_discount_curve_df,
    bench_discount_curve_zero,
    bench_discount_curve_forward,
    bench_forward_curve,
    bench_hazard_curve,
    bench_curve_interp_styles,
    bench_curve_building,
    bench_curve_date_queries,
    bench_curve_discount_bumped_df,
    bench_curve_hazard_intervals,
    bench_curve_parametric,
    bench_curve_inflation,
    bench_curve_price,
    bench_curve_base_correlation,
    bench_curve_scalar_series,
);
criterion_main!(benches);
