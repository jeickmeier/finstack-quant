//! Benchmarks for credit rating-migration Monte Carlo.
//!
//! `MigrationSimulator::simulated_transition_matrix` and `simulate` run one Gillespie path
//! per sample (millions in a VaR/CVA run), so this measures the per-path cost —
//! the path that shares the `RatingScale` via `Arc` instead of cloning it. Matrix
//! cases extract a generator from a one-year matrix and project it five years.
//!
//! Scales have 5 grouped, 10 letter and 22 notched ratings, with default last.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::credit::migration::{
    GeneratorMatrix, MigrationSimulator, RatingScale, project,
};
use std::hint::black_box;

/// Rating states of the grouped, letter and notched scales, default included.
const STATE_COUNTS: [usize; 3] = [5, 10, 22];
const HORIZON: f64 = 5.0;
const RECORDED_PATHS: usize = 1000;
const PATHS_PER_STATE: usize = 500;

fn rating_scale(n: usize) -> RatingScale {
    match n {
        5 => {
            let labels = ["A", "BBB", "BB", "B", "D"].map(str::to_owned);
            RatingScale::custom(labels.into(), None).expect("valid scale")
        }
        10 => RatingScale::standard(),
        22 => RatingScale::notched(),
        _ => unreachable!("no rating scale has {n} states"),
    }
}

/// Annual intensities of one-notch moves and of default, which rises from 2 bp for
/// the best rating to 30% for the worst.
fn build_generator(n: usize) -> GeneratorMatrix {
    let default = n - 1;
    let worst = n - 2;
    let mut data = vec![0.0; n * n];
    for from in 0..default {
        let weakness = from as f64 / worst as f64;
        let mut moves = vec![(default, 0.000_2 * 1_500_f64.powf(weakness))];
        if from > 0 {
            moves.push((from - 1, 0.10 - 0.05 * weakness));
        }
        if from < worst {
            moves.push((from + 1, 0.08 + 0.07 * weakness));
        }
        for (to, intensity) in moves {
            data[from * n + to] = intensity;
            data[from * n + from] -= intensity;
        }
    }
    GeneratorMatrix::new(rating_scale(n), &data).expect("valid generator")
}

/// Each case must cover every state of its scale before it is timed.
fn require_square(rows: &[Vec<f64>], n: usize) {
    assert_eq!(rows.len(), n);
    assert!(rows.iter().all(|row| row.len() == n));
}

fn benchmark_migration(c: &mut Criterion) {
    let mut group = c.benchmark_group("migration");

    for &n in &STATE_COUNTS {
        group.throughput(Throughput::Elements(RECORDED_PATHS as u64));
        group.bench_with_input(
            BenchmarkId::new("simulate_1000_paths_from_middle", n),
            &n,
            |b, &n| {
                let sim =
                    MigrationSimulator::new(build_generator(n), HORIZON).expect("valid simulator");
                // A middle rating moves both ways.
                let initial = (n - 1) / 2;
                let paths = sim
                    .simulate(initial, RECORDED_PATHS, 42)
                    .expect("valid simulation");
                assert_eq!(paths.len(), RECORDED_PATHS);
                for path in paths.iter() {
                    assert_eq!(path.horizon(), HORIZON);
                    assert_eq!(path.scale().labels(), sim.generator().scale().labels());
                    assert_eq!(path.scale().default_state(), Some(n - 1));
                }
                b.iter(|| {
                    black_box(
                        sim.simulate(black_box(initial), black_box(RECORDED_PATHS), black_box(42))
                            .expect("benchmark uses a valid initial state"),
                    )
                });
            },
        );

        // Each initial state receives PATHS_PER_STATE paths, including default.
        group.throughput(Throughput::Elements((n * PATHS_PER_STATE) as u64));
        group.bench_with_input(
            BenchmarkId::new("empirical_matrix_500_paths_per_state", n),
            &n,
            |b, &n| {
                let sim =
                    MigrationSimulator::new(build_generator(n), HORIZON).expect("valid simulator");
                let matrix = sim
                    .empirical_matrix(PATHS_PER_STATE, 7)
                    .expect("valid matrix");
                assert_eq!(matrix.n_states(), n);
                assert_eq!(matrix.horizon(), HORIZON);
                assert_eq!(matrix.scale().labels(), sim.generator().scale().labels());
                assert_eq!(matrix.scale().default_state(), Some(n - 1));
                require_square(&matrix.to_rows(), n);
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

fn benchmark_generator_and_projection(c: &mut Criterion) {
    let mut gen_group = c.benchmark_group("generator_from_transition");
    for &n in &STATE_COUNTS {
        gen_group.throughput(Throughput::Elements((n * n) as u64));
        gen_group.bench_with_input(BenchmarkId::new("one_notch_moves", n), &n, |b, &n| {
            let gen_true = build_generator(n);
            let p1 = project(&gen_true, 1.0).expect("valid 1y transition projection");
            let extracted = GeneratorMatrix::from_transition_matrix(&p1, Some(1e-6))
                .expect("valid generator extraction");
            assert_eq!(extracted.n_states(), n);
            require_square(&p1.to_rows(), n);
            require_square(&extracted.to_rows(), n);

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
    for &n in &STATE_COUNTS {
        proj_group.throughput(Throughput::Elements((n * n) as u64));
        proj_group.bench_with_input(BenchmarkId::new("one_notch_moves", n), &n, |b, &n| {
            let gen_mat = build_generator(n);

            let projected = project(&gen_mat, HORIZON).expect("valid 5y projection");
            assert_eq!(projected.n_states(), n);
            assert_eq!(projected.horizon(), HORIZON);
            require_square(&projected.to_rows(), n);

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
