//! Cross-sectional transforms of 95 names against exact rational arithmetic.

use finstack_quant_features::{CrossSectionalOp, risk_scaled_weights, transform_cross_sectional};
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    signals: Vec<Option<f64>>,
    volatilities: Vec<Option<f64>>,
    weights: Vec<Option<f64>>,
    robust_zscore: Vec<Option<f64>>,
}

impl Case {
    /// The date of every name.
    fn dates(&self) -> Vec<String> {
        vec![self.id.clone(); self.signals.len()]
    }
}

fn load() -> GoldenSuite<Case> {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("features/cross_section.json")).expect("golden suite");
    assert_eq!(suite.cases.len(), 2);
    suite
}

fn bound(suite: &GoldenSuite<Case>, name: &str) -> f64 {
    suite.meta.extra["tolerance"][name]
        .as_f64()
        .expect("recorded tolerance")
}

fn assert_close(actual: &[Option<f64>], expected: &[Option<f64>], bound: f64, id: &str) {
    assert_eq!(actual.len(), expected.len(), "{id}");
    for (name, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        match (actual, expected) {
            (Some(actual), Some(expected)) => assert!(
                (actual - expected).abs() <= bound,
                "{id} name {name}: got {actual}, expected {expected} within {bound}"
            ),
            _ => assert_eq!(actual, expected, "{id} name {name}"),
        }
    }
}

#[test]
fn risk_scaled_weights_match_exact_fractions() {
    let suite = load();
    for case in &suite.cases {
        let actual =
            risk_scaled_weights(&case.signals, &case.dates(), &case.volatilities).expect("weights");
        assert_close(&actual, &case.weights, bound(&suite, "weights"), &case.id);
    }
}

#[test]
fn robust_zscores_match_exact_medians() {
    let suite = load();
    for case in &suite.cases {
        let actual = transform_cross_sectional(
            &case.signals,
            &case.dates(),
            CrossSectionalOp::RobustZscore,
            None,
            None,
        )
        .expect("robust z-scores");
        assert_close(
            &actual,
            &case.robust_zscore,
            bound(&suite, "robust_zscore"),
            &case.id,
        );
    }
}
