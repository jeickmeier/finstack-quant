//! Checked benchmarks for numerical quadrature routines.
//!
//! Covers Gauss-Hermite construction and integration (orders 7, 15, 20 — the
//! crate supports orders `{5, 7, 10, 15, 20}` with `MAX_HERMITE_ORDER = 20`),
//! Gauss-Legendre grid generation, composite integration, and adaptive
//! integration (orders 8 and 16 — the crate supports orders `{2, 4, 8, 16}`),
//! and scalar/pair adaptive Simpson quadrature on smooth Runge and asymmetric
//! damped oscillatory integrands.
//!
//! Fixture construction, analytic reference checks, and callback evaluation-count
//! verification (confirming genuine adaptive refinement) run inside each
//! selected Criterion case closure before timing.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::integration::{
    GaussHermiteQuadrature, adaptive_simpson, adaptive_simpson_pair, gauss_legendre_grid,
    gauss_legendre_integrate_adaptive, gauss_legendre_integrate_composite,
};

use std::hint::black_box;

const MAX_DEPTH: usize = 20;
const MAX_EVALS: usize = 50_000;

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(actual.is_finite(), "{label}: non-finite actual={actual}");
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: actual={actual} differs from expected={expected} (tol={tol})"
    );
}

// NumPy Hermite / Legendre nodes and weights on the declared panels.
fn quadrature_table(label: &str) -> Vec<(f64, f64)> {
    let mut tables: std::collections::BTreeMap<String, Vec<(f64, f64)>> =
        serde_json::from_str(include_str!("data/quadrature.json")).expect("grid tables");
    tables.remove(label).expect("quadrature grid")
}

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
                let table = quadrature_table(&format!("hermite_{order}"));
                assert_eq!(table.len(), order);
                for (i, (point, weight)) in table.into_iter().enumerate() {
                    assert_close(quad.get_points()[i], point, 1e-13, "GH point");
                    assert_close(quad.get_weights()[i], weight, 1e-14, "GH weight");
                }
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
                let expected = 1.0317434074991028;
                let actual = quad
                    .integrate(|z| Ok((sigma * z).exp()))
                    .expect("GH integrate");
                assert_close(actual, expected, 1e-13, "GH MGF exact");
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
            let table = quadrature_table(label);
            assert_eq!(table.len(), grid.len());
            for (i, &(x, w)) in grid.iter().enumerate() {
                assert!(x > a && x < b_end && w > 0.0);
                if i > 0 {
                    assert!(x > grid[i - 1].0);
                }
                assert_close(x, table[i].0, 1e-14, label);
                assert_close(w, table[i].1, 1e-15, label);
            }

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
            let expected = 0.5493603067780064;
            let actual = gauss_legendre_integrate_composite(
                |x| Ok(1.0 / (1.0 + 25.0 * x * x)),
                a,
                b_end,
                order,
                panels,
            )
            .expect("GL composite");
            let tol = if order == 8 { 1e-8 } else { 1e-12 };
            assert_close(actual, expected, tol, label);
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
            let expected = 0.5493603067780064;
            let mut evals = 0usize;
            let actual = gauss_legendre_integrate_adaptive(
                |x| {
                    evals += 1;
                    Ok(1.0 / (1.0 + 25.0 * x * x))
                },
                a,
                b_end,
                order,
                tol,
                MAX_DEPTH,
                MAX_EVALS,
            )
            .expect("GL adaptive smooth");
            assert_close(actual, expected, tol, "GL adaptive smooth");
            assert!(
                evals > 3 * order,
                "order {order} smooth: expected genuine adaptive refinement (evals={evals})"
            );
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
            let expected = -0.010486589959868387;
            let mut evals = 0usize;
            let actual = gauss_legendre_integrate_adaptive(
                |x| {
                    evals += 1;
                    Ok((-0.15 * x).exp() * (12.0 * x).cos())
                },
                a,
                b_end,
                order,
                tol,
                MAX_DEPTH,
                MAX_EVALS,
            )
            .expect("GL adaptive oscillatory");
            assert_close(actual, expected, tol, "GL adaptive oscillatory");
            assert!(
                evals > 3 * order && evals >= 50,
                "order {order} oscillatory: expected genuine adaptive refinement (evals={evals})"
            );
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
        let expected = 0.5493603067780064;
        let mut evals = 0usize;
        let actual = adaptive_simpson(
            |x| {
                evals += 1;
                Ok(1.0 / (1.0 + 25.0 * x * x))
            },
            a,
            b_end,
            tol,
            MAX_DEPTH,
            MAX_EVALS,
        )
        .expect("adaptive_simpson smooth");
        assert_close(actual, expected, tol, "adaptive_simpson smooth");
        assert!(evals > 25, "expected adaptive refinement, evals={evals}");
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
        let expected = -0.010486589959868387;
        let mut evals = 0usize;
        let actual = adaptive_simpson(
            |x| {
                evals += 1;
                Ok((-0.15 * x).exp() * (12.0 * x).cos())
            },
            a,
            b_end,
            tol,
            MAX_DEPTH,
            MAX_EVALS,
        )
        .expect("adaptive_simpson oscillatory");
        assert_close(actual, expected, tol, "adaptive_simpson oscillatory");
        assert!(evals > 100, "expected adaptive refinement, evals={evals}");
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
        let expected_0 = 0.3008456326038146;
        let expected_1 = 0.8862073482595212;
        let mut evals = 0usize;
        let (v0, v1) = adaptive_simpson_pair(
            |x| {
                evals += 1;
                Ok((1.0 / (1.0 + 25.0 * x * x), (-x * x).exp()))
            },
            a,
            b_end,
            tol,
            MAX_DEPTH,
            MAX_EVALS,
        )
        .expect("adaptive_simpson_pair smooth");
        assert_close(v0, expected_0, tol[0], "pair smooth [0]");
        assert_close(v1, expected_1, tol[1], "pair smooth [1]");
        assert!(evals > 25, "expected adaptive refinement, evals={evals}");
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
        let (expected_cos, expected_sin) = (-0.010486589959868387, 0.12095508540320694);
        let mut evals = 0usize;
        let (v_cos, v_sin) = adaptive_simpson_pair(
            |x| {
                evals += 1;
                let e = (-0.15 * x).exp();
                let (s, c) = (12.0 * x).sin_cos();
                Ok((e * c, e * s))
            },
            a,
            b_end,
            tol,
            MAX_DEPTH,
            MAX_EVALS,
        )
        .expect("adaptive_simpson_pair oscillatory");
        assert_close(v_cos, expected_cos, tol[0], "pair osc cos");
        assert_close(v_sin, expected_sin, tol[1], "pair osc sin");
        assert!(evals > 100, "expected adaptive refinement, evals={evals}");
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
