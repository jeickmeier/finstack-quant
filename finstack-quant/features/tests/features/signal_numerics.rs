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
    // A thousand opposite thirds each side, plus an exact mean observation.
    let keys = vec!["2025-01-02".to_string(); 2_001];
    let mut values = [Some(1.0), Some(-2.0)].repeat(1_000);
    let mut vols = [Some(3.0), Some(6.0)].repeat(1_000);
    values.push(Some(0.0));
    vols.push(Some(1.0));
    let out = risk_scaled_weights(&values, &keys, &vols).expect("large symmetric universe");
    assert_eq!(out[..2_000], [Some(0.0005), Some(-0.0005)].repeat(1_000));
    assert_eq!(out[2_000..], [Some(0.0)]);
}

#[test]
fn cap_weights_conserves_gross_on_large_balanced_universe() {
    // Gross signal is 4,000. The cap is inactive on both sides.
    let values = [Some(1.0), Some(-1.0), Some(3.0), Some(-3.0)].repeat(500);
    let keys = vec!["2025-01-02".to_string(); values.len()];
    let out = transform_cross_sectional(
        &values,
        &keys,
        CrossSectionalOp::CapWeights,
        Some(&serde_json::json!({ "max_abs": 0.01 })),
        None,
    )
    .expect("large cap_weights universe");
    let block = [Some(0.00025), Some(-0.00025), Some(0.00075), Some(-0.00075)];
    assert_eq!(out, block.repeat(500));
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
    // Offline rational targets, with the original 200 binary64 inputs.
    let cases: Vec<(usize, f64, f64, f64)> =
        serde_json::from_str(include_str!("../data/capacity.json")).unwrap();
    assert_eq!(cases.len(), 200);
    for (count, (n, cap, positive, negative)) in (1..=200).zip(cases) {
        assert_eq!(n, count);
        let weights = run(n, cap).unwrap_or_else(|err| panic!("n={n}: {err}"));
        assert_eq!(weights.len(), 2 * n);
        for (i, weight) in weights.into_iter().enumerate() {
            // Equal signals at full capacity all sit on the cap.
            let expected = if i % 2 == 0 { positive } else { negative };
            assert!((weight.unwrap() - expected).abs() <= 1e-16, "n={n} row {i}");
        }
    }
    for (n, insufficient) in [
        (1, 0.49999999999999994),
        (49, 0.010204081632653059),
        (98, 0.005102040816326529),
        (200, 0.0024999999999999996),
    ] {
        let err = run(n, insufficient).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("infeasible"), "n={n}: {err}");
    }
}

#[test]
fn risk_scaled_weights_rejects_unresolved_center_before_reconstruction() {
    // See partition_sweep::exact_precision_rejection. The first 1,466
    // reciprocals have a reduced 65,555-bit denominator, beyond 65,536.
    let vol: Vec<_> = (0..1467)
        .map(|i| Some(4_503_599_627_370_495.0 - 2.0 * f64::from(i)))
        .collect();
    let err =
        risk_scaled_weights(&vec![Some(1.0); 1467], &vec!["t".to_owned(); 1467], &vol).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(
        err.to_string()
            .contains("exact centering exceeds precision budget")
    );
}

#[test]
fn large_uneven_books_pass_production_conservation_checks() {
    // Retain varied-denominator and varied-magnitude admission controls.
    // The independent per-row reference portfolios above check the weights.
    let values: Vec<_> = (-1000..=1000)
        .map(|i| Some(f64::from(i) / 1000.0))
        .collect();
    let vols: Vec<_> = (0..2001)
        .map(|i| Some(0.15 + 1e-4 * f64::from(i % 37)))
        .collect();
    let keys = vec!["t".to_owned(); 2001];
    let risk = risk_scaled_weights(&values, &keys, &vols).unwrap();
    assert_eq!(risk.len(), 2001);
    // Exact binary64-rational references and absolute budgets in data/README.md.
    for (i, expected) in [
        (0, -0.0010108467418592875),
        (37, -0.0009734432648884236),
        (1000, 5.8041137030618816e-08),
        (1999, 0.001009279105307572),
        (2000, 0.0010096167458603842),
    ] {
        assert!((risk[i].unwrap() - expected).abs() <= 2e-18, "row {i}");
    }
    let book: Vec<_> = (0..1000)
        .flat_map(|i| {
            let x = 0.1 + 1e-4 * f64::from(i % 7);
            [Some(x), Some(-x)]
        })
        .collect();
    let output = transform_cross_sectional(
        &book,
        &keys[..2000],
        CrossSectionalOp::CapWeights,
        Some(&serde_json::json!({ "max_abs": 0.01 })),
        None,
    )
    .unwrap();
    assert_eq!(output.len(), 2000);
    for (i, expected) in [
        (0, 0.0004985059775851772),
        (1, -0.0004985059775851772),
        (12, 0.0005014970134506883),
        (13, -0.0005014970134506883),
        (1999, -0.0005009985074731031),
    ] {
        assert!((output[i].unwrap() - expected).abs() <= 1e-18, "row {i}");
    }
}
