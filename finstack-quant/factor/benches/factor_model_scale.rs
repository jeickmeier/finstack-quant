//! Construction, calibration and batch costs of `finstack-quant-factor` by size.
//!
//! Read the time per element across sizes: flat is linear, rising means a
//! super-linear term.

#[path = "support/covariance.rs"]
mod covariance;
#[path = "support/credit_book.rs"]
mod credit_book;
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/sensitivity.rs"]
mod sensitivity;

use std::collections::BTreeMap;
use std::hint::black_box;

use covariance::{factor_ids, psd_matrix};
use credit_book::{ISSUER_COUNTS, MONTHS, credit_config, credit_inputs, issuer_id};
use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::types::{Attributes, IssuerId};
use finstack_quant_factor::credit::calibration::{
    BucketWeighting, CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs,
    CreditCalibrator, VolModelChoice,
};
use finstack_quant_factor::credit::decomposition::decompose_levels;
use finstack_quant_factor::credit::hierarchy::{IssuerBetaOverride, IssuerBetaPolicy};
use finstack_quant_factor::{CurveType, FactorCovarianceMatrix, MarketDependency, MatchingConfig};
use fixtures::{credit_dependency, credit_hierarchical_config, known_issuer_attrs, mapping_rules};
use sensitivity::zero_sensitivity_matrix;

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
        let rules = mapping_rules(n);
        let axis: Vec<_> = rules.iter().map(|rule| rule.factor_id.clone()).collect();
        let matcher = MatchingConfig::MappingTable(rules)
            .build_matcher(&axis)
            .expect("table");
        let last_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new(format!("CURVE-{}", n - 1)),
            curve_type: CurveType::Discount,
        };
        let miss_dep = MarketDependency::Curve {
            id: finstack_quant_core::types::CurveId::new("CURVE-MISSING"),
            curve_type: CurveType::Discount,
        };
        group.throughput(Throughput::Elements(n as u64));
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
        let matcher = MatchingConfig::CreditHierarchical(config.clone())
            .build_matcher(&fixtures::credit_factor_ids())
            .expect("credit");
        let dep = credit_dependency(&format!("ISSUER-{:04}-HAZARD", n - 1));
        let attrs = known_issuer_attrs(n - 1);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("known_last", n), &n, |b, _| {
            b.iter(|| black_box(matcher.match_factor(&dep, &attrs).unwrap()))
        });
        group.bench_with_input(BenchmarkId::new("enumerate", n), &n, |b, _| {
            b.iter(|| black_box(config.enumerate_factor_ids().expect("credit factor IDs")))
        });
    }
    group.finish();
}

/// Fit every issuer except those with an override.
fn fitted(
    config: CreditCalibrationConfig,
    overrides: BTreeMap<IssuerId, IssuerBetaOverride>,
) -> CreditCalibrationConfig {
    CreditCalibrationConfig {
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 24,
            overrides,
        },
        ..config
    }
}

fn scaling_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_calibration");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }

    let mut run = |case: &str, shape: [usize; 3], config: CreditCalibrationConfig| {
        let [n_issuers, n_months, n_levels] = shape;
        let inputs = credit_inputs(n_issuers, n_months, n_levels);
        let id = BenchmarkId::new(case, format!("{n_issuers}x{n_months}x{n_levels}"));
        group.throughput(Throughput::Elements(n_issuers as u64));
        group.bench_function(id, |b| {
            b.iter_batched(
                || inputs.clone(),
                |inputs| {
                    black_box(
                        CreditCalibrator::new(config.clone())
                            .calibrate(inputs)
                            .expect("calibrate book"),
                    )
                },
                BatchSize::SmallInput,
            )
        });
    };

    let base = credit_config(3);
    let with_strategy = |covariance_strategy| CreditCalibrationConfig {
        covariance_strategy,
        ..base.clone()
    };
    let diagonal = with_strategy(CovarianceStrategy::Diagonal);
    for n in ISSUER_COUNTS {
        let shape = [n, MONTHS, 3];
        run("diagonal_globally_off", shape, diagonal.clone());
        run("full_sample_globally_off", shape, base.clone());
        run(
            "ledoit_wolf_globally_off",
            shape,
            with_strategy(CovarianceStrategy::LedoitWolf),
        );
        run(
            "dts_globally_off",
            shape,
            CreditCalibrationConfig {
                bucket_weighting: BucketWeighting::Dts,
                ..base.clone()
            },
        );
        run(
            "ewma_globally_off",
            shape,
            CreditCalibrationConfig {
                vol_model: VolModelChoice::Ewma { lambda: 0.94 },
                ..diagonal.clone()
            },
        );
        run(
            "full_sample_issuer_beta",
            shape,
            fitted(base.clone(), BTreeMap::new()),
        );
        // Odd-numbered issuers keep unit loadings, the others are fitted.
        let unit = (1..n)
            .step_by(2)
            .map(|idx| (issuer_id(idx), IssuerBetaOverride::ForceBucketOnly))
            .collect();
        run("mixed_issuer_beta", shape, fitted(base.clone(), unit));
        run("one_level_globally_off", [n, MONTHS, 1], credit_config(1));
    }
    for n_months in [24, 60] {
        run(
            "diagonal_globally_off",
            [100, n_months, 3],
            diagonal.clone(),
        );
    }
    group.finish();
}

/// Decode a JSON request and calibrate it.
fn scaling_calibration_json(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_calibration_json");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }
    for n in ISSUER_COUNTS {
        let wire = serde_json::to_string(&(credit_config(3), credit_inputs(n, MONTHS, 3)))
            .expect("serialize request");
        group.throughput(Throughput::Bytes(wire.len() as u64));
        group.bench_function(format!("{n}x{MONTHS}x3"), |b| {
            b.iter(|| {
                let (config, inputs): (CreditCalibrationConfig, CreditCalibrationInputs) =
                    serde_json::from_str(black_box(&wire)).expect("decode request");
                CreditCalibrator::new(config)
                    .calibrate(inputs)
                    .expect("calibrate book")
            })
        });
    }
    group.finish();
}

fn scaling_decompose_levels(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_decompose_levels");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(15);
    }

    for n in ISSUER_COUNTS {
        let inputs = credit_inputs(n, MONTHS, 3);
        let spreads = &inputs.as_of_spreads;
        let generic = *inputs.generic_factor.values.last().expect("generic values");
        let as_of = inputs.as_of;
        let model = CreditCalibrator::new(credit_config(3))
            .calibrate(inputs.clone())
            .expect("calibrate book");
        let request =
            || decompose_levels(&model, spreads, generic, as_of, None).expect("decompose levels");
        assert_eq!(request().adder.len(), n);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_function(format!("{n}x{MONTHS}x3"), |b| {
            b.iter(|| black_box(request()))
        });
    }

    group.finish();
}

fn scaling_sensitivity_matrix(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_sensitivity_matrix");
    for (n_pos, n_fac) in [(100_usize, 10_usize), (1_000, 50), (5_000, 50)] {
        let shape = format!("{n_pos}x{n_fac}");
        group.throughput(Throughput::Elements((n_pos * n_fac) as u64));
        group.bench_function(BenchmarkId::new("zeros", &shape), |b| {
            b.iter(|| black_box(zero_sensitivity_matrix(n_pos, n_fac)))
        });
        let mut matrix = zero_sensitivity_matrix(n_pos, n_fac);
        let mut fill = || {
            for p in 0..n_pos {
                for f in 0..n_fac {
                    matrix
                        .set_delta(p, f, (p + f) as f64 * 0.01)
                        .expect("in-range sensitivity");
                }
            }
            black_box(matrix.as_slice()[0]);
        };
        // Fill once here, so that a case filter does not leave the matrix empty.
        fill();
        group.bench_function(BenchmarkId::new("fill_set_delta", &shape), |b| {
            b.iter(&mut fill)
        });
        group.bench_function(BenchmarkId::new("position_deltas", &shape), |b| {
            b.iter(|| {
                for p in 0..n_pos {
                    black_box(matrix.position_deltas(p).expect("position row"));
                }
            })
        });
        group.bench_function(BenchmarkId::new("factor_deltas", &shape), |b| {
            b.iter(|| {
                let cols: Vec<Vec<f64>> = (0..n_fac)
                    .map(|f| matrix.factor_deltas(f).expect("factor column"))
                    .collect();
                black_box(cols);
            })
        });
    }
    group.finish();
}

fn scaling_covariance_batch_lookups(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_covariance_batch_lookups");
    for n in [20_usize, 50, 100] {
        let ids = factor_ids(n);
        let matrix =
            FactorCovarianceMatrix::new(ids.clone(), psd_matrix(n)).expect("covariance matrix");
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("all_variances", n), &n, |b, _| {
            b.iter(|| {
                let vars: Vec<f64> = ids
                    .iter()
                    .map(|id| matrix.variance(id).expect("known factor"))
                    .collect();
                black_box(vars);
            })
        });
        let pairs = n * (n - 1) / 2;
        group.throughput(Throughput::Elements(pairs as u64));
        group.bench_with_input(BenchmarkId::new("all_correlations", n), &n, |b, _| {
            b.iter(|| {
                let mut corrs = Vec::with_capacity(pairs);
                for i in 0..n {
                    for j in (i + 1)..n {
                        corrs.push(matrix.correlation(&ids[i], &ids[j]).expect("known factors"));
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
    scaling_calibration_json,
    scaling_decompose_levels,
    scaling_sensitivity_matrix,
    scaling_covariance_batch_lookups,
);
criterion_main!(benches);
