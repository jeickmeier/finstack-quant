//! Independently specified signal outputs shared with the two host suites.
use finstack_quant_core::ErrorKind;
use finstack_quant_features::{
    CrossSectionalOp, TimeSeriesOp, risk_scaled_weights, transform_cross_sectional,
    transform_timeseries,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Case {
    id: String,
    op: String,
    x: Vec<Option<f64>>,
    keys: Option<Vec<String>>,
    vol: Option<Vec<Option<f64>>>,
    params: Option<Value>,
    y: Option<Vec<Option<f64>>>,
    error: Option<String>,
}

#[test]
fn signal_numerics() {
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let reference: Reference =
        serde_json::from_str(include_str!("../data/signal_numerics.json")).unwrap();
    for case in reference.cases {
        let keys = case.keys.unwrap_or_else(|| vec!["t".into(); case.x.len()]);
        let params = case.params.as_ref();
        let result = match case.op.as_str() {
            "risk_scaled_weights" => {
                risk_scaled_weights(&case.x, &keys, case.vol.as_ref().unwrap())
            }
            "hampel_filter" => {
                let order = ["1", "2", "3", "4"].map(str::to_owned);
                transform_timeseries(
                    &case.x,
                    &keys,
                    &order[..case.x.len()],
                    TimeSeriesOp::HampelFilter,
                    params,
                )
            }
            _ => transform_cross_sectional(
                &case.x,
                &keys,
                case.op.parse::<CrossSectionalOp>().unwrap(),
                params,
                None,
            ),
        };
        if let Some(kind) = case.error {
            assert_eq!(kind, "validation");
            assert_eq!(
                result.unwrap_err().kind(),
                ErrorKind::Validation,
                "{}",
                case.id
            );
            continue;
        }
        let actual = result.unwrap();
        let expected = case.y.unwrap();
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.into_iter().zip(expected) {
            if let (Some(a), Some(e)) = (a, e)
                && e != 0.0
                && case.op == "robust_zscore"
            {
                assert!((a - e).abs() <= 2e-15 * e.abs(), "{}: {a} vs {e}", case.id);
            } else {
                assert_eq!(a, e, "{}", case.id);
            }
        }
    }
}

#[test]
fn risk_scaled_weights_large_universe_with_exact_mean_entry_succeeds() {
    let n = 2_001;
    let keys = vec!["2025-01-02".to_string(); n];
    let values: Vec<Option<f64>> = (0..n)
        .map(|i| Some((i as f64 - 1_000.0) / 1_000.0))
        .collect();
    let vols: Vec<Option<f64>> = (0..n)
        .map(|i| Some(0.15 + 1e-4 * (i as f64 % 37.0)))
        .collect();
    let out = risk_scaled_weights(&values, &keys, &vols).expect("large symmetric universe");
    let gross: f64 = out.iter().map(|v| v.unwrap().abs()).sum();
    let net: f64 = out.iter().map(|v| v.unwrap()).sum();
    assert!((gross - 1.0).abs() <= 1e-12, "gross={gross}");
    assert!(net.abs() <= 1e-12, "net={net}");
}

#[test]
fn cap_weights_conserves_gross_on_large_balanced_universe() {
    let n_per_side = 1_000;
    let mut values = Vec::with_capacity(2 * n_per_side);
    for i in 0..n_per_side {
        let mag = 0.1 + 1e-4 * (i % 7) as f64;
        values.push(Some(mag));
        values.push(Some(-mag));
    }
    let keys = vec!["2025-01-02".to_string(); values.len()];
    let out = transform_cross_sectional(
        &values,
        &keys,
        CrossSectionalOp::CapWeights,
        Some(&serde_json::json!({ "max_abs": 0.01 })),
        None,
    )
    .expect("large cap_weights universe");
    let gross: f64 = out.iter().map(|v| v.unwrap().abs()).sum();
    assert!((gross - 1.0).abs() <= 1e-12, "gross={gross}");
}

#[test]
fn cap_weights_accepts_a_cap_at_exact_side_capacity() {
    // 0.5 / n rounds down for some n, so n * max_abs lands just below 0.5.
    let run = |n: usize, max_abs: f64| {
        let values: Vec<_> = (0..2 * n)
            .map(|i| Some(if i % 2 == 0 { 1.0 } else { -1.0 }))
            .collect();
        transform_cross_sectional(
            &values,
            &vec!["t".to_string(); 2 * n],
            CrossSectionalOp::CapWeights,
            Some(&serde_json::json!({ "max_abs": max_abs })),
            None,
        )
    };
    for n in 1..=200 {
        let cap = 0.5 / n as f64;
        let weights = run(n, cap).unwrap_or_else(|err| panic!("n={n}: {err}"));
        for (i, weight) in weights.into_iter().enumerate() {
            // Equal signals at full capacity all sit on the cap.
            let expected = if i % 2 == 0 { cap } else { -cap };
            assert!((weight.unwrap() - expected).abs() <= 1e-16, "n={n} row {i}");
        }
    }
    for n in [1, 49, 98, 200] {
        let err = run(n, 0.5 / n as f64 * (1.0 - 1e-12)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("infeasible"), "n={n}: {err}");
    }
}
