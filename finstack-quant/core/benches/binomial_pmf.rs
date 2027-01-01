//! Dense binomial probability mass evaluation with reusable output.
//!
//! The output buffer is allocated before timing and reused across iterations,
//! so timing isolates the PMF kernel.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use std::hint::black_box;

fn bench_binomial(c: &mut Criterion) {
    let mut group = c.benchmark_group("binomial_pmf");
    for (n, p) in [
        (25usize, 0.01_f64),
        (125, 0.2),
        (1000, 0.5),
        (125, 1e-8),
        (125, 0.99999999),
    ] {
        let id = format!("n{n}_p{p}");
        group.bench_with_input(BenchmarkId::new("ordinary", &id), &(n, p), |b, &(n, p)| {
            let mut pmf = Vec::new();
            binomial_pmf_all_into(&mut pmf, n, p).expect("binomial PMF setup");
            assert_eq!(pmf.len(), n + 1);
            b.iter(|| {
                binomial_pmf_all_into(&mut pmf, black_box(n), black_box(p)).expect("PMF");
                black_box(pmf.as_slice());
            });
        });
    }
    group.finish();
}
criterion_group!(benches, bench_binomial);
criterion_main!(benches);
