//! Checked term-structure queries and construction.
//!
//! Query fixtures and preflights are created only for the selected case.
//! Batches include result-vector allocation/drop. Construction includes the
//! supplied knot-vector clone, validation, interpolation setup and curve drop.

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

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid fixture date")
}

fn discount_knots(num_points: usize) -> Vec<(f64, f64)> {
    let pillars: Vec<(f64, f64)> =
        serde_json::from_str(include_str!("data/discount_inputs.json")).unwrap();
    pillars[..num_points].to_vec()
}

fn create_discount_curve(num_points: usize, style: InterpStyle) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots(discount_knots(num_points))
        .interp(style)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid positive discount fixture")
}

fn create_forward_curve(num_points: usize) -> ForwardCurve {
    let knots: Vec<(f64, f64)> =
        serde_json::from_str(include_str!("data/projection_inputs.json")).unwrap();
    assert_eq!(knots.len(), num_points);
    ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base_date())
        .day_count(DayCount::Act360)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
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

fn assert_close(actual: f64, expected: f64) {
    assert!(actual.is_finite(), "non-finite curve result");
    assert!(
        (actual - expected).abs() <= 2e-13 * expected.abs().max(1.0),
        "curve result {actual} differs from scalar reference {expected}"
    );
}

fn check_discount_curve(curve: &DiscountCurve, num_points: usize, style: InterpStyle) {
    assert_eq!(curve.id().as_str(), "USD-OIS");
    assert_eq!(curve.base_date(), base_date());
    assert_eq!(curve.interp_style(), style);
    assert_eq!(curve.len(), num_points);
    assert_eq!(curve.knots().len(), curve.dfs().len());
    let knots = reference("knots", 50);
    for (i, (&time, &df)) in curve.knots().iter().zip(curve.dfs()).enumerate() {
        assert_eq!(time, i as f64 * 0.5);
        assert_close(df, knots[i]);
        assert_close(curve.df(time).expect("df"), df);
    }
}

// Numerical references for the deterministic query grids are prepared outside
// Criterion. The size check makes a missing row a hard error, including in batches.
fn reference(key: &str, count: usize) -> Vec<f64> {
    let mut tables: std::collections::BTreeMap<String, Vec<f64>> =
        serde_json::from_str(include_str!("data/curves.json")).unwrap();
    let values = tables.remove(key).expect("curve reference grid");
    assert_eq!(values.len(), count);
    values
}

fn query_times(size: usize) -> Vec<f64> {
    (0..size).map(|i| i as f64 * 0.05).collect()
}

fn bench_discount_curve_df(c: &mut Criterion) {
    c.bench_function("curve_discount_df_single", |b| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        check_discount_curve(&curve, 20, InterpStyle::Linear);
        assert_close(curve.df(2.5).expect("df"), 0.9048374180359595);
        b.iter(|| black_box(black_box(&curve).df(black_box(2.5)).expect("df")));
    });
    let mut group = c.benchmark_group("curve_discount_df_batch");
    let size = 100;
    group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
        let curve = create_discount_curve(20, InterpStyle::Linear);
        let times = query_times(size);
        check_discount_curve(&curve, 20, InterpStyle::Linear);
        for (&time, expected) in times.iter().zip(reference("linear", times.len())) {
            assert_close(curve.df(time).expect("df"), expected);
        }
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
        check_discount_curve(&curve, 20, InterpStyle::Linear);
        assert_close(
            curve.zero_rate(2.5, Compounding::Continuous).expect("zero"),
            0.04,
        );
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
        check_discount_curve(&curve, 20, InterpStyle::Linear);
        assert!(curve.zero_rate(0., Compounding::Continuous).is_err());
        for (&time, expected) in times[1..].iter().zip(reference("zero", times[1..].len())) {
            assert_close(
                curve
                    .zero_rate(time, Compounding::Continuous)
                    .expect("positive maturity"),
                expected,
            );
        }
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
        check_discount_curve(&curve, 20, InterpStyle::Linear);
        assert_close(
            curve.forward(1.0, 2.0).expect("valid forward interval"),
            0.04,
        );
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
        check_discount_curve(&curve, 20, InterpStyle::Linear);
        for (&(start, end), expected) in times.iter().zip(reference("forward", times.len())) {
            assert_close(
                curve.forward(start, end).expect("valid forward interval"),
                expected,
            );
        }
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
        assert_eq!(curve.id().as_str(), "USD-SOFR-3M");
        assert_eq!(curve.base_date(), base_date());
        assert_eq!(curve.knots().len(), 20);
        let expected = 0.030112781778135755;
        assert_close(
            curve.rate_between(2.5, 2.75, 0.25).expect("rate_between"),
            expected,
        );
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
        let expected = 0.030112781778135755;
        assert_eq!(curve.knots().len(), 20);
        for &time in &times {
            assert_close(
                curve.rate_between(time, time + 0.25, 0.25).expect("rate"),
                expected,
            );
        }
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
        assert_eq!(curve.id().as_str(), "CORP-AA");
        assert_eq!(curve.base_date(), base_date());
        assert_eq!(curve.recovery_rate(), 0.40);
        assert_close(curve.sp(2.5).expect("sp"), 0.951229424500714);
        b.iter(|| black_box(black_box(&curve).sp(black_box(2.5)).expect("sp")));
    });
    c.bench_function("curve_default_prob_single", |b| {
        let curve = create_hazard_curve(20);
        let expected = 0.028969248806041237;
        assert_close(
            curve
                .default_prob(1.0, 2.5)
                .expect("ordered default interval"),
            expected,
        );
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
        assert_eq!(curve.recovery_rate(), 0.40);
        for (&time, expected) in times.iter().zip(reference("sp", times.len())) {
            assert_close(curve.sp(time).expect("sp"), expected);
        }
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
            check_discount_curve(&curve, 20, style);
            let key = match style {
                InterpStyle::Linear => "linear",
                InterpStyle::CubicHermite => "hermite",
                _ => "flat",
            };
            for (&time, expected) in times.iter().zip(reference(key, times.len())) {
                assert_close(curve.df(time).expect("df"), expected);
            }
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
    let num_points = 50;
    group.bench_with_input(
        BenchmarkId::new("discount_curve", num_points),
        &num_points,
        |b, &num_points| {
            let knots = discount_knots(num_points);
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
            check_discount_curve(&build(), num_points, InterpStyle::Linear);
            b.iter(|| black_box(build()));
        },
    );

    for (name, style) in [
        ("discount_curve_cubic_hermite", InterpStyle::CubicHermite),
        (
            "discount_curve_monotone_convex",
            InterpStyle::MonotoneConvex,
        ),
        ("discount_curve_pqf", InterpStyle::PiecewiseQuadraticForward),
    ] {
        group.bench_with_input(
            BenchmarkId::new(name, num_points),
            &num_points,
            |b, &num_points| {
                let knots = discount_knots(num_points);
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
                check_discount_curve(&build(), num_points, style);
                b.iter(|| black_box(build()));
            },
        );
    }

    group.finish();
}

fn bench_curve_date_queries(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_date_queries");

    group.bench_function("discount_df_on_date", |b| {
        let curve = create_discount_curve(20, InterpStyle::LogLinear);
        let date = base_date() + Duration::days(913);

        assert_close(
            curve.df_on_date(date).expect("df_on_date"),
            0.9047878392617994,
        );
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
        assert_close(
            curve
                .zero_rate_on_date(date, Compounding::Continuous)
                .expect("zero_rate_on_date"),
            0.04,
        );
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
        let expected = 0.030112781778135755;
        assert_close(
            curve
                .rate_between_dates(start, end, accrual)
                .expect("rate_between_dates"),
            expected,
        );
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

        assert_close(
            curve.sp_on_date(date).expect("sp_on_date"),
            0.9512033637775885,
        );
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
        let expected = 0.8315199398994041;
        assert_close(bumped.df(t).expect("bumped df"), expected);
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
            for (&t, expected) in times.iter().zip(reference("parallel", times.len())) {
                assert_close(bumped.df(t).expect("bumped df"), expected);
            }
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

        let expected = 0.8321438137777889;
        assert_close(bumped.df(t).expect("key-rate df"), expected);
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
            for (&t, expected) in times.iter().zip(reference("key", times.len())) {
                assert_close(bumped.df(t).expect("key-rate df"), expected);
            }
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
            for (&(t1, t2), expected) in intervals.iter().zip(reference("default", intervals.len()))
            {
                assert_close(curve.default_prob(t1, t2).expect("default_prob"), expected);
            }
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
        assert_eq!(
            curve.condition(horizon).expect("condition").base_date(),
            horizon
        );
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
        assert_close(curve.df(t).expect("ns df"), 0.8091939906065443);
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
        assert_close(
            curve
                .zero_rate(t, Compounding::Continuous)
                .expect("ns zero"),
            0.04234332001100881,
        );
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
        assert_close(curve.df(t).expect("nss df"), 0.8143099507519101);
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
        assert_close(
            curve
                .zero_rate(t, Compounding::Continuous)
                .expect("nss zero"),
            0.04108284211529143,
        );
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
    let knots: Vec<(f64, f64)> =
        serde_json::from_str(include_str!("data/cpi_inputs.json")).unwrap();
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
        assert_close(curve.cpi(t).expect("cpi"), 325.0676991047303);
        b.iter(|| black_box(black_box(&curve).cpi(black_box(t)).expect("cpi")));
    });

    group.bench_with_input(
        BenchmarkId::new("cpi_batch", 100usize),
        &100usize,
        |b, &size| {
            let curve = create_inflation_curve();
            let times = query_times(size);
            for (&t, expected) in times.iter().zip(reference("cpi", times.len())) {
                assert_close(curve.cpi(t).expect("cpi"), expected);
            }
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
        assert_close(curve.inflation_rate(1.0, 4.0).expect("infl rate"), 0.025);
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
            for &(t1, t2) in &pairs {
                assert_close(curve.inflation_rate(t1, t2).expect("infl rate"), 0.025);
            }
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
    let knots: Vec<(f64, f64)> =
        serde_json::from_str(include_str!("data/price_inputs.json")).unwrap();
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
        assert_close(curve.price(t).expect("price"), 77.6);
        b.iter(|| black_box(black_box(&curve).price(black_box(t)).expect("price")));
    });

    group.bench_with_input(
        BenchmarkId::new("price_batch", 100usize),
        &100usize,
        |b, &size| {
            let curve = create_price_curve();
            let times = query_times(size);
            for (&t, expected) in times.iter().zip(reference("price", times.len())) {
                assert_close(curve.price(t).expect("price"), expected);
            }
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
        assert_close(curve.get_correlation(det).expect("corr"), 0.505);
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
            for (&det, expected) in dets.iter().zip(reference("corr", dets.len())) {
                assert_close(curve.get_correlation(det).expect("corr"), expected);
            }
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
            let key = match interp {
                SeriesInterpolation::Step => "step",
                SeriesInterpolation::Linear => "series",
            };
            for (&d, expected) in query_dates.iter().zip(reference(key, query_dates.len())) {
                assert_close(series.get_value(d).expect("get_value"), expected);
            }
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
