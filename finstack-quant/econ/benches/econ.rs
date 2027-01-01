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

#[path = "support/households.rs"]
mod households;
#[path = "support/io_accounts.rs"]
mod io_accounts;
#[path = "support/panels.rs"]
mod panels;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_econ::{
    BootstrapSpec, Covariance, QuantileSpec, RobustSpec, WildClusterSpec, WildWeights,
    fixed_effects, pca, quantile, robust, wild_cluster,
};
use panels::{issuer_periods, wide_factors};
use std::hint::black_box;

fn panels(c: &mut Criterion) {
    for (name, balanced, covariance) in [
        ("balanced_fe", true, Covariance::Cr1),
        ("unbalanced_fe", false, Covariance::Cr1),
        ("two_way_fe", true, Covariance::Cr1TwoWay),
    ] {
        let (x, y, spec) = issuer_periods(balanced, covariance);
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
    let (x, spec) = wide_factors();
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
