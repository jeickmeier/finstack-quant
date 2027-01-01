//! Benchmarks for numerical quadrature routines.
//!
//! Covers Gauss-Hermite construction and integration (orders 7, 15, 20 — the
//! crate supports orders `{5, 7, 10, 15, 20}` with `MAX_HERMITE_ORDER = 20`),
//! Gauss-Legendre grid generation, composite integration, and adaptive
//! integration (orders 8 and 16 — the crate supports orders `{2, 4, 8, 16}`),
//! and scalar/pair adaptive Simpson quadrature on smooth Runge and asymmetric
//! damped oscillatory integrands. The adaptive cases use tolerances that force
//! panel refinement.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::integration::{
    GaussHermiteQuadrature, adaptive_simpson, adaptive_simpson_pair, gauss_legendre_grid,
    gauss_legendre_integrate_adaptive, gauss_legendre_integrate_composite,
};

use std::hint::black_box;

const MAX_DEPTH: usize = 20;
const MAX_EVALS: usize = 50_000;

fn bench_gauss_hermite_new(c: &mut Criterion) {
    let mut group = c.benchmark_group("gauss_hermite_new");

    for order in [7usize, 15, 20] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("order_{order}")),
            &order,
            |b, &order| {
                let quad = GaussHermiteQuadrature::new(order).expect("supported GH order");
                assert_eq!(quad.get_points().len(), order);
                assert_eq!(quad.get_weights().len(), order);
                b.iter(|| {
                    black_box(
                        GaussHermiteQuadrature::new(black_box(order)).expect("supported GH order"),
                    )
                });
            },
        );
    }

    group.finish();
}

fn bench_gauss_hermite_integrate(c: &mut Criterion) {
    let mut group = c.benchmark_group("gauss_hermite_integrate");

    for order in [7usize, 15, 20] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("order_{order}")),
            &order,
            |b, &order| {
                let quad = GaussHermiteQuadrature::new(order).expect("supported GH order");
                let sigma = 0.25_f64;
                b.iter(|| {
                    black_box(
                        black_box(&quad)
                            .integrate(|z| Ok((black_box(sigma) * z).exp()))
                            .expect("GH integrate"),
                    )
                });
            },
        );
    }

    group.finish();
}

fn bench_gauss_legendre_grid(c: &mut Criterion) {
    let mut group = c.benchmark_group("gauss_legendre_grid");

    for (label, order, panels) in [
        ("order_8_p1", 8usize, 1usize),
        ("order_8_p8", 8, 8),
        ("order_16_p1", 16, 1),
        ("order_16_p8", 16, 8),
    ] {
        group.bench_function(label, |b| {
            let a = 0.0_f64;
            let b_end = 4.0_f64;
            let grid = gauss_legendre_grid(a, b_end, order, panels).expect("GL grid");
            assert_eq!(grid.len(), order * panels);
            drop(grid);
            b.iter(|| {
                black_box(
                    gauss_legendre_grid(
                        black_box(a),
                        black_box(b_end),
                        black_box(order),
                        black_box(panels),
                    )
                    .expect("GL grid"),
                )
            });
        });
    }

    group.finish();
}

fn bench_gauss_legendre_composite(c: &mut Criterion) {
    let mut group = c.benchmark_group("gauss_legendre_composite");

    for (label, order, panels) in [("order_8_p8", 8usize, 8usize), ("order_16_p8", 16, 8)] {
        group.bench_function(label, |b| {
            let a = -1.0_f64;
            let b_end = 1.0_f64;
            b.iter(|| {
                black_box(
                    gauss_legendre_integrate_composite(
                        |x| Ok(1.0 / (1.0 + 25.0 * x * x)),
                        black_box(a),
                        black_box(b_end),
                        black_box(order),
                        black_box(panels),
                    )
                    .expect("GL composite"),
                )
            });
        });
    }

    group.finish();
}

fn bench_gauss_legendre_adaptive(c: &mut Criterion) {
    let mut group = c.benchmark_group("gauss_legendre_adaptive");

    for order in [8usize, 16] {
        group.bench_function(format!("order_{order}_smooth"), |b| {
            let a = -1.0_f64;
            let b_end = 1.0_f64;
            let tol = 1e-10;
            b.iter(|| {
                black_box(
                    gauss_legendre_integrate_adaptive(
                        |x| Ok(1.0 / (1.0 + 25.0 * x * x)),
                        black_box(a),
                        black_box(b_end),
                        black_box(order),
                        black_box(tol),
                        MAX_DEPTH,
                        MAX_EVALS,
                    )
                    .expect("GL adaptive smooth"),
                )
            });
        });

        group.bench_function(format!("order_{order}_oscillatory"), |b| {
            let a = 0.0_f64;
            let b_end = 5.0_f64;
            let tol = 1e-8;
            b.iter(|| {
                black_box(
                    gauss_legendre_integrate_adaptive(
                        |x| Ok((-0.15 * x).exp() * (12.0 * x).cos()),
                        black_box(a),
                        black_box(b_end),
                        black_box(order),
                        black_box(tol),
                        MAX_DEPTH,
                        MAX_EVALS,
                    )
                    .expect("GL adaptive oscillatory"),
                )
            });
        });
    }

    group.finish();
}

fn bench_adaptive_simpson(c: &mut Criterion) {
    let mut group = c.benchmark_group("adaptive_simpson");

    group.bench_function("smooth", |b| {
        let a = -1.0_f64;
        let b_end = 1.0_f64;
        let tol = 1e-10;
        b.iter(|| {
            black_box(
                adaptive_simpson(
                    |x| Ok(1.0 / (1.0 + 25.0 * x * x)),
                    black_box(a),
                    black_box(b_end),
                    black_box(tol),
                    MAX_DEPTH,
                    MAX_EVALS,
                )
                .expect("adaptive_simpson smooth"),
            )
        });
    });

    group.bench_function("oscillatory", |b| {
        let a = 0.0_f64;
        let b_end = 5.0_f64;
        let tol = 1e-8;
        b.iter(|| {
            black_box(
                adaptive_simpson(
                    |x| Ok((-0.15 * x).exp() * (12.0 * x).cos()),
                    black_box(a),
                    black_box(b_end),
                    black_box(tol),
                    MAX_DEPTH,
                    MAX_EVALS,
                )
                .expect("adaptive_simpson oscillatory"),
            )
        });
    });

    group.finish();
}

fn bench_adaptive_simpson_pair(c: &mut Criterion) {
    let mut group = c.benchmark_group("adaptive_simpson_pair");

    group.bench_function("smooth", |b| {
        let a = 0.0_f64;
        let b_end = 3.0_f64;
        let tol = [1e-10, 1e-10];
        b.iter(|| {
            black_box(
                adaptive_simpson_pair(
                    |x| Ok((1.0 / (1.0 + 25.0 * x * x), (-x * x).exp())),
                    black_box(a),
                    black_box(b_end),
                    black_box(tol),
                    MAX_DEPTH,
                    MAX_EVALS,
                )
                .expect("adaptive_simpson_pair smooth"),
            )
        });
    });

    group.bench_function("oscillatory", |b| {
        let a = 0.0_f64;
        let b_end = 5.0_f64;
        let tol = [1e-8, 1e-8];
        b.iter(|| {
            black_box(
                adaptive_simpson_pair(
                    |x| {
                        let e = (-0.15 * x).exp();
                        let (s, c) = (12.0 * x).sin_cos();
                        Ok((e * c, e * s))
                    },
                    black_box(a),
                    black_box(b_end),
                    black_box(tol),
                    MAX_DEPTH,
                    MAX_EVALS,
                )
                .expect("adaptive_simpson_pair oscillatory"),
            )
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_gauss_hermite_new,
    bench_gauss_hermite_integrate,
    bench_gauss_legendre_grid,
    bench_gauss_legendre_composite,
    bench_gauss_legendre_adaptive,
    bench_adaptive_simpson,
    bench_adaptive_simpson_pair,
);
criterion_main!(benches);
