//! Benchmarks for credit rating-migration Monte Carlo.
//!
//! `MigrationSimulator::simulated_transition_matrix` and `simulate` run one Gillespie path
//! per sample (millions in a VaR/CVA run), so this measures the per-path cost —
//! the path that shares the `RatingScale` via `Arc` instead of cloning it.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::credit::migration::{
    GeneratorMatrix, MigrationSimulator, RatingPaths, RatingScale, TransitionMatrix, project,
};
use std::hint::black_box;

const HORIZON: f64 = 5.0;
const RECORDED_PATHS: usize = 1000;
const PATHS_PER_STATE: usize = 500;

// Matrix-exponential series evaluated offline to 64 terms in NumPy.
// The empirical budgets are six binomial standard deviations plus six
// observations, tabulated separately for the 500- and 1,000-path samples.
#[derive(serde::Deserialize)]
struct Migration {
    generator: Vec<f64>,
    one: Vec<Vec<f64>>,
    five: Vec<Vec<f64>>,
    tolerance: Vec<Vec<f64>>,
    path_tolerance: Vec<f64>,
}

fn reference(n: usize) -> Migration {
    let mut cases: std::collections::BTreeMap<String, Migration> =
        serde_json::from_str(include_str!("support/migration.json")).expect("migration references");
    cases.remove(&n.to_string()).expect("credit scale")
}

fn build_generator(n: usize) -> GeneratorMatrix {
    let labels: Vec<String> = (0..n - 1)
        .map(|i| format!("R{i}"))
        .chain(std::iter::once("D".to_string()))
        .collect();
    let scale = RatingScale::custom(labels, Some("D")).expect("valid scale");

    let data = reference(n).generator;
    GeneratorMatrix::new(scale, &data).expect("valid generator")
}

fn check_probability(actual: f64, expected: f64, tolerance: f64) {
    assert!(actual.is_finite() && (0.0..=1.0).contains(&actual));
    assert!(
        (actual - expected).abs() <= tolerance,
        "migration probability {actual} differs from {expected} by more than {tolerance}"
    );
}

fn check_paths(paths: &RatingPaths, repeated: &RatingPaths, sim: &MigrationSimulator) {
    let n = sim.generator().n_states();
    assert_eq!(paths.len(), RECORDED_PATHS);
    assert_eq!(repeated.len(), paths.len());
    let targets = reference(n);
    let mut terminal_counts = vec![0usize; n];
    for (path, repeat) in paths.iter().zip(repeated.iter()) {
        assert_eq!(path.transitions(), repeat.transitions(), "seed must repeat");
        assert_eq!(path.horizon(), HORIZON);
        assert_eq!(repeat.horizon(), path.horizon());
        assert_eq!(path.scale().labels(), sim.generator().scale().labels());
        assert_eq!(repeat.scale().labels(), path.scale().labels());
        assert_eq!(path.scale().default_state(), Some(n - 1));
        let events = path.transitions();
        assert_eq!(events.first(), Some(&(0.0, 0)));
        assert_eq!(path.n_transitions(), events.len() - 1);
        for &(time, state) in events {
            assert!(time.is_finite() && (0.0..=HORIZON).contains(&time));
            assert!(state < n);
        }
        for pair in events.windows(2) {
            let (previous_time, previous_state) = pair[0];
            let (time, state) = pair[1];
            assert!(time > previous_time);
            assert!(previous_state < n - 1, "default must be absorbing");
            assert!(state == previous_state + 1 || state == n - 1);
        }
        let &(terminal_time, terminal_state) = events.last().expect("initial event");
        assert_eq!(path.state_at(HORIZON).unwrap(), terminal_state);
        assert_eq!(path.defaulted(), terminal_state == n - 1);
        assert_eq!(
            path.default_time(),
            (terminal_state == n - 1).then_some(terminal_time)
        );
        terminal_counts[terminal_state] += 1;
    }
    check_probability(
        paths.default_frequency().expect("designated default"),
        targets.five[0][n - 1],
        targets.path_tolerance[n - 1],
    );
    for (to, (&count, &target)) in terminal_counts
        .iter()
        .zip(targets.five[0].iter())
        .enumerate()
    {
        check_probability(
            count as f64 / RECORDED_PATHS as f64,
            target,
            targets.path_tolerance[to],
        );
    }
}

fn check_matrix(matrix: &TransitionMatrix, repeated: &TransitionMatrix, sim: &MigrationSimulator) {
    let n = sim.generator().n_states();
    assert_eq!(matrix.n_states(), n);
    assert_eq!(matrix.horizon(), HORIZON);
    assert_eq!(repeated.horizon(), matrix.horizon());
    assert_eq!(matrix.scale().labels(), sim.generator().scale().labels());
    assert_eq!(repeated.scale().labels(), matrix.scale().labels());
    assert_eq!(matrix.scale().default_state(), Some(n - 1));
    let targets = reference(n);
    let rows = matrix.to_rows();
    assert_eq!(rows, repeated.to_rows(), "seed must repeat");
    assert_eq!(rows.len(), n);
    for (from, row) in rows.iter().enumerate() {
        assert_eq!(row.len(), n);
        for (to, &actual) in row.iter().enumerate() {
            check_probability(actual, targets.five[from][to], targets.tolerance[from][to]);
            assert_eq!(
                matrix.probability_by_index(from, to).expect("valid state"),
                actual
            );
            if from == n - 1 {
                assert_eq!(actual, if to == from { 1.0 } else { 0.0 });
            } else if to < from {
                assert_eq!(actual, 0.0, "fixture cannot upgrade a rating");
            }
        }
    }
}

fn benchmark_migration(c: &mut Criterion) {
    let mut group = c.benchmark_group("migration");

    for &n in &[5usize, 10] {
        group.throughput(Throughput::Elements(RECORDED_PATHS as u64));
        group.bench_with_input(
            BenchmarkId::new("simulate_1000_physical_paths", n),
            &n,
            |b, &n| {
                let sim =
                    MigrationSimulator::new(build_generator(n), HORIZON).expect("valid simulator");
                {
                    let paths = sim
                        .simulate(0, RECORDED_PATHS, 42, 0, 1000000)
                        .expect("valid simulation");
                    let repeated = sim
                        .simulate(0, RECORDED_PATHS, 42, 0, 1000000)
                        .expect("valid simulation");
                    check_paths(&paths, &repeated, &sim);
                }
                b.iter(|| {
                    black_box(
                        sim.simulate(
                            black_box(0),
                            black_box(RECORDED_PATHS),
                            black_box(42),
                            0,
                            1000000,
                        )
                        .expect("benchmark uses a valid initial state"),
                    )
                });
            },
        );

        // Each initial state receives PATHS_PER_STATE paths, including default.
        let physical_paths = n * PATHS_PER_STATE;
        group.throughput(Throughput::Elements(physical_paths as u64));
        group.bench_with_input(
            BenchmarkId::new(
                format!(
                    "simulated_transition_matrix_500_per_state_{physical_paths}_physical_paths"
                ),
                n,
            ),
            &n,
            |b, &n| {
                let sim =
                    MigrationSimulator::new(build_generator(n), HORIZON).expect("valid simulator");
                {
                    let matrix = sim
                        .simulated_transition_matrix(PATHS_PER_STATE, 7, 0, 1000000)
                        .expect("valid matrix");
                    let repeated = sim
                        .simulated_transition_matrix(PATHS_PER_STATE, 7, 0, 1000000)
                        .expect("valid matrix");
                    check_matrix(&matrix, &repeated, &sim);
                }
                b.iter(|| {
                    black_box(
                        sim.simulated_transition_matrix(
                            black_box(PATHS_PER_STATE),
                            black_box(7),
                            0,
                            1000000,
                        )
                        .expect("benchmark uses a positive path count"),
                    )
                });
            },
        );
    }

    group.finish();
}

fn check_rows_bitwise_equal(first: &[Vec<f64>], second: &[Vec<f64>]) {
    assert_eq!(first.len(), second.len());
    for (r1, r2) in first.iter().zip(second) {
        assert_eq!(r1.len(), r2.len());
        assert!(
            r1.iter()
                .map(|v| v.to_bits())
                .eq(r2.iter().map(|v| v.to_bits())),
            "matrix extraction/projection must repeat bit-for-bit"
        );
    }
}

fn benchmark_generator_and_projection(c: &mut Criterion) {
    let mut gen_group = c.benchmark_group("generator_from_transition");
    for &n in &[5usize, 10] {
        gen_group.throughput(Throughput::Elements((n * n) as u64));
        gen_group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let gen_true = build_generator(n);
            let p1 = project(&gen_true, 1.0).expect("valid 1y transition projection");
            let p1_rows = p1.to_rows();
            let targets = reference(n);
            for (row, expected) in p1_rows.iter().zip(&targets.one) {
                assert_eq!(row.len(), n);
                for (actual, target) in row.iter().zip(expected) {
                    assert!((actual - target).abs() < 1e-11);
                }
            }

            let q1 = GeneratorMatrix::from_transition_matrix(
                &p1,
                finstack_quant_models::credit::migration::FitMode::DiagonalAdjustment,
                1e-6,
                1e-6,
            )
            .expect("valid generator extraction");
            let q2 = GeneratorMatrix::from_transition_matrix(
                &p1,
                finstack_quant_models::credit::migration::FitMode::DiagonalAdjustment,
                1e-6,
                1e-6,
            )
            .expect("valid generator repeat");
            assert_eq!(q1.n_states(), n);
            assert!(
                q1.fit().unwrap().residual.is_finite() && q1.fit().unwrap().residual < 1e-6,
                "generator round-trip error too large: {}",
                q1.fit().unwrap().residual
            );
            let q1_rows = q1.to_rows();
            let q2_rows = q2.to_rows();
            check_rows_bitwise_equal(&q1_rows, &q2_rows);

            for (i, row) in q1_rows.iter().enumerate() {
                assert_eq!(row.len(), n);
                for (j, &val) in row.iter().enumerate() {
                    assert!((val - targets.generator[i * n + j]).abs() < 1e-6);
                    if i == n - 1 {
                        assert_eq!(val, 0.0, "absorbing default row must be zero");
                    } else if i == j {
                        assert!(val <= 0.0, "diagonal must be non-positive");
                    } else {
                        assert!(val >= 0.0, "off-diagonal must be non-negative");
                    }
                }
            }
            let p_rt = project(&q1, 1.0).expect("valid round-trip projection");
            let p_rt_rows = p_rt.to_rows();
            let max_diff = p_rt_rows
                .iter()
                .zip(&p1_rows)
                .flat_map(|(r1, r2)| r1.iter().zip(r2).map(|(a, b)| (a - b).abs()))
                .fold(0.0_f64, f64::max);
            assert!(max_diff < 1e-6, "exp(Q*1) disagrees with P by {max_diff:e}");

            b.iter(|| {
                black_box(
                    GeneratorMatrix::from_transition_matrix(
                        black_box(&p1),
                        finstack_quant_models::credit::migration::FitMode::DiagonalAdjustment,
                        black_box(1e-6),
                        black_box(1e-6),
                    )
                    .expect("bench: generator extraction"),
                )
            });
        });
    }
    gen_group.finish();

    let mut proj_group = c.benchmark_group("projection_exp_qt");
    for &n in &[5usize, 10] {
        proj_group.throughput(Throughput::Elements((n * n) as u64));
        proj_group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let gen_mat = build_generator(n);

            let p1 = project(&gen_mat, HORIZON).expect("valid 5y projection");
            let p2 = project(&gen_mat, HORIZON).expect("valid 5y projection repeat");
            assert_eq!(p1.n_states(), n);
            assert_eq!(p1.horizon(), HORIZON);
            let rows1 = p1.to_rows();
            let rows2 = p2.to_rows();
            check_rows_bitwise_equal(&rows1, &rows2);

            let targets = reference(n);
            for (from, row) in rows1.iter().enumerate() {
                assert_eq!(row.len(), n);
                for (to, &actual) in row.iter().enumerate() {
                    let expected = targets.five[from][to];
                    assert!(
                        actual.is_finite() && (0.0..=1.0).contains(&actual),
                        "invalid probability at ({from}, {to}): {actual}"
                    );
                    assert!(
                        (actual - expected).abs() < 1e-11,
                        "exp(Q*T) mismatch at ({from}, {to}): {actual} vs {expected}"
                    );
                }
            }

            b.iter(|| {
                black_box(
                    project(black_box(&gen_mat), black_box(HORIZON))
                        .expect("bench: matrix exponential projection"),
                )
            });
        });
    }
    proj_group.finish();
}

criterion_group!(
    benches,
    benchmark_migration,
    benchmark_generator_and_projection
);
criterion_main!(benches);
