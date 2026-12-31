//! Panel inference, bootstrap regression, wide factors and the submodules below.
//!
//! Every design is built in code. The panel, bootstrap, wide factor, `empirical`
//! and `research` designs are shared with `finstack-quant-wasm/benchmarks/econ.mjs`,
//! except `random_effects`, `panel_var` and `event_study`. Change both together.

#[path = "econ/empirical.rs"]
mod empirical;
#[path = "econ/estimation.rs"]
mod estimation;
#[path = "econ/forecast.rs"]
mod forecast;
#[path = "econ/quantile_prediction.rs"]
mod quantile_prediction;
#[path = "econ/research.rs"]
mod research;
#[path = "econ/shared.rs"]
mod shared;
#[path = "econ/sparse_io.rs"]
mod sparse_io;
#[path = "econ/structural.rs"]
mod structural;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_econ::{
    BootstrapSpec, Covariance, FeSpec, PanelIndex, PcaSpec, QuantileSpec, RobustSpec,
    WildClusterSpec, WildWeights, fixed_effects, pca, quantile, robust, wild_cluster,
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

/// Predictors and residuals of one issuer panel.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Issuer and row shocks, with an outlier of two on every 17th row.
    Plain,
    /// The second predictor is close to the first one.
    Collinear,
    /// Residuals alternate between +0.35 and -0.35.
    Bounded,
    /// Three is added on every third row.
    HeavyTail,
}

/// Row-major predictors `growth` and `margin`, and the outcome.
fn issuer_panel(rows: u32, shape: Shape) -> (Vec<f64>, Vec<f64>) {
    let (mut x, mut y) = (vec![], vec![]);
    for i in 0..rows {
        let row = f64::from(i + 1);
        let a = (0.29 * row).sin();
        let mut b = (0.41 * row).cos();
        if shape == Shape::Collinear {
            b = a + 0.05 * b;
        }
        let mut shock = 0.4 * (0.37 * f64::from(i / 3)).sin() + 0.24 * (0.74 * row).cos();
        let mut outlier = if i % 17 == 0 { 2. } else { 0. };
        match shape {
            Shape::Bounded => {
                shock = if i % 2 == 0 { 0.35 } else { -0.35 };
                outlier = 0.;
            }
            Shape::HeavyTail if i % 3 == 0 => shock += 3.,
            _ => {}
        }
        x.extend([a, b]);
        y.push(0.9 + 0.7 * a - 0.45 * b + shock + outlier);
    }
    (x, y)
}

/// Consecutive rows belong to one issuer, with the same number of rows each.
fn issuers(rows: u32, groups: u32) -> Vec<i32> {
    (0..rows).map(|i| (i * groups / rows) as i32).collect()
}

fn bootstrap(c: &mut Criterion) {
    let names = vec!["growth".to_string(), "margin".to_string()];
    let resampling = |replications, clusters| {
        Some(BootstrapSpec {
            seed: 42,
            replications,
            level: 0.95,
            clusters,
        })
    };

    let (x, y) = issuer_panel(144, Shape::Plain);
    let spec = QuantileSpec {
        names: names.clone(),
        intercept: true,
        quantiles: vec![0.1],
        bootstrap: resampling(99, None),
    };
    c.bench_function("quantile_bootstrap", |b| {
        b.iter(|| {
            quantile(black_box(&x), black_box(&y), black_box(&spec)).expect("valid row bootstrap")
        })
    });

    for (name, rows, groups, replications, shape) in [
        ("robust_bootstrap", 144, 48, 99, Shape::Plain),
        ("bootstrap_scale/n96", 96, 48, 99, Shape::Plain),
        ("bootstrap_scale/n288", 288, 48, 99, Shape::Plain),
        ("bootstrap_scale/groups12", 144, 12, 99, Shape::Plain),
        ("bootstrap_scale/groups72", 144, 72, 99, Shape::Plain),
        ("bootstrap_scale/draws19", 144, 48, 19, Shape::Plain),
        ("bootstrap_scale/collinear", 144, 48, 99, Shape::Collinear),
        ("bootstrap_scale/bounded", 144, 48, 99, Shape::Bounded),
        ("bootstrap_scale/heavy_tail", 144, 48, 99, Shape::HeavyTail),
    ] {
        let (x, y) = issuer_panel(rows, shape);
        let spec = RobustSpec {
            names: names.clone(),
            intercept: true,
            tuning: 1.345,
            tolerance: 1e-8,
            max_iterations: 100,
            bootstrap: resampling(replications, Some(issuers(rows, groups))),
        };
        c.bench_function(name, |b| {
            b.iter(|| {
                robust(black_box(&x), black_box(&y), black_box(&spec))
                    .expect("valid clustered bootstrap")
            })
        });
    }

    let spec = WildClusterSpec {
        names,
        intercept: true,
        clusters: issuers(144, 12),
        term: "growth".into(),
        nulls: vec![0.],
        restricted: true,
        weights: WildWeights::Exact,
        seed: None,
        replications: None,
        draws: vec![],
        level: 0.95,
    };
    c.bench_function("wild_cluster", |b| {
        b.iter(|| {
            wild_cluster(black_box(&x), black_box(&y), black_box(&spec))
                .expect("valid restricted wild bootstrap")
        })
    });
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

criterion_group!(
    benches,
    panels,
    bootstrap,
    wide_pca,
    forecast::kernels,
    empirical::studies,
    estimation::studies,
    quantile_prediction::wide,
    research::stages,
    shared::studies,
    sparse_io::systems,
    structural::systems
);
criterion_main!(benches);
