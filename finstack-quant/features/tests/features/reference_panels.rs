//! Fixed multi-column references shared with the two host suites.
use finstack_quant_core::{ErrorKind, Result};
use finstack_quant_features::combine_columns;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

type Column = Vec<Option<f64>>;

#[derive(Deserialize)]
struct Reference {
    /// Allowed gap per function, relative above one and absolute below it.
    tolerance: BTreeMap<String, f64>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    function: String,
    #[serde(default)]
    columns: Vec<Column>,
    params: Option<Value>,
    y: Option<Column>,
    error: Option<String>,
}

fn run(case: &Case) -> Result<Column> {
    let params = case.params.as_ref();
    match case.function.as_str() {
        "combine_columns" => combine_columns(&case.columns, params),
        other => panic!("no runner for {other}"),
    }
}

#[test]
fn reference_panels() {
    let reference: Reference =
        serde_json::from_str(include_str!("../data/reference_panels.json")).unwrap();
    for case in &reference.cases {
        let result = run(case);
        if let Some(kind) = &case.error {
            assert_eq!(kind, "validation");
            assert_eq!(
                result.unwrap_err().kind(),
                ErrorKind::Validation,
                "{}",
                case.id
            );
            continue;
        }
        let actual = result.unwrap_or_else(|err| panic!("{}: {err}", case.id));
        let expected = case.y.as_ref().unwrap();
        let tolerance = reference.tolerance[&case.function];
        assert_eq!(actual.len(), expected.len(), "{}", case.id);
        for (row, (&a, &e)) in actual.iter().zip(expected).enumerate() {
            match (a, e) {
                (Some(a), Some(e)) => assert!(
                    (a - e).abs() <= tolerance * e.abs().max(1.0),
                    "{} row {row}: {a} vs {e}",
                    case.id
                ),
                _ => assert_eq!(a, e, "{} row {row}", case.id),
            }
        }
    }
}
