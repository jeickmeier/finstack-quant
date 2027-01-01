//! Root-finding and system-solver workloads.
//!
//! Each selected case builds its input in its own closure, outside the timed
//! loop. Timings include the complete solve and its output.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::cashflow::{irr, xirr};
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::solver_multi::{LevenbergMarquardtSolver, LmSolution};
use std::hint::black_box;
use time::Month;

const LM_TOLERANCE: f64 = 1e-10;

struct DenseSystem {
    n_params: usize,
    n_residuals: usize,
    coeffs: Vec<f64>,
    targets: Vec<f64>,
    nonlinear: bool,
}

impl DenseSystem {
    fn full_rank(n_params: usize, n_residuals: usize) -> Self {
        assert!(n_residuals >= n_params);
        let mut coeffs = Vec::with_capacity(n_params * n_residuals);
        for i in 0..n_residuals {
            for j in 0..n_params {
                let dense = 0.1 / n_params as f64 * (((i + 1) * (j + 1)) as f64 * 0.314159).sin();
                coeffs.push(if i % n_params == j {
                    1.0 + dense
                } else {
                    dense
                });
            }
        }
        // The leading square block is strictly diagonally dominant, so the
        // Jacobian has full column rank near the known positive solution.
        for i in 0..n_params {
            let row = &coeffs[i * n_params..(i + 1) * n_params];
            let off_diagonal: f64 = row
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, value)| value.abs())
                .sum();
            assert!(row[i].abs() > off_diagonal);
        }
        let solution: Vec<f64> = (0..n_params).map(|j| 0.02 + 0.001 * j as f64).collect();
        let mut system = Self {
            n_params,
            n_residuals,
            coeffs,
            targets: vec![0.0; n_residuals],
            nonlinear: true,
        };
        // With zero targets the residuals at the solution are the targets.
        let mut targets = vec![0.0; n_residuals];
        system.residuals(&solution, &mut targets);
        system.targets = targets;
        system
    }

    fn rank_one(n_params: usize, n_residuals: usize) -> Self {
        let mut coeffs = Vec::with_capacity(n_params * n_residuals);
        for i in 0..n_residuals {
            for j in 0..n_params {
                coeffs.push(
                    ((i as f64 + 1.0) * 0.314159).sin() * ((j as f64 + 1.0) * 0.271828).cos(),
                );
            }
        }
        Self {
            n_params,
            n_residuals,
            coeffs,
            targets: (0..n_residuals).map(|i| (i as f64 + 1.0) * 1e-3).collect(),
            nonlinear: false,
        }
    }

    fn residuals(&self, params: &[f64], resid: &mut [f64]) {
        assert_eq!(params.len(), self.n_params);
        assert_eq!(resid.len(), self.n_residuals);
        for (i, out) in resid.iter_mut().enumerate() {
            let row = &self.coeffs[i * self.n_params..(i + 1) * self.n_params];
            *out = -self.targets[i]
                + row
                    .iter()
                    .zip(params)
                    .map(|(a, p)| {
                        let transformed = if self.nonlinear { p + 0.25 * p * p } else { *p };
                        a * transformed
                    })
                    .sum::<f64>();
        }
    }

    fn jacobian(&self, params: &[f64], jac: &mut [f64]) {
        assert_eq!(params.len(), self.n_params);
        assert_eq!(jac.len(), self.n_residuals * self.n_params);
        for i in 0..self.n_residuals {
            let coeff_row = &self.coeffs[i * self.n_params..(i + 1) * self.n_params];
            let jac_row = &mut jac[i * self.n_params..(i + 1) * self.n_params];
            for j in 0..self.n_params {
                let deriv = if self.nonlinear {
                    1.0 + 0.5 * params[j]
                } else {
                    1.0
                };
                jac_row[j] = coeff_row[j] * deriv;
            }
        }
    }
}

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid fixture date")
}

fn xirr_flows(complex: bool) -> Vec<(Date, f64)> {
    if complex {
        vec![
            (date(2023, Month::January, 15), -50_000.0),
            (date(2023, Month::March, 31), -30_000.0),
            (date(2023, Month::June, 15), 10_000.0),
            (date(2023, Month::September, 30), 15_000.0),
            (date(2023, Month::December, 31), 20_000.0),
            (date(2024, Month::June, 15), 45_000.0),
        ]
    } else {
        vec![
            (date(2024, Month::January, 1), -100_000.0),
            (date(2025, Month::January, 1), 110_000.0),
        ]
    }
}

fn check_root(root: f64) {
    assert!(root.is_finite() && root > -1.0);
}

fn check_lm(system: &DenseSystem, solution: &LmSolution) {
    assert_eq!(solution.params.len(), system.n_params);
    assert!(solution.params.iter().all(|value| value.is_finite()));
    assert!(solution.stats.final_residual_norm.is_finite());
    assert!(solution.stats.last_step_norm.is_some_and(f64::is_finite));
}

fn large_xirr_flows(n: usize) -> Vec<(Date, f64)> {
    let start = date(2025, Month::January, 1);
    let step_days = if n <= 60 { 91i64 } else { 30i64 };
    let coupon = if n <= 60 { 2_000.0 } else { 700.0 };
    let mut flows = Vec::with_capacity(n);
    flows.push((start, -100_000.0));
    for i in 1..n {
        let amt = if i + 1 == n {
            100_000.0 + coupon
        } else {
            coupon
        };
        flows.push((start + time::Duration::days(i as i64 * step_days), amt));
    }
    flows
}

fn permute_flows(sorted: &[(Date, f64)]) -> Vec<(Date, f64)> {
    let n = sorted.len();
    // Stride 37 is coprime to both 60 and 120, yielding a deterministic bijection.
    let permuted: Vec<(Date, f64)> = (0..n).map(|i| sorted[(i * 37 + 13) % n]).collect();
    assert!(!permuted.windows(2).all(|w| w[0].0 <= w[1].0));
    permuted
}

fn benchmark_xirr_performance(c: &mut Criterion) {
    let mut group = c.benchmark_group("xirr");
    for (label, flow_label, complex) in [("simple", "2_flows", false), ("complex", "6_flows", true)]
    {
        group.bench_function(BenchmarkId::new(label, flow_label), |b| {
            let flows = xirr_flows(complex);
            assert_eq!(flows.len(), if complex { 6 } else { 2 });
            check_root(xirr(&flows).expect("XIRR setup converges"));
            b.iter(|| {
                let root = xirr(black_box(&flows)).expect("XIRR converges");
                assert!(root.is_finite());
                black_box(root)
            });
        });
    }

    for n in [60usize, 120] {
        let flow_label = format!("{n}_flows");
        group.bench_function(BenchmarkId::new("sorted", &flow_label), |b| {
            let flows = large_xirr_flows(n);
            check_root(xirr(&flows).expect("large sorted XIRR setup"));
            b.iter(|| {
                let root = xirr(black_box(&flows)).expect("XIRR converges");
                black_box(root)
            });
        });

        group.bench_function(BenchmarkId::new("unsorted", &flow_label), |b| {
            let unsorted = permute_flows(&large_xirr_flows(n));
            check_root(xirr(&unsorted).expect("large unsorted XIRR setup"));
            b.iter(|| {
                let root = xirr(black_box(&unsorted)).expect("XIRR converges");
                black_box(root)
            });
        });
    }

    group.finish();
}

fn benchmark_brent(c: &mut Criterion) {
    let mut group = c.benchmark_group("solver_comparison");
    group.bench_function("brent", |b| {
        let f = |x: f64| x * x - 2.0;
        let solver = BrentSolver::new(1e-12, 100).expect("valid Brent solver");
        check_root(
            solver
                .solve(|x| Ok(f(x)), 1.0, -1e6, 1e6, 0.01, 20)
                .expect("Brent setup converges"),
        );
        b.iter(|| {
            let root = solver
                .solve(|x| Ok(f(x)), black_box(1.0), -1e6, 1e6, 0.01, 20)
                .expect("Brent converges");
            assert!(root.is_finite());
            black_box(root)
        });
    });

    group.bench_function("brent_in_bracket", |b| {
        let f = |x: f64| x * x - 2.0;
        let solver = BrentSolver::new(1e-12, 100).expect("valid Brent solver");
        check_root(
            solver
                .solve_in_bracket(|x| Ok(f(x)), 0.0, 2.0)
                .expect("Brent bracket setup converges"),
        );
        b.iter(|| {
            let root = solver
                .solve_in_bracket(|x| Ok(f(x)), black_box(0.0), black_box(2.0))
                .expect("Brent in bracket converges");
            black_box(root)
        });
    });

    group.finish();
}

fn benchmark_irr_periodic(c: &mut Criterion) {
    let mut group = c.benchmark_group("irr_periodic");
    for (label, flow_label, complex) in [
        ("simple", "2_periods", false),
        ("complex", "5_periods", true),
    ] {
        group.bench_function(BenchmarkId::new(label, flow_label), |b| {
            let amounts = if complex {
                vec![-1000.0, 300.0, 300.0, 300.0, 300.0]
            } else {
                vec![-100.0, 110.0]
            };
            assert_eq!(amounts.len(), if complex { 5 } else { 2 });
            check_root(irr(&amounts).expect("IRR setup converges"));
            b.iter(|| {
                let root = irr(black_box(&amounts)).expect("IRR converges");
                assert!(root.is_finite());
                black_box(root)
            });
        });
    }
    group.finish();
}

fn benchmark_lm_global_sizes(c: &mut Criterion) {
    let mut group = c.benchmark_group("lm_global");
    group.bench_function(BenchmarkId::new("nonlinear_full_rank", "100x50"), |b| {
        let system = DenseSystem::full_rank(50, 100);
        let initial = vec![0.01; system.n_params];
        let solver =
            LevenbergMarquardtSolver::new(LM_TOLERANCE, 1e-12, 200).expect("valid LM solver");
        let solve = || {
            solver
                .solve_least_squares(
                    |p, r| {
                        system.residuals(p, r);
                        Ok(())
                    },
                    black_box(&initial),
                    system.n_residuals,
                )
                .expect("full-rank LM solve succeeds")
        };
        check_lm(&system, &solve());
        b.iter(|| {
            let solution = solve();
            black_box(solution)
        });
    });
    group.bench_function(
        BenchmarkId::new("termination", "rank_one_max1_100x50"),
        |b| {
            // Rank-one coefficients with one allowed trial, so the solve stops
            // at the iteration limit.
            let system = DenseSystem::rank_one(50, 100);
            let initial = vec![0.01; system.n_params];
            let solver =
                LevenbergMarquardtSolver::new(LM_TOLERANCE, 1e-12, 1).expect("valid LM solver");
            let solve = || {
                solver
                    .solve_least_squares(
                        |p, r| {
                            system.residuals(p, r);
                            Ok(())
                        },
                        black_box(&initial),
                        system.n_residuals,
                    )
                    .expect("rank-one LM solve returns diagnostics")
            };
            check_lm(&system, &solve());
            b.iter(|| {
                let solution = solve();
                assert!(solution.stats.final_residual_norm.is_finite());
                black_box(solution)
            });
        },
    );

    for (label, n_params, n_residuals) in [("10x4", 4usize, 10usize), ("20x15", 15, 20)] {
        group.bench_function(BenchmarkId::new("nonlinear_fd", label), |b| {
            let system = DenseSystem::full_rank(n_params, n_residuals);
            let initial = vec![0.01; system.n_params];
            let solver =
                LevenbergMarquardtSolver::new(LM_TOLERANCE, 1e-12, 200).expect("valid LM solver");
            let solve = || {
                solver
                    .solve_least_squares(
                        |p, r| {
                            system.residuals(p, r);
                            Ok(())
                        },
                        black_box(&initial),
                        system.n_residuals,
                    )
                    .expect("calibration-sized FD LM solve succeeds")
            };
            check_lm(&system, &solve());
            b.iter(|| {
                let solution = solve();
                black_box(solution)
            });
        });
    }

    for (label, n_params, n_residuals) in [
        ("10x4", 4usize, 10usize),
        ("20x15", 15, 20),
        ("100x50", 50, 100),
    ] {
        group.bench_function(BenchmarkId::new("nonlinear_analytic_jac", label), |b| {
            let system = DenseSystem::full_rank(n_params, n_residuals);
            let initial = vec![0.01; system.n_params];
            let solver =
                LevenbergMarquardtSolver::new(LM_TOLERANCE, 1e-12, 200).expect("valid LM solver");
            let solve = || {
                solver
                    .solve_least_squares_with_jacobian(
                        |p, r| {
                            system.residuals(p, r);
                            Ok(())
                        },
                        |p, j| {
                            system.jacobian(p, j);
                            Ok(())
                        },
                        black_box(&initial),
                        system.n_residuals,
                    )
                    .expect("analytic-Jacobian LM solve succeeds")
            };
            check_lm(&system, &solve());
            b.iter(|| {
                let solution = solve();
                black_box(solution)
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    benchmark_xirr_performance,
    benchmark_brent,
    benchmark_irr_periodic,
    benchmark_lm_global_sizes,
);
criterion_main!(benches);
