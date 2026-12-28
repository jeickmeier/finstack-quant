//! Scaling guards for `finstack-quant-factor`.
//!
//! Complements `factor_model.rs` (absolute cost at one size) by measuring how
//! cost grows with issuer count, factor dimension, or rule count. Read
//! ns-per-element across sizes: flat is linear; rising means a super-linear
//! term is back.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/credit_controls.rs"]
mod credit_controls;
use credit_controls::Control;

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::types::Attributes;
use finstack_quant_factor::credit::calibration::CovarianceStrategy;
use finstack_quant_factor::credit::decomposition::decompose_levels;
use finstack_quant_factor::{CurveType, FactorCovarianceMatrix, MarketDependency, MatchingConfig};
use fixtures::{
    CreditBook, credit_dependency, credit_hierarchical_config, factor_ids, known_issuer_attrs,
    mapping_rules, psd_matrix, zero_sensitivity_matrix,
};

fn scaling_covariance_construction(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_covariance_construction");
    for n in [20_usize, 50, 100, 200] {
        let ids = factor_ids(n);
        let data = psd_matrix(n);
        group.throughput(Throughput::Elements((n * n) as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter_batched(
                || (ids.clone(), data.clone()),
                |(ids, data)| black_box(FactorCovarianceMatrix::new(ids, data).unwrap()),
                BatchSize::SmallInput,
            )
        });
    }
    group.finish();
}

fn scaling_mapping_table(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_mapping_table");
    let attrs = Attributes::default();
    for n in [50_usize, 200, 500] {
        let matcher = MatchingConfig::MappingTable(mapping_rules(n)).build_matcher();
        let last_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new(format!("CURVE-{}", n - 1)),
            curve_type: CurveType::Discount,
        };
        let miss_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new("CURVE-MISSING"),
            curve_type: CurveType::Discount,
        };
        group.throughput(Throughput::Elements(n as u64));
        assert_eq!(
            matcher.match_factor(&last_dep, &attrs).unwrap().unwrap()[0]
                .factor_id
                .as_str(),
            format!("Factor-{}", n - 1)
        );
        assert!(matcher.match_factor(&miss_dep, &attrs).unwrap().is_none());
        group.bench_with_input(BenchmarkId::new("hit_last", n), &n, |b, _| {
            b.iter(|| black_box(matcher.match_factor(&last_dep, &attrs).expect("matching")))
        });
        group.bench_with_input(BenchmarkId::new("miss", n), &n, |b, _| {
            b.iter(|| black_box(matcher.match_factor(&miss_dep, &attrs).expect("matching")))
        });
    }
    group.finish();
}

fn scaling_credit_matcher(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_credit_matcher");
    for n in [50_usize, 200, 1_000] {
        let config = credit_hierarchical_config(n);
        let matcher = MatchingConfig::CreditHierarchical(config.clone()).build_matcher();
        let dep = credit_dependency(&format!("ISSUER-{:04}-HAZARD", n - 1));
        let attrs = known_issuer_attrs(n - 1);
        let row = matcher.match_factor(&dep, &attrs).unwrap().unwrap();
        assert_eq!(row[0].factor_id.as_str(), "credit::generic");
        assert_eq!(row[0].beta, 0.9);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("known_last", n), &n, |b, _| {
            b.iter(|| black_box(matcher.match_factor(&dep, &attrs).unwrap()))
        });
        group.bench_with_input(BenchmarkId::new("enumerate", n), &n, |b, _| {
            b.iter(|| black_box(config.enumerate_factor_ids()))
        });
    }
    group.finish();
}

fn scaling_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_calibration");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }

    let mut run = |case: &str, fixture: &str, book: CreditBook| {
        let n = book.n_issuers;
        book.preflight(fixture);
        let prepare = || book.inputs.clone();
        let request = |inputs| black_box(book.request(inputs));
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new(case, n), &n, |b, _| {
            b.iter_batched(prepare, request, BatchSize::SmallInput)
        });
    };
    for n in [25_usize, 50, 100, 200, 500] {
        run(
            "diagonal_globally_off",
            &format!("off{n}"),
            CreditBook::new(n, 36, 3).with_strategy(CovarianceStrategy::Diagonal),
        );
    }
    for n in [25_usize, 50, 200, 500] {
        run(
            "full_sample_globally_off",
            &format!("off{n}"),
            CreditBook::new(n, 36, 3),
        );
        run(
            "full_sample_issuer_beta",
            &format!("on{n}"),
            CreditBook::new(n, 36, 3).with_issuer_beta(),
        );
    }
    for n in [50_usize, 500] {
        run(
            "distinct_globally_off",
            &format!("distinct_off{n}"),
            CreditBook::new(n, 36, 3).distinct(),
        );
        run(
            "distinct_issuer_beta",
            &format!("distinct_on{n}"),
            CreditBook::new(n, 36, 3).distinct().with_issuer_beta(),
        );
    }
    run(
        "mixed_issuer_beta",
        "mixed50",
        CreditBook::representative().mixed(),
    );
    run(
        "one_level_globally_off",
        "shallow50",
        CreditBook::new(50, 36, 1),
    );
    run(
        "diagonal_24_months_globally_off",
        "short50",
        CreditBook::new(50, 24, 3).with_strategy(CovarianceStrategy::Diagonal),
    );
    group.finish();
}

fn scaling_decompose_levels(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_decompose_levels");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(15);
    }

    for n in [50_usize, 200, 500] {
        let book = CreditBook::new(n, 24, 3).with_strategy(CovarianceStrategy::Diagonal);
        let expected = book.preflight(&format!("short{n}"));
        let model = book.calibrate();
        let spreads = book.inputs.as_of_spreads.clone();
        let generic = *book.inputs.generic_factor.values.last().unwrap();
        let as_of = book.inputs.as_of;
        let request = || decompose_levels(&model, &spreads, generic, as_of, None).unwrap();
        let levels = request();
        expected.snapshot(&levels);
        assert!((levels.generic - 102.892198821941).abs() < 1e-10);
        assert_eq!(levels.adder.len(), n);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(decompose_levels(&model, &spreads, generic, as_of, None).unwrap()))
        });
    }

    group.finish();
}

fn scaling_sensitivity_matrix(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_sensitivity_matrix");
    for (n_pos, n_fac) in [(100_usize, 10_usize), (1_000, 50), (5_000, 50)] {
        let elements = (n_pos * n_fac) as u64;
        group.throughput(Throughput::Elements(elements));
        group.bench_with_input(
            BenchmarkId::new("zeros", format!("{n_pos}x{n_fac}")),
            &(n_pos, n_fac),
            |b, &(n_pos, n_fac)| b.iter(|| black_box(zero_sensitivity_matrix(n_pos, n_fac))),
        );
        let matrix = zero_sensitivity_matrix(n_pos, n_fac);
        assert_eq!(matrix.factor_deltas(0).unwrap(), vec![0.0; n_pos]);
        group.bench_with_input(
            BenchmarkId::new("factor_deltas", format!("{n_pos}x{n_fac}")),
            &(n_pos, n_fac),
            |b, &(_, n_fac)| {
                b.iter(|| {
                    let cols: Vec<Vec<f64>> = (0..n_fac)
                        .map(|f| matrix.factor_deltas(f).unwrap())
                        .collect();
                    black_box(cols);
                })
            },
        );
    }
    group.finish();
}

fn scaling_covariance_batch_lookups(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_covariance_batch_lookups");
    for n in [20_usize, 50, 100] {
        let ids = factor_ids(n);
        let matrix = FactorCovarianceMatrix::new(ids.clone(), psd_matrix(n)).unwrap();
        assert!((matrix.covariance_at(0, 1) - 0.15).abs() < 1e-12);
        assert!((matrix.correlation(&ids[0], &ids[1]).unwrap() - 0.15).abs() < 1e-12);
        let pairs = n * (n - 1) / 2;
        group.throughput(Throughput::Elements(pairs as u64));
        group.bench_with_input(BenchmarkId::new("all_correlations", n), &n, |b, _| {
            b.iter(|| {
                let mut corrs = Vec::with_capacity(pairs);
                for i in 0..n {
                    for j in (i + 1)..n {
                        corrs.push(matrix.correlation(&ids[i], &ids[j]).unwrap());
                    }
                }
                black_box(corrs);
            })
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    scaling_covariance_construction,
    scaling_mapping_table,
    scaling_credit_matcher,
    scaling_calibration,
    scaling_decompose_levels,
    scaling_sensitivity_matrix,
    scaling_covariance_batch_lookups,
);
criterion_main!(benches);
