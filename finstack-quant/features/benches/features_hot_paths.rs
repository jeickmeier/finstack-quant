//! Criterion benchmarks for `finstack-quant-features` hot paths.
//!
//! Absolute cost of each public entry point on one year of daily data for a
//! small, a medium and a large universe. Building-block functions that are
//! `pub(crate)` are not measured directly.

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_features::{
    CrossSectionalOp, PairwiseOp, PanelOperation, PanelTransformSpec, TimeSeriesOp,
    combine_columns, neutralize, risk_scaled_weights, rolling_regression,
    transform_cross_sectional, transform_panel, transform_panel_json, transform_timeseries,
    transform_timeseries_pairwise,
};
use fixtures::{
    FeaturePanel, HOT_FACTORS, HOT_OBS, HOT_WINDOW, feature_panel, span_params, window_params,
};
use serde::Serialize;
use serde_json::{Value, json};

/// Names in the panels of the cross-sectional benches.
const UNIVERSES: [usize; 3] = [100, 500, 2000];
/// Names where each call first sorts all rows by entity and date.
const SORTED_UNIVERSES: [usize; 3] = [100, 250, 500];
/// Names where each row also reads a trailing window.
const ROLLING_UNIVERSES: [usize; 3] = [50, 100, 200];
/// Half a year for the two transforms that cost most per window.
const HALF_YEAR: usize = 126;

/// Panels of the given universes over `days`, each with its size label.
fn panels_over(days: usize, universes: [usize; 3]) -> impl Iterator<Item = (FeaturePanel, String)> {
    universes.into_iter().map(move |names| {
        (
            feature_panel(names, days, HOT_FACTORS, 42),
            format!("{names}x{days}"),
        )
    })
}

/// One-year panels of the given universes.
fn panels(universes: [usize; 3]) -> impl Iterator<Item = (FeaturePanel, String)> {
    panels_over(HOT_OBS, universes)
}

fn ts(
    panel: &FeaturePanel,
    values: &[Option<f64>],
    op: TimeSeriesOp,
    params: Option<&Value>,
) -> Vec<Option<f64>> {
    transform_timeseries(values, &panel.entity, &panel.order, op, params).expect("ts")
}

fn cs(panel: &FeaturePanel, op: CrossSectionalOp, params: Option<&Value>) -> Vec<Option<f64>> {
    transform_cross_sectional(&panel.values, &panel.time_key, op, params, None).expect("cs")
}

/// Prices from 100 that compound each name's returns.
fn price_levels(panel: &FeaturePanel) -> Vec<Option<f64>> {
    let mut last = vec![100.0; panel.n_rows / HOT_OBS];
    let names = last.len();
    panel
        .values
        .iter()
        .enumerate()
        .map(|(row, value)| {
            value.map(|step| {
                let price = &mut last[row % names];
                *price *= 1.0 + step;
                *price
            })
        })
        .collect()
}

fn cross_section_step(name: &str, op: CrossSectionalOp, input: Option<&str>) -> PanelOperation {
    PanelOperation::CrossSectional {
        name: name.to_string(),
        op,
        params: None,
        input: input.map(str::to_string),
    }
}

/// Rank the raw values, then turn the ranks into weights.
fn rank_to_weights() -> Vec<PanelOperation> {
    vec![
        cross_section_step("rank", CrossSectionalOp::Rank, None),
        cross_section_step("weights", CrossSectionalOp::LongShortWeights, Some("rank")),
    ]
}

/// Stop before timing unless both steps return one value per row.
fn check_two_columns(spec: &PanelTransformSpec) {
    let columns = transform_panel(spec).expect("rank to weights").columns;
    assert_eq!(columns.len(), 2);
    assert!(columns.iter().all(|c| c.values.len() == spec.values.len()));
}

fn bench_timeseries_linear(c: &mut Criterion) {
    let span = span_params(20.0);
    for (panel, size) in panels(SORTED_UNIVERSES) {
        for (name, op, params) in [
            ("returns", TimeSeriesOp::Returns, None),
            ("log_returns", TimeSeriesOp::LogReturns, None),
            ("lag", TimeSeriesOp::Lag, None),
        ] {
            c.bench_function(&format!("timeseries::{name} {size}"), |b| {
                b.iter(|| black_box(ts(&panel, &panel.values, op, params)));
            });
        }
        let levels = price_levels(&panel);
        c.bench_function(&format!("timeseries::drawdown {size}"), |b| {
            b.iter(|| black_box(ts(&panel, &levels, TimeSeriesOp::Drawdown, None)));
        });
        for (name, op) in [
            ("ewma_mean", TimeSeriesOp::EwmaMean),
            ("ewma_zscore", TimeSeriesOp::EwmaZscore),
        ] {
            c.bench_function(&format!("timeseries::{name} {size} span=20"), |b| {
                b.iter(|| black_box(ts(&panel, &panel.values, op, Some(&span))));
            });
        }
    }
}

fn bench_timeseries_rolling(c: &mut Criterion) {
    let w63 = window_params(HOT_WINDOW);
    let quantile = json!({ "window": HOT_WINDOW, "min_periods": HOT_WINDOW, "quantile": 0.5 });
    let decay = json!({ "window": HOT_WINDOW, "half_life": 21.0 });
    let cases = [
        (
            "rolling_mean",
            "w=21",
            TimeSeriesOp::RollingMean,
            &window_params(21),
        ),
        ("rolling_mean", "w=63", TimeSeriesOp::RollingMean, &w63),
        ("rolling_std", "w=63", TimeSeriesOp::RollingStd, &w63),
        ("rolling_zscore", "w=63", TimeSeriesOp::RollingZscore, &w63),
        ("rolling_min", "w=63", TimeSeriesOp::RollingMin, &w63),
        ("rolling_rank", "w=63", TimeSeriesOp::RollingRank, &w63),
        (
            "rolling_quantile",
            "w=63",
            TimeSeriesOp::RollingQuantile,
            &quantile,
        ),
        ("rolling_skew", "w=63", TimeSeriesOp::RollingSkew, &w63),
        ("rolling_sharpe", "w=63", TimeSeriesOp::RollingSharpe, &w63),
        (
            "rolling_robust_zscore",
            "w=63",
            TimeSeriesOp::RollingRobustZscore,
            &w63,
        ),
        ("hampel_filter", "w=63", TimeSeriesOp::HampelFilter, &w63),
        (
            "exp_decay_weights",
            "w=63 hl=21",
            TimeSeriesOp::ExponentialDecayWeights,
            &decay,
        ),
    ];
    for (panel, size) in panels(ROLLING_UNIVERSES) {
        for (name, setting, op, params) in cases {
            c.bench_function(&format!("timeseries::{name} {size} {setting}"), |b| {
                b.iter(|| black_box(ts(&panel, &panel.values, op, Some(params))));
            });
        }
    }
}

fn bench_rolling_winsorize(c: &mut Criterion) {
    let winsor = json!({
        "window": HOT_WINDOW,
        "min_periods": HOT_WINDOW,
        "lower": 0.01,
        "upper": 0.99
    });
    for (panel, size) in panels_over(HALF_YEAR, [25, 50, 100]) {
        c.bench_function(&format!("timeseries::rolling_winsorize {size} w=63"), |b| {
            b.iter(|| {
                black_box(ts(
                    &panel,
                    &panel.values,
                    TimeSeriesOp::RollingWinsorize,
                    Some(&winsor),
                ))
            });
        });
    }
}

fn bench_cross_sectional(c: &mut Criterion) {
    let winsor = json!({ "lower": 0.01, "upper": 0.99 });
    for (panel, size) in panels(UNIVERSES) {
        // Tight enough to bind on the largest positions of each side.
        let cap = json!({ "max_abs": 1.5 * HOT_OBS as f64 / panel.n_rows as f64 });
        for (name, op, params) in [
            ("zscore", CrossSectionalOp::Zscore, None),
            ("rank", CrossSectionalOp::Rank, None),
            ("winsorize", CrossSectionalOp::Winsorize, Some(&winsor)),
            ("robust_zscore", CrossSectionalOp::RobustZscore, None),
            (
                "long_short_weights",
                CrossSectionalOp::LongShortWeights,
                None,
            ),
            ("cap_weights", CrossSectionalOp::CapWeights, Some(&cap)),
            ("normal_score", CrossSectionalOp::NormalScoreTransform, None),
        ] {
            c.bench_function(&format!("cross_section::{name} {size}"), |b| {
                b.iter(|| black_box(cs(&panel, op, params)));
            });
        }
        let rank = cs(&panel, CrossSectionalOp::Rank, None);
        c.bench_function(&format!("cross_section::weights_from_rank {size}"), |b| {
            b.iter(|| {
                black_box(
                    transform_cross_sectional(
                        &rank,
                        &panel.time_key,
                        CrossSectionalOp::LongShortWeights,
                        None,
                        None,
                    )
                    .unwrap(),
                )
            });
        });
        c.bench_function(&format!("grouped::zscore {size} g=10"), |b| {
            b.iter(|| {
                black_box(
                    transform_cross_sectional(
                        &panel.values,
                        &panel.time_key,
                        CrossSectionalOp::Zscore,
                        None,
                        Some(&panel.groups),
                    )
                    .expect("grouped"),
                )
            });
        });
        c.bench_function(&format!("risk_scaled_weights {size}"), |b| {
            b.iter(|| {
                black_box(
                    risk_scaled_weights(&panel.values, &panel.time_key, &panel.volatility)
                        .expect("risk weights"),
                )
            });
        });
        let rank_weights_spec = PanelTransformSpec {
            values: panel.values.clone(),
            entity: None,
            order: None,
            time_key: Some(panel.time_key.clone()),
            operations: rank_to_weights(),
        };
        check_two_columns(&rank_weights_spec);
        c.bench_function(&format!("panel::rank_to_weights {size}"), |b| {
            b.iter(|| black_box(transform_panel(&rank_weights_spec).expect("rtw")));
        });
    }
}

fn bench_pairwise(c: &mut Criterion) {
    let w63 = window_params(HOT_WINDOW);
    let span_63 = span_params(63.0);
    for (panel, size) in panels(ROLLING_UNIVERSES) {
        for (name, setting, op, params) in [
            ("rolling_corr", "w=63", PairwiseOp::RollingCorr, &w63),
            ("ewma_corr", "span=63", PairwiseOp::EwmaCorr, &span_63),
            ("rolling_beta", "w=63", PairwiseOp::RollingBeta, &w63),
        ] {
            c.bench_function(&format!("pairwise::{name} {size} {setting}"), |b| {
                b.iter(|| {
                    black_box(
                        transform_timeseries_pairwise(
                            &panel.values,
                            &panel.other,
                            &panel.entity,
                            &panel.order,
                            op,
                            Some(params),
                        )
                        .expect("pairwise"),
                    )
                });
            });
        }
    }
}

fn bench_multi(c: &mut Criterion) {
    let weights = json!({ "weights": [0.4, 0.4, -0.2], "min_count": 2 });
    let out_z = json!({ "output": "zscore" });
    for (panel, size) in panels(UNIVERSES) {
        let scores = [&panel.values, &panel.other, &panel.volatility].map(Clone::clone);
        c.bench_function(&format!("combine_columns {size} k=3"), |b| {
            b.iter(|| black_box(combine_columns(&scores, Some(&weights)).expect("combine")));
        });
        for (name, params) in [("neutralize", None), ("neutralize::zscore", Some(&out_z))] {
            c.bench_function(&format!("{name} {size} k=3"), |b| {
                b.iter(|| {
                    black_box(
                        neutralize(
                            &panel.values,
                            &panel.time_key,
                            &panel.exposures,
                            params,
                            None,
                            None,
                        )
                        .expect("neutralize"),
                    )
                });
            });
        }
    }
    for (panel, size) in panels([100, 250, 500]) {
        c.bench_function(
            &format!("neutralize::groups+weights {size} k=3 g=10"),
            |b| {
                b.iter(|| {
                    black_box(
                        neutralize(
                            &panel.values,
                            &panel.time_key,
                            &panel.exposures,
                            None,
                            Some(&panel.groups),
                            Some(&panel.volatility),
                        )
                        .expect("neutralize groups"),
                    )
                });
            },
        );
    }
}

fn bench_rolling_regression(c: &mut Criterion) {
    let w63 = window_params(HOT_WINDOW);
    for (panel, size) in panels_over(HALF_YEAR, [20, 40, 60]) {
        fixtures::check_residual_rows(&panel, &w63);
        let factors = panel.factors();
        c.bench_function(&format!("rolling_regression {size} w=63 k=3"), |b| {
            b.iter(|| {
                black_box(
                    rolling_regression(
                        &panel.values,
                        &factors,
                        &panel.entity,
                        &panel.order,
                        Some(&w63),
                    )
                    .expect("rolling regression"),
                )
            });
        });
    }
}

fn bench_panel_pipeline(c: &mut Criterion) {
    for (panel, size) in panels(ROLLING_UNIVERSES) {
        let spec = PanelTransformSpec {
            values: panel.values,
            entity: Some(panel.entity),
            order: Some(panel.order),
            time_key: Some(panel.time_key),
            operations: vec![
                PanelOperation::Timeseries {
                    name: "ret1".to_string(),
                    op: TimeSeriesOp::Returns,
                    params: None,
                    input: Some("values".to_string()),
                },
                PanelOperation::Timeseries {
                    name: "vol63".to_string(),
                    op: TimeSeriesOp::RollingStd,
                    params: Some(window_params(HOT_WINDOW)),
                    input: Some("ret1".to_string()),
                },
                cross_section_step("rank", CrossSectionalOp::Rank, Some("ret1")),
            ],
        };
        let spec_json = serde_json::to_string(&spec).expect("spec json");
        c.bench_function(&format!("panel_spec returns+std+rank {size}"), |b| {
            b.iter(|| black_box(transform_panel(&spec).expect("panel spec")));
        });
        c.bench_function(&format!("panel_json returns+std+rank {size}"), |b| {
            b.iter(|| black_box(transform_panel_json(&spec_json).expect("panel json")));
        });
    }
}

/// The rank and weights request that a Python or WASM caller sends.
fn wire(values: impl Serialize, time_key: &[String]) -> String {
    json!({ "values": values, "time_key": time_key, "operations": rank_to_weights() }).to_string()
}

/// One, two and five years of 100 names, from typed input and from JSON.
fn bench_panel_transport(c: &mut Criterion) {
    for days in [252, 504, 1260] {
        let panel = feature_panel(100, days, HOT_FACTORS, 42);
        if days == 504 {
            c.bench_function("risk_scaled_weights 100x504", |b| {
                b.iter(|| {
                    black_box(
                        risk_scaled_weights(&panel.values, &panel.time_key, &panel.volatility)
                            .unwrap(),
                    )
                });
            });
            c.bench_function("cross_section::robust_zscore 100x504", |b| {
                b.iter(|| black_box(cs(&panel, CrossSectionalOp::RobustZscore, None)));
            });
        }
        // A sell, hold or buy flag with a quarter of the names uncovered.
        let flags = [None, Some(-1), Some(0), Some(1)].repeat(25 * days);
        let flag_keys: Vec<_> = (0..days)
            .flat_map(|day| std::iter::repeat_n(day.to_string(), 100))
            .collect();
        for (name, wire) in [
            ("native", wire(&panel.values, &panel.time_key)),
            ("ties", wire(&flags, &flag_keys)),
        ] {
            let spec: PanelTransformSpec = serde_json::from_str(&wire).unwrap();
            check_two_columns(&spec);
            c.bench_function(&format!("panel_transport/{name}/{days}/typed"), |b| {
                b.iter(|| black_box(transform_panel(&spec).unwrap()));
            });
            c.bench_function(&format!("panel_transport/{name}/{days}/json"), |b| {
                b.iter(|| black_box(transform_panel_json(&wire).unwrap()));
            });
        }
    }
}

criterion_group!(
    benches,
    bench_timeseries_linear,
    bench_timeseries_rolling,
    bench_rolling_winsorize,
    bench_cross_sectional,
    bench_pairwise,
    bench_multi,
    bench_rolling_regression,
    bench_panel_pipeline,
    bench_panel_transport,
);
criterion_main!(benches);
