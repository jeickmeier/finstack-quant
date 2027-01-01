//! Special cases of `CreditCalibrator::calibrate`, with a reused calibrator.
//!
//! Ordinary calibrations are in `factor_model_scale.rs`. The cases here take
//! another path: repeated buckets, a dominant weight, volatility from peers and
//! a rejected panel. The streams run four requests in a row.

#[path = "support/credit_book.rs"]
mod credit_book;

use std::collections::BTreeMap;

use credit_book::{ISSUER_COUNTS, MONTHS, credit_config, credit_inputs, issuer_id};
use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_factor::credit::calibration::{
    BucketSizeThresholds, BucketWeighting, CovarianceStrategy, CreditCalibrationConfig,
    CreditCalibrationInputs, CreditCalibrator,
};
use finstack_quant_factor::credit::hierarchy::IssuerBetaPolicy;

fn diagonal_config(n_levels: usize) -> CreditCalibrationConfig {
    CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Diagonal,
        ..credit_config(n_levels)
    }
}

/// Two-level book with one region per rating. The second level then averages
/// residuals that already sum to zero, which needs exact totals.
fn repeated_buckets(n_issuers: usize) -> CreditCalibrationInputs {
    let mut inputs = credit_inputs(n_issuers, MONTHS, 2);
    for (idx, tags) in inputs.issuer_tags.tags.values_mut().enumerate() {
        tags.0
            .insert("region".into(), ["NA", "EU", "APAC"][idx % 3].into());
    }
    inputs
}

/// One-level DTS book where the first issuer outweighs its peers so far that
/// leaving it out of a rounded total would lose them.
fn dominant_dts(n_issuers: usize) -> CreditCalibrationInputs {
    let mut inputs = credit_inputs(n_issuers, MONTHS, 1);
    inputs.spread_durations.insert(issuer_id(0), 1e18);
    inputs
}

/// Two-level book whose first issuer is alone in its region. Of its IG peers
/// only two keep a measured volatility, and those two supply its estimate.
fn sparse_peers(n_issuers: usize) -> CreditCalibrationInputs {
    let mut inputs = credit_inputs(n_issuers, MONTHS, 2);
    inputs
        .issuer_tags
        .tags
        .get_mut(&issuer_id(0))
        .expect("first issuer")
        .0
        .insert("region".into(), "US".into());
    for idx in (9..n_issuers).step_by(3) {
        inputs.idiosyncratic_overrides.insert(issuer_id(idx), 0.001);
    }
    inputs
}

fn bench_credit_factor_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_factor_calibration");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }

    let ordinary = CreditCalibrator::new(diagonal_config(2));
    let dts = CreditCalibrator::new(CreditCalibrationConfig {
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 24,
            overrides: BTreeMap::new(),
        },
        bucket_weighting: BucketWeighting::Dts,
        ..diagonal_config(1)
    });
    let peers = CreditCalibrator::new(CreditCalibrationConfig {
        min_residual_peers: Some(2),
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..diagonal_config(2)
    });

    for n in ISSUER_COUNTS {
        let repeated = repeated_buckets(n);
        let smaller = repeated_buckets(n / 2);
        let dominant = dominant_dts(n);
        let sparse = sparse_peers(n);
        // Two gaps near the end of the panel. The first of them is reported.
        let mut broken = repeated.clone();
        for (idx, month) in [(n - 3, 22), (n - 1, 1)] {
            broken
                .history_panel
                .spreads
                .get_mut(&issuer_id(idx))
                .expect("issuer history")[month] = None;
        }

        group.throughput(Throughput::Elements(n as u64));
        for (case, calibrator, inputs) in [
            ("repeated_buckets", &ordinary, &repeated),
            ("dominant_dts", &dts, &dominant),
            ("sparse_peers", &peers, &sparse),
        ] {
            let model = calibrator
                .calibrate(inputs.clone())
                .expect("calibrate book");
            assert_eq!(model.issuer_betas.len(), n);
            group.bench_function(format!("{case}/{n}"), |b| {
                b.iter_batched(
                    || inputs.clone(),
                    |inputs| calibrator.calibrate(inputs).expect("calibrate book"),
                    BatchSize::SmallInput,
                )
            });
        }
        group.bench_function(format!("missing_dates/{n}"), |b| {
            b.iter_batched(
                || broken.clone(),
                |inputs| ordinary.calibrate(inputs).expect_err("a gap is rejected"),
                BatchSize::SmallInput,
            )
        });

        // Every result, including the error, lives until the batch ends.
        let repeated_case = (&ordinary, &repeated);
        let dominant_case = (&dts, &dominant);
        let broken_case = (&ordinary, &broken);
        for (case, requests) in [
            (
                "stream_primary",
                [repeated_case, dominant_case, broken_case, repeated_case],
            ),
            (
                "stream_holdout",
                [
                    broken_case,
                    (&peers, &sparse),
                    (&ordinary, &smaller),
                    dominant_case,
                ],
            ),
        ] {
            group.bench_function(format!("{case}/{n}"), |b| {
                b.iter_batched(
                    || requests.map(|(calibrator, inputs)| (calibrator, inputs.clone())),
                    |batch| batch.map(|(calibrator, inputs)| calibrator.calibrate(inputs)),
                    BatchSize::SmallInput,
                )
            });
        }
    }
    group.finish();
}

criterion_group!(benches, bench_credit_factor_calibration);
criterion_main!(benches);
