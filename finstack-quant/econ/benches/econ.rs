//! Panel inference, bootstrap regression, wide factors and quarterly forecasts.
//! Keep the synthetic designs in sync with the WASM Econ benchmarks.

#[path = "econ/blend.rs"]
mod blend;
#[path = "econ/macro_path.rs"]
mod macro_path;
#[path = "econ/quantile_prediction.rs"]
mod quantile_prediction;
#[path = "econ/research.rs"]
mod research;
#[path = "econ/simulated_paths.rs"]
mod simulated_paths;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_econ::{
    BootstrapSpec, Covariance, FeSpec, PanelIndex, PcaSpec, QuantileSpec, QuarterlyForecastSpec,
    RobustSpec, fixed_effects, forecast, pca, quantile, robust,
};
use std::hint::black_box;

fn panels(c: &mut Criterion) {
    for (name, balanced, covariance) in [
        ("balanced_fe", true, Covariance::Cr1),
        ("unbalanced_fe", false, Covariance::Cr1),
        ("two_way_fe", true, Covariance::Cr1TwoWay),
    ] {
        let mut index = PanelIndex {
            entities: vec![],
            periods: vec![],
            time_effects: true,
        };
        let mut x = Vec::new();
        let mut y = Vec::new();
        for i in 0..5000 {
            for t in 0..20 {
                if !balanced && (i + 3 * t) % 11 == 0 {
                    continue;
                }
                index.entities.push(i);
                index.periods.push(t);
                let phase = f64::from(i * 20 + t + 1);
                let mut value = f64::from(i % 9 + t) + (phase * 0.25).cos();
                for j in 1..=10 {
                    let loading = (phase * f64::from(j)).sin();
                    x.push(loading);
                    if covariance == Covariance::Cr1TwoWay {
                        // Exposure shocks shared within each issuer and each period.
                        value +=
                            loading * (f64::from((i + 1) * j).sin() + f64::from((t + 1) * j).cos());
                    }
                }
                y.push(value);
            }
        }
        let spec = FeSpec {
            names: (0..10).map(|j| format!("x{j}")).collect(),
            covariance,
            level: 0.95,
            panel: index,
        };
        c.bench_function(name, |b| {
            b.iter(|| {
                fixed_effects(black_box(&x), black_box(&y), black_box(&spec))
                    .expect("valid panel benchmark")
            })
        });
    }
}

fn bootstrap(c: &mut Criterion) {
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut issuers = Vec::new();
    for i in 0..144 {
        let row = f64::from(i + 1);
        let issuer = i / 3;
        let a = (row * 0.29).sin();
        let b = (row * 0.41).cos();
        let shock = 0.4 * (f64::from(issuer) * 0.37).sin() + 0.24 * (row * 0.74).cos();
        x.extend([a, b]);
        y.push(0.9 + 0.7 * a - 0.45 * b + shock + if i % 17 == 0 { 2.0 } else { 0.0 });
        issuers.push(issuer);
    }
    let names = vec!["growth".into(), "margin".into()];
    let rows = BootstrapSpec {
        seed: 42,
        replications: 99,
        level: 0.95,
        clusters: None,
    };
    let tail = QuantileSpec {
        names: names.clone(),
        intercept: true,
        quantiles: vec![0.10],
        bootstrap: Some(rows.clone()),
    };
    let huber = RobustSpec {
        names,
        intercept: true,
        tuning: 1.345,
        tolerance: 1e-8,
        max_iterations: 100,
        bootstrap: Some(BootstrapSpec {
            clusters: Some(issuers),
            ..rows
        }),
    };
    let fit_tail = || {
        quantile(black_box(&x), black_box(&y), black_box(&tail)).expect("valid quantile bootstrap")
    };
    let fit_huber = || {
        robust(black_box(&x), black_box(&y), black_box(&huber)).expect("valid clustered bootstrap")
    };
    // A failed resample can shorten the work. Check usable intervals before timing.
    for uncertainty in [fit_tail().uncertainty, fit_huber().uncertainty] {
        let summary = uncertainty.expect("requested bootstrap");
        assert_eq!(summary.replications, 99);
        assert_eq!(summary.std_errors.expect("estimable errors").len(), 3);
    }
    c.bench_function("quantile_bootstrap", |b| b.iter(fit_tail));
    c.bench_function("robust_bootstrap", |b| b.iter(fit_huber));
}

fn wide_pca(c: &mut Criterion) {
    let mut x = Vec::with_capacity(120 * 512);
    for month in 1..=120 {
        let t = f64::from(month);
        for series in 1..=512 {
            let j = f64::from(series);
            x.push(
                (t * 0.11).sin() * (j * 0.37).sin()
                    + (t * 0.22).cos() * (j * 0.13).cos()
                    + 0.5 * (t * 0.05).sin() * (j * 0.21).cos()
                    + 0.2 * (t * j * 0.52).sin(),
            );
        }
    }
    let spec = PcaSpec {
        names: (0..512).map(|j| format!("series{j}")).collect(),
        standardize: true,
        components: Some(3),
        threshold: None,
    };
    c.bench_function("wide_pca", |b| {
        b.iter(|| pca(black_box(&x), black_box(&spec)).expect("three principal components"))
    });
}

fn quarterly(c: &mut Criterion) {
    let replay: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("../examples/quarterly_borrower.json"))
            .expect("quarterly borrower example");
    let mut review = replay.clone();
    review.decisions.retain(|d| d.id == "2025-09-30");
    review
        .targets
        .retain(|t| matches!(t.name.as_str(), "fcf" | "ebitda_margin"));
    review.simulation.as_mut().expect("simulation").replications = 49;

    let mut group = c.benchmark_group("quarterly");
    group.sample_size(10);
    for (name, spec) in [("review", review), ("replay", replay)] {
        group.bench_function(name, |b| {
            // Verify the full numerical path is exercised outside the timed loop.
            let run = forecast(&spec).expect("valid Juniper forecast");
            assert_eq!(run.decisions.len(), spec.decisions.len());
            assert!(run.rows.iter().any(|r| {
                r.point.model == "dynamic"
                    && r.scenario == "downside"
                    && r.target == "fcf"
                    && r.decision == 20361
                    && r.period == 8103
                    && r.point.value.is_some()
            }));
            drop(run);
            b.iter(|| forecast(black_box(&spec)).expect("valid Juniper forecast"));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    panels,
    bootstrap,
    wide_pca,
    quarterly,
    simulated_paths::replay,
    blend::sparse,
    macro_path::wide,
    quantile_prediction::wide,
    research::stages
);
criterion_main!(benches);
