//! Fixed analytical columns shared by the Rust, Python and WASM public APIs.
use finstack_quant_core::ErrorKind;
use finstack_quant_features::{
    neutralize, risk_scaled_weights, transform_cross_sectional, transform_timeseries,
    transform_timeseries_pairwise,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Reference {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    op: String,
    x: Vec<Option<f64>>,
    keys: Option<Vec<String>>,
    order: Option<Vec<String>>,
    other: Option<Vec<Option<f64>>>,
    exposures: Option<Vec<Vec<Option<f64>>>>,
    vol: Option<Vec<Option<f64>>>,
    #[serde(default)]
    cross: bool,
    params: Option<Value>,
    y: Option<Vec<Option<f64>>>,
    #[serde(default)]
    rtol: f64,
    error: Option<String>,
}

#[test]
fn estimator_contract() {
    check_reference(include_str!("../data/estimator_contract.json"));
}

#[test]
fn ewma_contract() {
    check_reference(include_str!("../data/ewma_contract.json"));
}

fn check_reference(data: &str) {
    let reference: Reference = serde_json::from_str(data).unwrap();
    for case in reference.cases {
        let keys = case.keys.unwrap_or_else(|| vec!["a".into(); case.x.len()]);
        let order = case.order.unwrap_or_else(|| vec!["t".into(); case.x.len()]);
        let params = case.params.as_ref();
        let result = if case.op == "risk_scaled_weights" {
            risk_scaled_weights(&case.x, &keys, case.vol.as_ref().unwrap())
        } else if case.op == "neutralize" {
            neutralize(&case.x, &keys, &case.exposures.unwrap(), params, None, None)
        } else if let Some(other) = case.other {
            transform_timeseries_pairwise(
                &case.x,
                &other,
                &keys,
                &order,
                case.op.parse().unwrap(),
                params,
            )
        } else if case.cross {
            transform_cross_sectional(&case.x, &keys, case.op.parse().unwrap(), params, None)
        } else {
            transform_timeseries(&case.x, &keys, &order, case.op.parse().unwrap(), params)
        };
        if let Some(message) = case.error {
            let err = result.expect_err(&case.id);
            assert_eq!(err.kind(), ErrorKind::Validation, "{}", case.id);
            assert!(err.to_string().contains(&message), "{}: {err}", case.id);
            continue;
        }
        let actual = result.unwrap_or_else(|e| panic!("{}: {e}", case.id));
        let expected = case.y.unwrap();
        assert_eq!(actual.len(), expected.len(), "{}", case.id);
        for (a, e) in actual.into_iter().zip(expected) {
            match (a, e) {
                (Some(a), Some(e)) => assert!(
                    (a - e).abs() <= case.rtol * e.abs(),
                    "{}: {a} vs {e}",
                    case.id
                ),
                _ => assert_eq!(a, e, "{}", case.id),
            }
        }
    }
}
