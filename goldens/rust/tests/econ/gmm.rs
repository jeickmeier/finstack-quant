//! Linear GMM checks against direct moment calculations on original samples.

use finstack_quant_econ::{GmmSpec, gmm};

#[test]
fn external_moments_and_robust_sandwich_match_linearmodels() {
    #[derive(serde::Deserialize)]
    struct Case {
        spec: GmmSpec,
        x: Vec<f64>,
        instruments: Vec<f64>,
        y: Vec<f64>,
        beta: Vec<f64>,
        residuals: Vec<f64>,
        covariance: Vec<Vec<f64>>,
        objective: f64,
        hansen: Option<[f64; 2]>,
    }
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Case>(include_str!(
        "../../../data/econ/gmm.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 3);
    let abs = suite.meta.extra["abs_tolerance"].as_f64().unwrap();
    let rel = suite.meta.extra["rel_tolerance"].as_f64().unwrap();
    let check = |a: f64, b: f64| assert!((a - b).abs() <= abs + rel * b.abs(), "{a} != {b}");
    for c in suite.cases {
        let fit = gmm(&c.x, &c.y, &c.instruments, &c.spec).unwrap();
        assert_eq!(fit.names, ["intercept", "x", "d"]);
        assert_eq!(fit.instruments, ["intercept", "x", "z", "w"]);
        assert_eq!((fit.rank, fit.df), (3, 1));
        check(fit.objective, c.objective);
        for (i, &b) in c.beta.iter().enumerate() {
            check(fit.coefficients[i], b);
            for (j, &v) in c.covariance[i].iter().enumerate() {
                check(fit.covariance[i][j], v);
            }
        }
        for (i, &v) in c.residuals.iter().enumerate() {
            check(fit.residuals[i], v);
        }
        if let Some([j, p]) = c.hansen {
            check(fit.hansen_j.unwrap(), j);
            check(fit.p_value.unwrap(), p);
        } else {
            assert!(fit.unavailable.is_some());
            assert_eq!((fit.hansen_j, fit.p_value), (None, None));
        }
    }
}
