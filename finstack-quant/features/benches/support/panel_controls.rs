//! Host-matched inputs and offline controls. See the benchmark README.

use super::{check_cell, check_column, fixtures, number};
use criterion::Criterion;
use finstack_quant_features::{
    CrossSectionalOp, PanelTransformResult, PanelTransformSpec, risk_scaled_weights,
    transform_cross_sectional, transform_panel, transform_panel_json,
};
use serde::Deserialize;
use std::hint::black_box;

pub(super) fn checked<T>(c: &mut Criterion, case: &str, run: impl Fn() -> T, check: impl Fn(&T)) {
    let result = run();
    check(&result);
    drop(result);
    c.bench_function(case, |b| b.iter(|| black_box(run())));
}

#[derive(Deserialize)]
pub(super) struct Targets {
    pub(super) rank: Vec<Option<f64>>,
    pub(super) weights: Vec<Option<f64>>,
}

pub(super) fn native_targets(days: usize) -> Targets {
    let table: Vec<_> = include_str!("controls/ranks.txt")
        .lines()
        .enumerate()
        .map(|(key, line)| {
            let mut cells = line.split_ascii_whitespace();
            assert_eq!(cells.next().unwrap().parse::<usize>().unwrap(), key);
            (number(cells.next().unwrap()), number(cells.next().unwrap()))
        })
        .collect();
    assert_eq!(table.len(), 95);
    let ids = match days {
        252 => include_str!("controls/order.txt"),
        504 => concat!(
            include_str!("controls/order.txt"),
            include_str!("controls/order-extra.txt")
        ),
        _ => unreachable!(),
    };
    let (rank, weights) = ids
        .split_ascii_whitespace()
        .map(|id| match id {
            "-" => (None, None),
            id => {
                let (r, w) = table[id.parse::<usize>().unwrap()];
                (Some(r), Some(w))
            }
        })
        .unzip();
    Targets { rank, weights }
}

pub(super) fn check_weights(actual: &[Option<f64>], target: &[Option<f64>]) {
    assert_eq!(actual.len(), target.len());
    for (i, (&value, &expected)) in actual.iter().zip(target).enumerate() {
        check_cell(i, value, expected, 0.0);
    }
}

pub(super) fn check_panel(result: &PanelTransformResult, target: &Targets) {
    assert_eq!(result.columns.len(), 2);
    assert_eq!(result.columns[0].name, "rank");
    assert_eq!(result.columns[0].values, target.rank);
    assert_eq!(result.columns[1].name, "weights");
    check_weights(&result.columns[1].values, &target.weights);
}

// Preserve the original binary64 decimal strings, including exponent
// spelling, so the Rust JSON benchmark takes the exact host payload.
fn native_input(days: usize) -> (String, Vec<Option<f64>>) {
    let mut signals = Vec::new();
    let mut keys = Vec::new();
    let mut vol = Vec::new();
    let rows = concat!(
        include_str!("controls/native-1.txt"),
        include_str!("controls/native-2.txt"),
        include_str!("controls/native-3.txt"),
        include_str!("controls/native-4.txt"),
        include_str!("controls/native-5.txt"),
        include_str!("controls/native-6.txt"),
    );
    for row in rows.lines().take(days) {
        let (date, inputs) = row.split_once('|').unwrap();
        let (values, volatility) = inputs.split_once('|').unwrap();
        signals.push(values);
        keys.extend(std::iter::repeat_n(date, 100));
        vol.push(volatility);
    }
    assert_eq!(signals.len(), days);
    let input = format!(
        r#"{{"values":[{}],"time_key":{},"operations":[{{"family":"cross_sectional","name":"rank","op":"rank"}},{{"family":"cross_sectional","name":"weights","op":"long_short_weights","input":"rank"}}]}}"#,
        signals.join(","),
        serde_json::to_string(&keys).unwrap()
    );
    (
        input,
        serde_json::from_str(&format!("[{}]", vol.join(","))).unwrap(),
    )
}

pub(super) fn bench_host_panels(c: &mut Criterion) {
    let ties: Targets =
        serde_json::from_str(include_str!("../../tests/data/panel_transport.json")).unwrap();
    let (short, _) = native_input(252);
    let (long, volatility) = native_input(504);
    for (name, days, wire) in [
        ("native", 252, short.as_str()),
        ("native", 504, long.as_str()),
        ("ties", 252, include_str!("controls/ties-252.json")),
        ("ties", 504, include_str!("controls/ties-504.json")),
    ] {
        let spec: PanelTransformSpec = serde_json::from_str(wire).unwrap();
        let targets = if name == "native" {
            let panel = fixtures::feature_panel(100, days, 3, 42);
            assert_eq!(panel.values, spec.values);
            assert_eq!(spec.time_key.as_ref(), Some(&panel.time_key));
            assert_eq!(panel.volatility, volatility[..panel.n_rows]);
            if days == 504 {
                checked(
                    c,
                    "risk_scaled_weights 100x504",
                    || risk_scaled_weights(&panel.values, &panel.time_key, &volatility).unwrap(),
                    |v| {
                        check_column(
                            v,
                            concat!(
                                include_str!("controls/risk.txt"),
                                include_str!("controls/risk-extra.txt")
                            ),
                            4e-17,
                        )
                    },
                );
                checked(
                    c,
                    "cross_section::robust_zscore 100x504",
                    || {
                        transform_cross_sectional(
                            &panel.values,
                            &panel.time_key,
                            CrossSectionalOp::RobustZscore,
                            None,
                            None,
                        )
                        .unwrap()
                    },
                    |v| {
                        check_column(
                            v,
                            concat!(
                                include_str!("controls/robust.txt"),
                                include_str!("controls/robust-extra.txt")
                            ),
                            0.0,
                        )
                    },
                );
            }
            native_targets(days)
        } else {
            Targets {
                rank: ties.rank.repeat(days),
                weights: ties.weights.repeat(days),
            }
        };
        checked(
            c,
            &format!("panel_transport/{name}/{days}/typed"),
            || transform_panel(&spec).unwrap(),
            |v| check_panel(v, &targets),
        );
        checked(
            c,
            &format!("panel_transport/{name}/{days}/json"),
            || transform_panel_json(wire).unwrap(),
            |v| check_panel(&serde_json::from_str(v).unwrap(), &targets),
        );
    }
}
