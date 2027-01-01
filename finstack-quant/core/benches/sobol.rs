//! Benchmarks for Sobol quasi-random sequence generation.
//!
//! `fill_std_normals` is the innermost loop of every QMC
//! simulation. Scrambled and unscrambled fills are measured separately: the
//! prefix hash scramble is a fixed per-value hash whose cost can dominate
//! the raw sequence generation, and only a split measurement shows which of
//! the two is worth optimizing.
//!
//! Construction and allocation are excluded. The RNG advances across warmup and
//! measured calls; the timed boundary does not reset it or repeatedly measure
//! the first block.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::random::SobolRng;
use std::hint::black_box;

/// Points per call; the scalar count is `POINTS * dims`.
const POINTS: usize = 1024;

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
                    let mut out = vec![0.0; POINTS * dims];
                    SobolRng::new(dims, seed)
                        .expect("valid dimension")
                        .fill_std_normals(&mut out)
                        .expect("valid Sobol request");
                    assert!(out.iter().all(|value| value.is_finite()));
                    let mut rng = SobolRng::new(dims, seed).expect("valid dimension");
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
