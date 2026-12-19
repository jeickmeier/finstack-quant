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

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DateExt;
use finstack_quant_factor::credit::calibration::{
    BetaShrinkage, BucketSizeThresholds, CovarianceStrategy, CreditCalibrationConfig,
    CreditCalibrationInputs, CreditCalibrator, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::hierarchy::{
    CreditHierarchySpec, HierarchyDimension, IssuerBetaPolicy,
};
use serde_json::{Value, json};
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
        serde_json::from_str(include_str!("support/legacy_credit.json")).unwrap();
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
    }
}

// Benchmark entry point

fn bench_credit_factor_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_factor_calibration");
    group.sample_size(10);

    let n_issuers = 50;
    let n_months = 36;
    let n_levels = 2;
    let inputs = build_inputs(n_issuers, n_months, n_levels);
    let config = build_config(n_levels);
    let calibrator = CreditCalibrator::new(config);
    // Fixed bp references from the decimal panel. IG members have equal weights.
    let control = calibrator.calibrate(inputs.clone()).expect("calibration");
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

criterion_group!(benches, bench_credit_factor_calibration);
criterion_main!(benches);
