//! Benchmarks for interpolation queries; construction is excluded from timing.
//!
//! Batches collect and drop a fresh vector of 100 results, spread over 30-year
//! curves of 10, 25 and 50 knots with rising rates. The other cases use
//! half-yearly discount factors at a flat 4%.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
use std::hint::black_box;

#[path = "support/curves.rs"]
mod curves;
use curves::flat_discount_knots;
#[path = "support/horizon.rs"]
mod horizon;
use horizon::{KNOT_COUNTS, query_times, rising_discount_knots};

fn split(curve: Vec<(f64, f64)>) -> (Box<[f64]>, Box<[f64]>) {
    let (knots, dfs): (Vec<f64>, Vec<f64>) = curve.into_iter().unzip();
    (knots.into_boxed_slice(), dfs.into_boxed_slice())
}

macro_rules! create_interp {
    ($strategy:expr, $curve:expr) => {{
        let (knots, dfs) = split($curve);
        Interpolator::new($strategy, knots, dfs, ExtrapolationPolicy::Flat)
            .expect("valid positive, increasing interpolation fixture")
    }};
}

macro_rules! bench_strategy {
    ($c:expr, $strategy:expr, $name:expr) => {{
        $c.bench_function(&format!("interp_{}_single", $name), |b| {
            let interp = create_interp!($strategy, flat_discount_knots(0.04, 20));
            assert!(interp.interp(2.5).expect("valid query").is_finite());
            b.iter(|| black_box(black_box(&interp).interp(black_box(2.5))));
        });

        let mut group = $c.benchmark_group(format!("interp_{}_batch", $name));
        for count in KNOT_COUNTS {
            let id = BenchmarkId::new("100_queries", format!("{count}_knots"));
            group.bench_function(id, |b| {
                let interp = create_interp!($strategy, rising_discount_knots(count));
                let times = query_times();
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
        }
        group.finish();
    }};
}

fn bench_scalar_and_batch(c: &mut Criterion) {
    bench_strategy!(c, InterpStyle::Linear, "linear");
    bench_strategy!(c, InterpStyle::LogLinear, "log_linear");
    bench_strategy!(c, InterpStyle::CubicHermite, "cubic_hermite");
    bench_strategy!(c, InterpStyle::MonotoneConvex, "monotone_convex");
}

macro_rules! bench_comparison {
    ($group:expr, $strategy:expr, $name:expr) => {{
        $group.bench_function($name, |b| {
            let interp = create_interp!($strategy, flat_discount_knots(0.04, 50));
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
    bench_comparison!(&mut group, InterpStyle::Linear, "linear");
    bench_comparison!(&mut group, InterpStyle::LogLinear, "log_linear");
    bench_comparison!(&mut group, InterpStyle::CubicHermite, "CubicHermite");
    bench_comparison!(&mut group, InterpStyle::MonotoneConvex, "MonotoneConvex");
    bench_comparison!(
        &mut group,
        InterpStyle::PiecewiseQuadraticForward,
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
            let (knots, dfs) = split(flat_discount_knots(0.04, 10));
            let interp = Interpolator::new(InterpStyle::Linear, knots, dfs, policy)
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
