//! Fixed cross-host inputs and targets, documented under ../data.
use finstack_quant_core::{
    ErrorKind,
    schema::{ValidatorCache, bundle},
};
use finstack_quant_features::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[test]
fn grouped_operations_and_named_rank_pipeline() {
    #[derive(Deserialize)]
    struct Case {
        id: String,
        values: Vec<Option<f64>>,
        grouped: std::collections::BTreeMap<String, Vec<Option<f64>>>,
        rank: Vec<Option<f64>>,
        weights: Vec<Option<f64>>,
    }
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../data/grouped_projection.json")).unwrap();
    let time = vec!["t1".to_owned(); 4];
    let groups = ["g1", "g2", "g1", "g2"].map(str::to_owned);
    let mut seen = BTreeSet::new();
    let mut inputs = BTreeSet::new();
    let mut grouped = 0;
    for case in cases {
        assert!(seen.insert(case.id.clone()));
        assert_eq!(case.values.len(), 4);
        assert!(
            case.values
                .iter()
                .all(|x| matches!(x, None | Some(-1.0 | 0.0 | 1.0)))
        );
        assert!(inputs.insert(serde_json::to_string(&case.values).unwrap()));
        for op in [
            CrossSectionalOp::Rank,
            CrossSectionalOp::PercentileRank,
            CrossSectionalOp::Demean,
            CrossSectionalOp::Zscore,
            CrossSectionalOp::MinmaxScale,
            CrossSectionalOp::QuantileBucket,
        ] {
            let params = (op == CrossSectionalOp::QuantileBucket).then(|| json!({"buckets":2}));
            let result =
                transform_cross_sectional(&case.values, &time, op, params.as_ref(), Some(&groups))
                    .unwrap();
            assert_eq!(result, case.grouped[&op.name()], "{} {op:?}", case.id);
            grouped += 1;
        }
        let result = transform_panel(&PanelTransformSpec {
            values: case.values,
            time_key: Some(time.clone()),
            entity: None,
            order: None,
            operations: vec![
                PanelOperation::CrossSectional {
                    name: "rank".into(),
                    op: CrossSectionalOp::Rank,
                    params: None,
                    input: None,
                },
                PanelOperation::CrossSectional {
                    name: "weights".into(),
                    op: CrossSectionalOp::LongShortWeights,
                    params: None,
                    input: Some("rank".into()),
                },
            ],
        })
        .unwrap();
        let [rank, weights] = result.get_columns() else {
            unreachable!()
        };
        assert_eq!(rank.name, "rank");
        assert_eq!(rank.values, case.rank, "{}", case.id);
        assert_eq!(weights.name, "weights");
        assert_eq!(weights.values.len(), 4);
        assert_eq!(case.weights.len(), 4);
        for (value, expected) in weights.values.iter().zip(case.weights) {
            if let (Some(v), Some(e)) = (value, expected)
                && e != 0.0
            {
                assert!((v - e).abs() <= 2e-15 * e.abs(), "{}: {v} != {e}", case.id);
            } else {
                assert_eq!(*value, expected, "{}", case.id);
            }
        }
    }
    assert_eq!(grouped, 1536);
    assert_eq!(seen.len(), 256);
}

#[test]
fn weights_of_a_ranked_panel_and_of_risk_scaled_signals() {
    let spec: PanelTransformSpec = serde_json::from_value(json!({
        "values": [1, 2, 3, 4],
        "time_key": ["a", "a", "b", "b"],
        "operations": [
            {"family": "cross_sectional", "name": "rank", "op": "rank"},
            {"family": "cross_sectional", "name": "weights", "op": "long_short_weights", "input": "rank"},
        ],
    }))
    .unwrap();
    assert_eq!(
        transform_panel(&spec)
            .unwrap()
            .get_column("weights")
            .unwrap(),
        [-0.5, 0.5, -0.5, 0.5].map(Some)
    );
    let weights = risk_scaled_weights(
        &[Some(1.), Some(2.), None, Some(-1.)],
        &["a", "a", "b", "b"].map(str::to_owned),
        &[Some(1.); 4],
    )
    .unwrap();
    assert_eq!(weights, [Some(-0.5), Some(0.5), None, Some(0.0)]);
}

#[test]
fn finite_observation_lags_match_the_shared_five_date_corpus() {
    #[derive(Deserialize)]
    struct Case {
        id: String,
        lag: u32,
        ids: Vec<String>,
        values: Vec<Option<f64>>,
        observation: Vec<Option<f64>>,
        calendar: Vec<Option<f64>>,
    }
    let cases: Vec<Case> = serde_json::from_str(include_str!(
        "../../../test-utils/data/five_period_lags.json"
    ))
    .unwrap();
    let mut seen = BTreeSet::new();
    let mut inputs = BTreeSet::new();
    let mut differences = 0;
    for case in cases {
        assert!(seen.insert(case.id.clone()));
        assert!(
            inputs.insert(serde_json::to_string(&(&case.ids, &case.values, case.lag)).unwrap())
        );
        let actual = transform_timeseries(
            &case.values,
            &vec!["A".into(); case.values.len()],
            &case.ids,
            TimeSeriesOp::Lag,
            Some(&json!({"periods":case.lag})),
        )
        .unwrap();
        assert_eq!(actual, case.observation, "{}: {:?}", case.id, case.ids);
        if case.observation != case.calendar {
            differences += 1;
        }
    }
    assert_eq!(seen.len(), 484);
    assert_eq!(differences, 247);
}

#[test]
fn panel_admission_matches_registered_bundled_and_execution_contracts() {
    #[derive(Deserialize)]
    struct Case {
        id: String,
        spec: Value,
        schema: bool,
        valid: bool,
        expected: Option<Vec<Option<f64>>>,
    }
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../data/panel_admission.json")).unwrap();
    let cache = ValidatorCache::new(schema::ARTIFACTS);
    let artifact = schema::ARTIFACTS
        .iter()
        .find(|a| a.type_name() == "PanelTransformSpec")
        .unwrap();
    let registered = cache.validator(artifact.id).unwrap().unwrap();
    let document = cache.document(artifact.id).unwrap().unwrap();
    let bundled = bundle(document, &|_| None).unwrap();
    let bundled = cache.build_validator(&bundled).unwrap();
    assert_eq!(cases.len(), 106);
    let mut seen = BTreeSet::new();
    for case in cases {
        assert!(seen.insert(case.id.clone()));
        for validator in [registered, &bundled] {
            assert_eq!(
                validator.is_valid(&case.spec),
                case.schema,
                "{}: {:?}",
                case.id,
                validator.validate(&case.spec)
            );
        }
        let result = transform_panel_json(&case.spec.to_string());
        if case.valid {
            let output: PanelTransformResult = serde_json::from_str(&result.unwrap()).unwrap();
            // Wiring check only. The independent column below is the numerical target.
            let typed: PanelTransformSpec = serde_json::from_value(case.spec).unwrap();
            assert_eq!(transform_panel(&typed).unwrap(), output, "{}", case.id);
            let expected = case.expected.unwrap();
            if expected.is_empty() {
                assert!(output.get_columns().is_empty());
            } else {
                assert_eq!(output.get_columns().len(), 1);
                assert_eq!(output.get_columns()[0].name, "y");
                if matches!(case.id.as_str(), "ewma_vol-valid" | "ewma_zscore-valid") {
                    // Continuous outputs formed by square roots, hypot and division.
                    let values = &output.get_columns()[0].values;
                    assert_eq!(values.len(), 2);
                    assert_eq!(values[0], None);
                    let target = expected[1].unwrap();
                    assert!(
                        (values[1].unwrap() - target).abs() <= 2e-15 * target.abs(),
                        "{}",
                        case.id
                    );
                } else {
                    assert_eq!(output.get_columns()[0].values, expected, "{}", case.id);
                }
            }
        } else {
            let typed = serde_json::from_value::<PanelTransformSpec>(case.spec);
            if matches!(case.id.as_str(), "lag-null" | "quantile_bucket-null") {
                assert!(typed.unwrap_err().to_string().contains("not null"));
            } else {
                assert_eq!(
                    transform_panel(&typed.unwrap()).unwrap_err().kind(),
                    ErrorKind::Validation,
                    "{}",
                    case.id
                );
            }
            assert_eq!(
                result.unwrap_err().kind(),
                ErrorKind::Validation,
                "{}",
                case.id
            );
        }
    }
}

#[test]
fn typed_null_params_are_invalid_in_both_families() {
    for op in [
        PanelOperation::Timeseries {
            name: "y".into(),
            op: TimeSeriesOp::Lag,
            params: Some(Value::Null),
            input: None,
        },
        PanelOperation::CrossSectional {
            name: "y".into(),
            op: CrossSectionalOp::Rank,
            params: Some(Value::Null),
            input: None,
        },
    ] {
        let spec = PanelTransformSpec {
            values: vec![Some(1.)],
            entity: Some(vec!["a".into()]),
            order: Some(vec!["1".into()]),
            time_key: Some(vec!["t1".into()]),
            operations: vec![op],
        };
        assert_eq!(
            transform_panel(&spec).unwrap_err().kind(),
            ErrorKind::Validation
        );
    }
}
