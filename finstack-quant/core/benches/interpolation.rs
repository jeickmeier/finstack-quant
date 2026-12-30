//! Benchmarks for interpolation queries; construction is excluded from timing.
//!
//! Batches include collecting and dropping a fresh result vector. Knots are
//! half-yearly discount factors at a flat 4%.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
use std::hint::black_box;

#[path = "support/curves.rs"]
mod curves;
use curves::flat_discount_knots;

fn create_test_curve(num_points: usize) -> (Box<[f64]>, Box<[f64]>) {
    let (knots, dfs): (Vec<f64>, Vec<f64>) =
        flat_discount_knots(0.04, num_points).into_iter().unzip();
    (knots.into_boxed_slice(), dfs.into_boxed_slice())
}

macro_rules! create_interp {
    ($strategy:expr, $num_points:expr) => {{
        let (knots, dfs) = create_test_curve($num_points);
        Interpolator::new($strategy, knots, dfs, ExtrapolationPolicy::Flat)
            .expect("valid positive, increasing interpolation fixture")
    }};
}

macro_rules! bench_strategy {
    ($c:expr, $strategy:ty, $name:expr) => {{
        $c.bench_function(&format!("interp_{}_single", $name), |b| {
            let interp = create_interp!($strategy, 20);
            assert!(interp.interp(2.5).expect("valid query").is_finite());
            b.iter(|| black_box(black_box(&interp).interp(black_box(2.5))));
        });

        let mut group = $c.benchmark_group(format!("interp_{}_batch", $name));
        let size = 100;
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            let interp = create_interp!($strategy, 20);
            let times: Vec<f64> = (0..size).map(|i| i as f64 * 0.1).collect();
            for &time in &times {
                assert!(interp.interp(time).expect("valid query").is_finite());
            }
            b.iter(|| {
                let values: Vec<_> = black_box(&times)
                    .iter()
                    .map(|&t| interp.interp(t))
                    .collect();
                black_box(values)
            });
        });
        group.finish();
    }};
}

fn bench_scalar_and_batch(c: &mut Criterion) {
    bench_strategy!(c, LinearStrategy, "linear");
    bench_strategy!(c, LogLinearStrategy, "log_linear");
    bench_strategy!(c, CubicHermiteStrategy, "cubic_hermite");
    bench_strategy!(c, MonotoneConvexStrategy, "monotone_convex");
}

macro_rules! bench_comparison {
    ($group:expr, $strategy:ty, $name:expr) => {{
        $group.bench_function($name, |b| {
            let interp = create_interp!($strategy, 50);
            let times: Vec<f64> = (0..100).map(|i| i as f64 * 0.05).collect();
            for &time in &times {
                assert!(interp.interp(time).expect("valid query").is_finite());
            }
            b.iter(|| {
                let values: Vec<_> = black_box(&times)
                    .iter()
                    .map(|&t| interp.interp(t))
                    .collect();
                black_box(values)
            });
        });
    }};
}

fn bench_interp_comparison(c: &mut Criterion) {
    let mut group = c.benchmark_group("interp_comparison");
    bench_comparison!(&mut group, LinearStrategy, "linear");
    bench_comparison!(&mut group, LogLinearStrategy, "log_linear");
    bench_comparison!(&mut group, CubicHermiteStrategy, "CubicHermite");
    bench_comparison!(&mut group, MonotoneConvexStrategy, "MonotoneConvex");
    bench_comparison!(
        &mut group,
        PiecewiseQuadraticForwardStrategy,
        "PiecewiseQuadraticForward"
    );
    group.finish();
}

fn bench_interp_extrapolation(c: &mut Criterion) {
    for (name, policy, time) in [
        (
            "interp_extrap_flat_zero_left",
            ExtrapolationPolicy::Flat,
            -1.0,
        ),
        (
            "interp_extrap_flat_zero_right",
            ExtrapolationPolicy::Flat,
            100.0,
        ),
        (
            "interp_extrap_flat_fwd_left",
            ExtrapolationPolicy::Extend,
            -1.0,
        ),
        (
            "interp_extrap_flat_fwd_right",
            ExtrapolationPolicy::Extend,
            100.0,
        ),
    ] {
        c.bench_function(name, |b| {
            let (knots, dfs) = create_test_curve(10);
            let interp = Interpolator::<LinearStrategy>::new(knots, dfs, policy)
                .expect("valid extrapolation fixture");
            assert!(interp.interp(time).expect("valid query").is_finite());
            b.iter(|| black_box(black_box(&interp).interp(black_box(time))));
        });
    }
}

criterion_group!(
    benches,
    bench_scalar_and_batch,
    bench_interp_comparison,
    bench_interp_extrapolation
);
criterion_main!(benches);
