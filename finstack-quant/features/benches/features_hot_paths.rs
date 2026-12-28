//! Criterion benchmarks for `finstack-quant-features` hot paths.
//!
//! Absolute cost of each public entry point at one representative panel
//! (100 names × 252 days). Building-block functions that are `pub(crate)`
//! are not measured directly.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/fixtures.rs"]
mod fixtures;

#[path = "support/panel_controls.rs"]
mod panel_controls;
use panel_controls::{bench_host_panels, check_panel, check_weights, checked, native_targets};

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_features::{
    CrossSectionalOp, PairwiseOp, PanelOperation, PanelTransformSpec, TimeSeriesOp,
    combine_columns, neutralize, risk_scaled_weights, rolling_regression,
    transform_cross_sectional, transform_panel, transform_panel_json, transform_timeseries,
    transform_timeseries_pairwise,
};
use fixtures::{FeaturePanel, HOT_WINDOW, hot_panel, span_params, window_params};
use serde_json::{Value, json};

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

fn bench_timeseries_linear(c: &mut Criterion) {
    let panel = hot_panel();
    let span = span_params(20.0);

    c.bench_function("timeseries::returns 100x252", |b| {
        b.iter(|| black_box(ts(&panel, &panel.values, TimeSeriesOp::Returns, None)));
    });
    c.bench_function("timeseries::log_returns 100x252", |b| {
        b.iter(|| black_box(ts(&panel, &panel.values, TimeSeriesOp::LogReturns, None)));
    });
    c.bench_function("timeseries::lag 100x252", |b| {
        b.iter(|| black_box(ts(&panel, &panel.values, TimeSeriesOp::Lag, None)));
    });
    c.bench_function("timeseries::drawdown 100x252", |b| {
        b.iter(|| black_box(ts(&panel, &panel.levels, TimeSeriesOp::Drawdown, None)));
    });
    c.bench_function("timeseries::ewma_mean 100x252 span=20", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::EwmaMean,
                Some(&span),
            ))
        });
    });
    c.bench_function("timeseries::ewma_zscore 100x252 span=20", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::EwmaZscore,
                Some(&span),
            ))
        });
    });
}

fn bench_timeseries_rolling(c: &mut Criterion) {
    let panel = hot_panel();
    let w21 = window_params(21);
    let w63 = window_params(HOT_WINDOW);

    c.bench_function("timeseries::rolling_mean 100x252 w=21", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingMean,
                Some(&w21),
            ))
        });
    });
    c.bench_function("timeseries::rolling_mean 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingMean,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::rolling_std 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingStd,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::rolling_zscore 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingZscore,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::rolling_min 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingMin,
                Some(&w63),
            ))
        });
    });
}

fn bench_timeseries_advanced(c: &mut Criterion) {
    let panel = hot_panel();
    let w63 = window_params(HOT_WINDOW);
    let quantile = json!({ "window": HOT_WINDOW, "min_periods": HOT_WINDOW, "quantile": 0.5 });
    let winsor = json!({
        "window": HOT_WINDOW,
        "min_periods": HOT_WINDOW,
        "lower": 0.01,
        "upper": 0.99
    });
    let decay = json!({ "window": HOT_WINDOW, "half_life": 21.0 });

    c.bench_function("timeseries::rolling_rank 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingRank,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::rolling_quantile 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingQuantile,
                Some(&quantile),
            ))
        });
    });
    c.bench_function("timeseries::rolling_skew 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingSkew,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::rolling_sharpe 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingSharpe,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::rolling_winsorize 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingWinsorize,
                Some(&winsor),
            ))
        });
    });
    c.bench_function("timeseries::rolling_robust_zscore 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::RollingRobustZscore,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::hampel_filter 100x252 w=63", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::HampelFilter,
                Some(&w63),
            ))
        });
    });
    c.bench_function("timeseries::exp_decay_weights 100x252 w=63 hl=21", |b| {
        b.iter(|| {
            black_box(ts(
                &panel,
                &panel.values,
                TimeSeriesOp::ExponentialDecayWeights,
                Some(&decay),
            ))
        });
    });
}

// Independent binary64 targets for every name and day. See benches/README.md.
fn number(hex: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(hex, 16).expect("binary64 control"))
}

fn check_cell(row: usize, actual: Option<f64>, target: Option<f64>, abs: f64) {
    match (actual, target) {
        (Some(x), Some(y)) if y != 0.0 => {
            assert!(
                x != 0.0 && x.is_sign_negative() == y.is_sign_negative(),
                "lost sign at {row}"
            );
            assert!(
                (x - y).abs() <= abs.max(8e-15 * y.abs()),
                "row {row}: {x} vs {y}"
            );
        }
        _ => assert_eq!(actual, target, "row {row}"),
    }
}

fn check_column(actual: &[Option<f64>], targets: &str, abs: f64) {
    let mut cells = targets.split_ascii_whitespace();
    for (row, &x) in actual.iter().enumerate() {
        let cell = cells.next().expect("complete reference");
        check_cell(row, x, (cell != "-").then(|| number(cell)), abs);
    }
    assert!(cells.next().is_none());
}

fn bench_cross_sectional(c: &mut Criterion) {
    let panel = hot_panel();
    let winsor = json!({ "lower": 0.01, "upper": 0.99 });

    c.bench_function("cross_section::zscore 100x252", |b| {
        b.iter(|| black_box(cs(&panel, CrossSectionalOp::Zscore, None)));
    });
    let targets = native_targets(252);
    checked(
        c,
        "cross_section::rank 100x252",
        || cs(&panel, CrossSectionalOp::Rank, None),
        |values| assert_eq!(values, &targets.rank),
    );
    checked(
        c,
        "cross_section::weights_from_rank 100x252",
        || {
            transform_cross_sectional(
                &targets.rank,
                &panel.time_key,
                CrossSectionalOp::LongShortWeights,
                None,
                None,
            )
            .unwrap()
        },
        |values| check_weights(values, &targets.weights),
    );
    c.bench_function("cross_section::winsorize 100x252", |b| {
        b.iter(|| black_box(cs(&panel, CrossSectionalOp::Winsorize, Some(&winsor))));
    });
    checked(
        c,
        "cross_section::robust_zscore 100x252",
        || cs(&panel, CrossSectionalOp::RobustZscore, None),
        |values| check_column(values, include_str!("support/controls/robust.txt"), 0.0),
    );
    c.bench_function("cross_section::long_short_weights 100x252", |b| {
        b.iter(|| black_box(cs(&panel, CrossSectionalOp::LongShortWeights, None)));
    });
    c.bench_function("cross_section::normal_score 100x252", |b| {
        b.iter(|| black_box(cs(&panel, CrossSectionalOp::NormalScoreTransform, None)));
    });
}

fn bench_multi(c: &mut Criterion) {
    let panel = hot_panel();
    let w63 = window_params(HOT_WINDOW);

    c.bench_function("pairwise::rolling_corr 100x252 w=63", |b| {
        b.iter(|| {
            black_box(
                transform_timeseries_pairwise(
                    &panel.values,
                    &panel.other,
                    &panel.entity,
                    &panel.order,
                    PairwiseOp::RollingCorr,
                    Some(&w63),
                )
                .expect("corr"),
            )
        });
    });
    let span_63 = span_params(63.0);
    c.bench_function("pairwise::ewma_corr 100x252 span=63", |b| {
        b.iter(|| {
            black_box(
                transform_timeseries_pairwise(
                    &panel.values,
                    &panel.other,
                    &panel.entity,
                    &panel.order,
                    PairwiseOp::EwmaCorr,
                    Some(&span_63),
                )
                .expect("ewma corr"),
            )
        });
    });
    c.bench_function("pairwise::rolling_beta 100x252 w=63", |b| {
        b.iter(|| {
            black_box(
                transform_timeseries_pairwise(
                    &panel.values,
                    &panel.other,
                    &panel.entity,
                    &panel.order,
                    PairwiseOp::RollingBeta,
                    Some(&w63),
                )
                .expect("beta"),
            )
        });
    });
    c.bench_function("grouped::zscore 100x252 g=10", |b| {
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
    let scores = [&panel.values, &panel.other, &panel.volatility].map(Clone::clone);
    let weights = json!({ "weights": [0.4, 0.4, -0.2], "min_count": 2 });
    c.bench_function("combine_columns 100x252 k=3", |b| {
        b.iter(|| black_box(combine_columns(&scores, Some(&weights)).expect("combine")));
    });
    c.bench_function("neutralize 100x252 k=3", |b| {
        b.iter(|| {
            black_box(
                neutralize(
                    &panel.values,
                    &panel.time_key,
                    &panel.exposures,
                    None,
                    None,
                    None,
                )
                .expect("neutralize"),
            )
        });
    });
    c.bench_function("neutralize::groups+weights 100x252 k=3 g=10", |b| {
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
    });
    c.bench_function("neutralize::zscore 100x252 k=3", |b| {
        let out_z = json!({ "output": "zscore" });
        b.iter(|| {
            black_box(
                neutralize(
                    &panel.values,
                    &panel.time_key,
                    &panel.exposures,
                    Some(&out_z),
                    None,
                    None,
                )
                .expect("naz"),
            )
        });
    });
    fixtures::check_residuals(
        &panel,
        &w63,
        [(6200, -0.008362696740622198), (6300, 0.0137951633374099)],
    );
    let factors = panel.factors();
    c.bench_function("rolling_regression 100x252 w=63 k=3", |b| {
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
    let rank_weights_spec = PanelTransformSpec {
        values: panel.values.clone(),
        entity: None,
        order: None,
        time_key: Some(panel.time_key.clone()),
        operations: vec![
            PanelOperation::CrossSectional {
                name: "rank".to_string(),
                op: CrossSectionalOp::Rank,
                params: None,
                input: None,
            },
            PanelOperation::CrossSectional {
                name: "weights".to_string(),
                op: CrossSectionalOp::LongShortWeights,
                params: None,
                input: Some("rank".to_string()),
            },
        ],
    };
    let targets = native_targets(252);
    checked(
        c,
        "panel::rank_to_weights 100x252",
        || transform_panel(&rank_weights_spec).expect("rtw"),
        |output| check_panel(output, &targets),
    );
    checked(
        c,
        "risk_scaled_weights 100x252",
        || {
            risk_scaled_weights(&panel.values, &panel.time_key, &panel.volatility)
                .expect("risk weights")
        },
        |values| check_column(values, include_str!("support/controls/risk.txt"), 4e-17),
    );
    c.bench_function("cross_sectional winsorize 100x252", |b| {
        b.iter(|| {
            black_box(
                transform_cross_sectional(
                    &panel.values,
                    &panel.time_key,
                    CrossSectionalOp::Winsorize,
                    None,
                    None,
                )
                .expect("clean"),
            )
        });
    });
    c.bench_function("cross_sectional zscore 100x252", |b| {
        b.iter(|| {
            black_box(
                transform_cross_sectional(
                    &panel.values,
                    &panel.time_key,
                    CrossSectionalOp::Zscore,
                    None,
                    None,
                )
                .expect("norm"),
            )
        });
    });
}

fn bench_panel_pipeline(c: &mut Criterion) {
    let panel = hot_panel();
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
            PanelOperation::CrossSectional {
                name: "rank".to_string(),
                op: CrossSectionalOp::Rank,
                params: None,
                input: Some("ret1".to_string()),
            },
        ],
    };
    let spec_json = serde_json::to_string(&spec).expect("spec json");

    c.bench_function("panel_spec returns+std+rank 100x252", |b| {
        b.iter(|| black_box(transform_panel(&spec).expect("panel spec")));
    });
    c.bench_function("panel_json returns+std+rank 100x252", |b| {
        b.iter(|| black_box(transform_panel_json(&spec_json).expect("panel json")));
    });
}

// Each case contains the fixed target used by all three host suites.
// Decode the references before timing any arithmetic.
fn bench_signal_numerics(c: &mut Criterion) {
    let data: Value =
        serde_json::from_str(include_str!("../tests/data/signal_numerics.json")).unwrap();
    for case in data["cases"].as_array().unwrap() {
        let op = case["op"].as_str().unwrap();
        let x: Vec<Option<f64>> = serde_json::from_value(case["x"].clone()).unwrap();
        let y: Option<Vec<Option<f64>>> = serde_json::from_value(case["y"].clone()).unwrap();
        let vol: Option<Vec<Option<f64>>> = serde_json::from_value(case["vol"].clone()).unwrap();
        let keys = case
            .get("keys")
            .map(|v| serde_json::from_value(v.clone()).unwrap())
            .unwrap_or_else(|| vec![String::from("d"); x.len()]);
        let order = ["1", "2", "3", "4"].map(str::to_owned);
        let params = case.get("params");
        let run = || match op {
            "risk_scaled_weights" => risk_scaled_weights(&x, &keys, vol.as_ref().unwrap()),
            "hampel_filter" => transform_timeseries(
                &x,
                &keys,
                &order[..x.len()],
                TimeSeriesOp::HampelFilter,
                params,
            ),
            "robust_zscore" => {
                transform_cross_sectional(&x, &keys, CrossSectionalOp::RobustZscore, params, None)
            }
            "cap_weights" => {
                transform_cross_sectional(&x, &keys, CrossSectionalOp::CapWeights, params, None)
            }
            _ => unreachable!(),
        };
        let id = format!("{op}/{}", case["id"].as_str().unwrap());
        if case.get("error").is_some() {
            assert_eq!(case["error"], "validation");
            checked(c, &id, run, |raw| {
                assert_eq!(
                    raw.as_ref().unwrap_err().kind(),
                    finstack_quant_core::ErrorKind::Validation
                );
            });
        } else {
            let y = y.expect("accepted case must have targets");
            checked(
                c,
                &id,
                || run().unwrap(),
                |result| {
                    assert_eq!(result.len(), y.len());
                    for (&actual, &expected) in result.iter().zip(&y) {
                        if let (Some(a), Some(e)) = (actual, expected)
                            && e != 0.0
                            && op == "robust_zscore"
                        {
                            assert!((a - e).abs() <= 2e-15 * e.abs());
                        } else {
                            assert_eq!(actual, expected);
                        }
                    }
                },
            );
        }
    }
}

criterion_group!(
    benches,
    bench_signal_numerics,
    bench_timeseries_linear,
    bench_timeseries_rolling,
    bench_timeseries_advanced,
    bench_cross_sectional,
    bench_multi,
    bench_panel_pipeline,
    bench_host_panels,
);
criterion_main!(benches);
