//! Dense binomial probability mass evaluation with reusable output.
//!
//! Fixture construction and independent numerical preflight assertions run inside
//! each selected Criterion case closure before timing. The output buffer is
//! preallocated before timing and reused across iterations so timing isolates
//! the PMF kernel.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use std::hint::black_box;

fn check_binomial_pmf(pmf: &[f64], n: usize, p: f64) {
    assert_eq!(pmf.len(), n + 1);
    assert!(
        pmf.iter()
            .all(|&v| v.is_finite() && (0.0..=1.0).contains(&v)),
        "n={n}, p={p}: PMF entry out of [0, 1] or non-finite"
    );

    let total_mass: f64 = pmf.iter().sum();
    assert!(
        (total_mass - 1.0).abs() <= 1e-11,
        "n={n}, p={p}: total mass {total_mass} != 1.0"
    );

    let expected_mean = n as f64 * p;
    let actual_mean: f64 = pmf.iter().enumerate().map(|(k, &v)| k as f64 * v).sum();
    assert!(
        (actual_mean - expected_mean).abs() <= 1e-12 + 1e-10 * expected_mean,
        "n={n}, p={p}: mean {actual_mean} != {expected_mean}"
    );

    let q = 1.0 - p;
    let expected_var = n as f64 * p * q;
    let actual_var: f64 = pmf
        .iter()
        .enumerate()
        .map(|(k, &v)| {
            let d = k as f64 - expected_mean;
            d * d * v
        })
        .sum();
    assert!(
        (actual_var - expected_var).abs() <= 1e-12 + 1e-9 * expected_var,
        "n={n}, p={p}: var {actual_var} != {expected_var}"
    );

    if p <= 0.5 {
        let expected_p0 = (n as f64 * (-p).ln_1p()).exp();
        assert!(
            (pmf[0] - expected_p0).abs() <= 1e-12 * expected_p0.max(1e-300),
            "n={n}, p={p}: pmf[0]={} != {expected_p0}",
            pmf[0]
        );
    }
    if p >= 0.5 {
        let expected_pn = (n as f64 * p.ln()).exp();
        assert!(
            (pmf[n] - expected_pn).abs() <= 1e-12 * expected_pn.max(1e-300),
            "n={n}, p={p}: pmf[n]={} != {expected_pn}",
            pmf[n]
        );
    }
    if (p - 0.5).abs() == 0.0 {
        for k in 0..=n / 2 {
            assert!(
                (pmf[k] - pmf[n - k]).abs() <= 1e-14,
                "n={n}, p=0.5: symmetry mismatch at k={k}"
            );
        }
    }

    let mode = ((n + 1) as f64 * p).floor() as usize;
    assert!(pmf[mode] > 0.0, "n={n}, p={p}: non-positive mode at {mode}");
    assert!(
        pmf.iter().all(|&v| v <= pmf[mode] + 1e-15),
        "n={n}, p={p}: entry exceeds mode probability"
    );

    let odds = p / q;
    for k in 0..n {
        if pmf[k] > 1e-200 && pmf[k + 1] > 1e-200 {
            let actual_ratio = pmf[k + 1] / pmf[k];
            let expected_ratio = ((n - k) as f64 / (k + 1) as f64) * odds;
            assert!(
                (actual_ratio - expected_ratio).abs() <= 1e-11 * expected_ratio,
                "n={n}, p={p}, k={k}: ratio {actual_ratio} != {expected_ratio}"
            );
        }
    }
}

fn bench_binomial(c: &mut Criterion) {
    let mut group = c.benchmark_group("binomial_pmf");
    for (n, p) in [
        (25, 0.01),
        (125, 0.2),
        (1000, 0.5),
        (125, 1e-8),
        (125, 1.0 - 1e-8),
    ] {
        let id = format!("n{n}_p{p}");
        group.bench_with_input(BenchmarkId::new("ordinary", &id), &(n, p), |b, &(n, p)| {
            let mut pmf = Vec::new();
            binomial_pmf_all_into(&mut pmf, n, p).expect("binomial PMF preflight");
            check_binomial_pmf(&pmf, n, p);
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
