//! Credit factor model calibration benchmarks.
//!
//! Measures the end-to-end cost of [`CreditCalibrator::calibrate`] at
//! a representative 50 × 36 months × 2 levels synthetic panel.
//!
//! Group name: `"credit_factor_calibration"`.
//! Bench ID: `"n_issuers/50"`.
//!
//! These benchmarks are **non-gating**: they compile and run via `cargo bench`
//! but are not wired into CI.

#![allow(clippy::unwrap_used)]

#[path = "support/credit_controls.rs"]
mod credit_controls;
use credit_controls::Control;

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DateExt;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::credit::calibration::{
    BetaShrinkage, BucketSizeThresholds, BucketWeighting, CovarianceStrategy,
    CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, BetaSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaPolicy,
    ResidualUnavailable,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use time::Month;

/// Generate a regular sequence of monthly ISO date strings ending at `2024-03-15`.
fn monthly_dates(n: usize) -> Vec<String> {
    let end = Date::from_calendar_date(2024, Month::March, 15).unwrap();
    let periods_back = i32::try_from(n.saturating_sub(1)).unwrap();
    let start = end.add_months(-periods_back).expect("valid date shift");
    (0..n)
        .map(|index| {
            start
                .add_months(i32::try_from(index).unwrap())
                .expect("valid date shift")
                .to_string()
        })
        .collect()
}

fn bucket_label(idx: usize) -> &'static str {
    ["IG", "HY", "EM"][idx % 3]
}
fn region_label(idx: usize) -> &'static str {
    ["NA", "EU", "APAC"][idx % 3]
}
fn sector_label(idx: usize) -> &'static str {
    ["FIN", "UTIL", "TECH", "ENERGY", "HEALTH", "CONS"][idx % 6]
}

/// Build a synthetic `CreditCalibrationInputs` using JSON-then-deserialize so
/// that type IDs and dates are handled by serde (no manual construction needed).
fn build_inputs(n_issuers: usize, n_months: usize, n_levels: usize) -> CreditCalibrationInputs {
    let dates = monthly_dates(n_months);
    let as_of = dates.last().unwrap().clone();

    let panel: Vec<Vec<f64>> =
        serde_json::from_str(include_str!("../tests/data/legacy_credit.json")).unwrap();
    let generic_values = &panel[0];
    assert_eq!(generic_values.len(), n_months);
    let mut spreads = serde_json::Map::new();
    let mut tags_map = serde_json::Map::new();
    let mut as_of_spreads = serde_json::Map::new();

    for idx in 0..n_issuers {
        let id = format!("ISSUER-{idx:04}");
        let series = &panel[idx + 1];
        as_of_spreads.insert(id.clone(), Value::from(*series.last().unwrap()));
        spreads.insert(id.clone(), json!(series));

        let mut tag_row = serde_json::Map::new();
        if n_levels >= 1 {
            tag_row.insert("rating".into(), Value::from(bucket_label(idx)));
        }
        if n_levels >= 2 {
            tag_row.insert("region".into(), Value::from(region_label(idx)));
        }
        if n_levels >= 3 {
            tag_row.insert("sector".into(), Value::from(sector_label(idx)));
        }
        tags_map.insert(id, Value::Object(tag_row));
    }

    let json_val = json!({
        "history_panel": {
            "dates": dates,
            "spreads": spreads,
        },
        "issuer_tags": { "tags": tags_map },
        "generic_factor": {
            "spec": { "name": "CDX IG 5Y", "series_id": "cdx.ig.5y" },
            "values": generic_values,
        },
        "as_of": as_of,
        "as_of_spreads": as_of_spreads,
        "idiosyncratic_overrides": {},
    });

    serde_json::from_value(json_val).expect("inputs deserialization should succeed")
}

fn build_config(n_levels: usize) -> CreditCalibrationConfig {
    let mut levels: Vec<HierarchyDimension> = vec![];
    if n_levels >= 1 {
        levels.push(HierarchyDimension::Rating);
    }
    if n_levels >= 2 {
        levels.push(HierarchyDimension::Region);
    }
    if n_levels >= 3 {
        levels.push(HierarchyDimension::Sector);
    }

    CreditCalibrationConfig {
        policy: IssuerBetaPolicy::GloballyOff,
        hierarchy: CreditHierarchySpec { levels },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: (0..n_levels).map(|_| 2usize).collect(),
        },
        vol_model: VolModelChoice::Sample,
        covariance_strategy: CovarianceStrategy::Diagonal,
        beta_shrinkage: BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: finstack_quant_factor::credit::calibration::PanelFrequency::Monthly,
        bucket_weighting: finstack_quant_factor::credit::calibration::BucketWeighting::Equal,
        correlation_repair: Default::default(),
        ..CreditCalibrationConfig::default()
    }
}

// Benchmark entry point

fn bench_credit_factor_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_factor_calibration");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }

    let n_issuers = 50;
    let n_months = 36;
    let n_levels = 2;
    let inputs = build_inputs(n_issuers, n_months, n_levels);
    let config = build_config(n_levels);
    let calibrator = CreditCalibrator::new(config.clone());
    let (_, control) = Control::preflight("legacy", &config, &inputs, || {
        calibrator.calibrate(inputs.clone()).unwrap()
    });
    // Fixed bp references from the decimal panel. IG members have equal weights.

    assert_eq!(control.issuer_betas.len(), 50);
    assert_eq!(control.issuer_betas[0].betas.pc, 1.);
    assert!((control.anchor_state.pc - 99.56015212001417).abs() < 1e-10);
    assert!((control.anchor_state.by_level[0].values["IG"] - 16.10719317302212).abs() < 1e-10);

    group.throughput(Throughput::Elements(n_issuers as u64));

    let bench_id = BenchmarkId::new("n_issuers", n_issuers);
    group.bench_with_input(bench_id, &(calibrator, inputs), |b, (cal, inp)| {
        b.iter_batched(
            || inp.clone(),
            |inp| cal.calibrate(inp).unwrap(),
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn bench_credit_extremes(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_factor_calibration");
    if std::env::var_os("FQ_BENCH_SAMPLE_SIZE").is_none() {
        group.sample_size(10);
    }
    // The dominant DTS weight rounds away the two peer weights in a
    // naive sum. The three generic changes are [−1,0,1] bp, orthogonal
    // to the peers' [1,−2,1] residuals. A has exactly twice that residual.
    let dominant: CreditCalibrationInputs =
        serde_json::from_str(include_str!("../tests/data/dominant_credit.json")).unwrap();
    let config = CreditCalibrationConfig {
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 3,
            overrides: BTreeMap::new(),
        },
        bucket_weighting: BucketWeighting::Dts,
        ..build_config(1)
    };
    let fit = CreditCalibrator::new(config.clone());
    let (_, control) = Control::preflight("dominant", &config, &dominant, || {
        fit.calibrate(dominant.clone()).unwrap()
    });
    assert_eq!(
        control.issuer_betas[0].loadings[1].source,
        BetaSource::Fitted
    );
    assert!((control.issuer_betas[0].betas.levels[0] - 2.).abs() < 1e-10);
    assert!((control.issuer_betas[0].adder_at_anchor + 50.).abs() < 1e-9);
    group.bench_function("dominant_dts", |b| {
        b.iter_batched(
            || dominant.clone(),
            |inputs| fit.calibrate(inputs).unwrap(),
            BatchSize::SmallInput,
        )
    });

    // Of 17 IG issuers, one is isolated by region and 14 are overridden.
    // Only the two remaining histories are eligible to supply the proxy.
    let mut sparse = build_inputs(50, 36, 2);
    sparse
        .issuer_tags
        .tags
        .get_mut(&IssuerId::new("ISSUER-0000"))
        .unwrap()
        .0
        .insert("region".into(), "US".into());
    for idx in [9, 12, 15, 18, 21, 24, 27, 30, 33, 36, 39, 42, 45, 48] {
        sparse
            .idiosyncratic_overrides
            .insert(IssuerId::new(format!("ISSUER-{idx:04}")), 0.001);
    }
    let config = CreditCalibrationConfig {
        min_residual_peers: Some(2),
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..build_config(2)
    };
    let peers = CreditCalibrator::new(config.clone());
    let (_, model) = Control::preflight("sparse", &config, &sparse, || {
        peers.calibrate(sparse.clone()).unwrap()
    });
    assert_eq!(
        model.issuer_betas[0].adder_vol_source,
        AdderVolSource::BucketPeerProxy {
            peer_bucket: "IG".into(),
            eligible_count: 2,
            reason: ResidualUnavailable::Singleton
        }
    );
    assert!((model.anchor_state.by_level[0].values["IG"] - 16.10719317302212).abs() < 1e-10);
    group.bench_function("sparse_peers", |b| {
        b.iter_batched(
            || sparse.clone(),
            |inputs| peers.calibrate(inputs).unwrap(),
            BatchSize::SmallInput,
        )
    });

    // Two bad observations test issuer-first error precedence.
    let regular = build_inputs(50, 36, 2);
    let smaller = build_inputs(25, 36, 2);
    let ordinary = CreditCalibrator::new(build_config(2));
    let mut broken = regular.clone();
    broken
        .history_panel
        .spreads
        .get_mut(&IssuerId::new("ISSUER-0047"))
        .unwrap()[22] = None;
    broken
        .history_panel
        .spreads
        .get_mut(&IssuerId::new("ISSUER-0049"))
        .unwrap()[1] = None;
    let reject = |inputs| ordinary.calibrate(inputs).unwrap_err();
    let invalid = |err: &finstack_quant_core::Error| {
        assert!(
            matches!(err,finstack_quant_core::Error::Validation(message) if message.contains("ISSUER-0047") && message.contains("missing an observation at index 22")),
            "{err}"
        );
    };
    let error = reject(broken.clone());
    invalid(&error);
    group.bench_function("missing_dates", |b| {
        b.iter_batched(|| broken.clone(), reject, BatchSize::SmallInput)
    });
    Control::preflight("legacy25", ordinary.config(), &smaller, || {
        ordinary.calibrate(smaller.clone()).unwrap()
    });

    // Four ordered requests per iteration. Keep the exact transitions and
    // materialize each result, including the expected validation error.
    let regular_case = (&ordinary, &regular, Some("legacy"));
    let held_case = (&ordinary, &smaller, Some("legacy25"));
    let dominant_case = (&fit, &dominant, Some("dominant"));
    let sparse_case = (&peers, &sparse, Some("sparse"));
    let invalid_case = (&ordinary, &broken, None);
    for (id, cases) in [
        (
            "stream_primary",
            [regular_case, dominant_case, invalid_case, regular_case],
        ),
        (
            "stream_holdout",
            [invalid_case, sparse_case, held_case, dominant_case],
        ),
    ] {
        let prepare = || cases.map(|(calibrator, inputs, _)| (calibrator, inputs.clone()));
        let request = |batch: [(&CreditCalibrator, CreditCalibrationInputs); 4]| {
            batch.map(|(calibrator, inputs)| calibrator.calibrate(inputs))
        };
        for (result, (calibrator, inputs, fixture)) in request(prepare()).into_iter().zip(cases) {
            if let Some(fixture) = fixture {
                Control::load(fixture).check(&result.unwrap(), calibrator.config(), inputs);
            } else {
                invalid(&result.unwrap_err());
            }
        }
        group.bench_function(id, |b| {
            b.iter_batched(prepare, request, BatchSize::SmallInput)
        });
    }
    // [−100,0,1e−116] bp. At the short-decay limit the latest move
    // contributes 1.2e−231 bp² annualized. At the long limit the old
    // move contributes 40,000 bp².
    let mut small = dominant;
    small.generic_factor.values = vec![0.01, 0., 0., 1e-120];
    for (id, lambda, target, tol) in [
        ("ewma_recent", 1e-240, 1.2e-231, 1e-244),
        ("ewma_equal", 0.9999999999999999, 40000., 1e-9),
    ] {
        let config = CreditCalibrationConfig {
            vol_model: VolModelChoice::Ewma { lambda },
            ..build_config(0)
        };
        let cal = CreditCalibrator::new(config.clone());
        let (_, model) = Control::preflight(id, &config, &small, || {
            cal.calibrate(small.clone()).unwrap()
        });
        assert!((model.config.covariance.as_slice()[0] - target).abs() < tol);
        group.bench_function(id, |b| {
            b.iter_batched(
                || small.clone(),
                |inputs| cal.calibrate(inputs).unwrap(),
                BatchSize::SmallInput,
            )
        });
    }
    group.finish();
}
criterion_group!(
    benches,
    bench_credit_factor_calibration,
    bench_credit_extremes
);

criterion_main!(benches);
