//! Checked interpolation queries; construction is excluded from timing.
//!
//! Batches include collecting and dropping a fresh result vector. The flat
//! continuously compounded 4% pillars permit independent scalar references.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
use std::hint::black_box;

#[derive(Clone, Copy)]
enum Reference {
    Linear,
    FlatForward,
    Hermite,
}

fn create_test_curve(num_points: usize) -> (Box<[f64]>, Box<[f64]>) {
    let pillars: Vec<(f64, f64)> =
        serde_json::from_str(include_str!("data/discount_inputs.json")).unwrap();
    let (knots, dfs): (Vec<f64>, Vec<f64>) = pillars[..num_points].iter().copied().unzip();
    (knots.into_boxed_slice(), dfs.into_boxed_slice())
}

macro_rules! create_interp {
    ($strategy:expr, $num_points:expr) => {{
        let (knots, dfs) = create_test_curve($num_points);
        Interpolator::new($strategy, knots, dfs, ExtrapolationPolicy::Flat)
            .expect("valid positive, increasing interpolation fixture")
    }};
}

fn assert_close(actual: f64, expected: f64) {
    assert!(actual.is_finite(), "non-finite interpolation result");
    assert!(
        (actual - expected).abs() <= 2e-13 * expected.abs().max(1.0),
        "interpolation result {actual} differs from scalar reference {expected}"
    );
}

// Independent linear, exponential and cubic Bernstein evaluations on each query grid.
macro_rules! check_queries {
    ($interp:expr,$times:expr,$source:literal,$reference:expr) => {{
        let rows: Vec<[f64; 3]> = serde_json::from_str(include_str!($source)).unwrap();
        assert_eq!(rows.len(), $times.len());
        for (&time, reference) in $times.iter().zip(rows) {
            assert_close(
                $interp.interp(time).expect("valid query"),
                reference[$reference as usize],
            );
        }
    }};
}

macro_rules! bench_strategy {
    ($c:expr, $strategy:expr, $name:expr, $reference:expr) => {{
        $c.bench_function(&format!("interp_{}_single", $name), |b| {
            let interp = create_interp!($strategy, 20);
            assert_close(interp.interp(2.5).expect("single"), 0.904_837_418_035_959_5);
            b.iter(|| black_box(black_box(&interp).interp(black_box(2.5))));
        });

        let mut group = $c.benchmark_group(format!("interp_{}_batch", $name));
        let size = 100;
        group.bench_with_input(BenchmarkId::from_parameter(size), &size, |b, &size| {
            let interp = create_interp!($strategy, 20);
            let times: Vec<f64> = (0..size).map(|i| i as f64 * 0.1).collect();
            check_queries!(interp, times, "data/interp20.json", $reference);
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
    bench_strategy!(c, InterpStyle::Linear, "linear", Reference::Linear);
    bench_strategy!(
        c,
        InterpStyle::LogLinear,
        "log_linear",
        Reference::FlatForward
    );
    bench_strategy!(
        c,
        InterpStyle::CubicHermite,
        "cubic_hermite",
        Reference::Hermite
    );
    bench_strategy!(
        c,
        InterpStyle::MonotoneConvex,
        "monotone_convex",
        Reference::FlatForward
    );
}

macro_rules! bench_comparison {
    ($group:expr, $strategy:expr, $name:expr, $reference:expr) => {{
        $group.bench_function($name, |b| {
            let interp = create_interp!($strategy, 50);
            let times: Vec<f64> = (0..100).map(|i| i as f64 * 0.05).collect();
            check_queries!(interp, times, "data/interp50.json", $reference);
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
    bench_comparison!(&mut group, InterpStyle::Linear, "linear", Reference::Linear);
    bench_comparison!(
        &mut group,
        InterpStyle::LogLinear,
        "log_linear",
        Reference::FlatForward
    );
    bench_comparison!(
        &mut group,
        InterpStyle::CubicHermite,
        "CubicHermite",
        Reference::Hermite
    );
    bench_comparison!(
        &mut group,
        InterpStyle::MonotoneConvex,
        "MonotoneConvex",
        Reference::FlatForward
    );
    bench_comparison!(
        &mut group,
        InterpStyle::PiecewiseQuadraticForward,
        "PiecewiseQuadraticForward",
        Reference::FlatForward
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
            let expected = match name {
                "interp_extrap_flat_zero_left" => 1.0,
                "interp_extrap_flat_zero_right" => 0.835270211411272,
                "interp_extrap_flat_fwd_left" => 1.0396026533864895,
                "interp_extrap_flat_fwd_right" => -2.387583101582143,
                _ => unreachable!(),
            };
            let interp = Interpolator::new(InterpStyle::Linear, knots, dfs, policy)
                .expect("valid extrapolation fixture");
            assert_close(interp.interp(time).expect("valid query"), expected);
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
