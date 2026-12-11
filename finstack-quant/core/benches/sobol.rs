//! Benchmarks for Sobol quasi-random sequence generation.
//!
//! `fill_std_normals` is the innermost loop of every QMC
//! simulation. Scrambled and unscrambled fills are measured separately: the
//! prefix hash scramble is a fixed per-value hash whose cost can dominate
//! the raw sequence generation, and only a split measurement shows which of
//! the two is worth optimizing.
//!
//! Construction, allocation and preflight are excluded. A fresh benchmark RNG
//! starts after preflight and advances across warmup and measured calls; the
//! timed boundary does not reset it or repeatedly measure the first block.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::random::SobolRng;
use std::hint::black_box;

/// Points per call; the scalar count is `POINTS * dims`.
const POINTS: usize = 1024;

/// Check one batched fill against point-by-point fills of a fresh generator.
fn check_fill(dims: usize, seed: Option<u64>) {
    let mut actual = vec![f64::NAN; POINTS * dims];
    SobolRng::new(dims, seed)
        .expect("valid preflight dimension")
        .fill_std_normals(&mut actual)
        .expect("valid Sobol request");

    let mut reference_rng = SobolRng::new(dims, seed).expect("valid reference dimension");
    let mut point = vec![f64::NAN; dims];
    for (index, actual_point) in actual.chunks_exact(dims).enumerate() {
        reference_rng
            .fill_std_normals(&mut point)
            .expect("valid Sobol request");
        for (&value, &expected) in actual_point.iter().zip(&point) {
            assert!(value.is_finite());
            assert_eq!(
                value.to_bits(),
                expected.to_bits(),
                "point {index}, dimension {dims}, seed {seed:?}"
            );
        }
    }
}

fn bench_fill_std_normals(c: &mut Criterion) {
    let mut group = c.benchmark_group("sobol_fill_std_normals");
    for &dims in &[1usize, 8, 32] {
        for seed in [None, Some(42)] {
            let label = if seed.is_none() {
                "unscrambled"
            } else {
                "scrambled"
            };
            group.bench_with_input(
                BenchmarkId::new(format!("{label}_{dims}d"), POINTS),
                &POINTS,
                |b, _| {
                    check_fill(dims, seed);
                    let mut rng = SobolRng::new(dims, seed).expect("valid dimension");
                    let mut out = vec![0.0; POINTS * dims];
                    b.iter(|| {
                        rng.fill_std_normals(&mut out).expect("valid Sobol request");
                        black_box(out.as_slice());
                    });
                },
            );
        }
    }
    group.finish();
}

criterion_group!(benches, bench_fill_std_normals);
criterion_main!(benches);
