//! Dense binomial probability mass evaluation with reusable output.
//!
//! Fixture construction and independent numerical preflight assertions run inside
//! each selected Criterion case closure before timing. The output buffer is
//! preallocated before timing and reused across iterations so timing isolates
//! the PMF kernel.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use std::hint::black_box;

// Full PMFs from the binomial coefficients and 100-digit Decimal powers.
// Keep the relative tail bound even for cells as small as 1e-300.
#[derive(serde::Deserialize)]
struct Case {
    trials: usize,
    probability: f64,
    mode: usize,
    mass: Vec<f64>,
}
fn check_binomial_pmf(pmf: &[f64], case: &Case) {
    assert_eq!(pmf.len(), case.trials + 1);
    assert_eq!(pmf.len(), case.mass.len());
    for (k, (&actual, &expected)) in pmf.iter().zip(&case.mass).enumerate() {
        assert!((0.0..=1.0).contains(&actual));
        assert!(
            (actual - expected).abs() <= 1e-12 * expected.max(1e-300),
            "PMF cell {k} was {actual}, expected {expected}"
        );
    }
    assert!(pmf[case.mode] > 0.0);
    assert!(pmf.iter().all(|&v| v <= pmf[case.mode] + 1e-15));
    if case.probability == 0.5 {
        for (&left, &right) in pmf.iter().zip(pmf.iter().rev()) {
            assert!((left - right).abs() <= 1e-14);
        }
    }
}

fn bench_binomial(c: &mut Criterion) {
    let mut group = c.benchmark_group("binomial_pmf");
    let cases: [Case; 5] =
        serde_json::from_str(include_str!("data/binomial.json")).expect("binomial probabilities");
    for case in cases {
        let (n, p) = (case.trials, case.probability);
        let id = format!("n{n}_p{p}");
        group.bench_with_input(BenchmarkId::new("ordinary", &id), &(n, p), |b, &(n, p)| {
            let mut pmf = Vec::new();
            binomial_pmf_all_into(&mut pmf, n, p).expect("binomial PMF preflight");
            check_binomial_pmf(&pmf, &case);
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
