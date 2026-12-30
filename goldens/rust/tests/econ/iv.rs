//! Analytic IV examples with orthogonal contrasts and known structural errors.

use finstack_quant_econ::{IvSpec, anderson_rubin, iv};

#[test]
fn external_iv_and_explicit_dummy_panel_match_linearmodels() {
    #[derive(serde::Deserialize)]
    struct Case {
        spec: IvSpec,
        controls: Vec<f64>,
        instruments: Vec<f64>,
        treatment: Vec<f64>,
        y: Vec<f64>,
        null: f64,
        beta: Vec<f64>,
        residuals: Vec<f64>,
        covariance: Vec<Vec<f64>>,
        partial: f64,
        first: [f64; 2],
        ar: [f64; 2],
    }
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Case>(include_str!(
        "../../../data/econ/iv.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 4);
    let abs = suite.meta.extra["abs_tolerance"].as_f64().unwrap();
    let rel = suite.meta.extra["rel_tolerance"].as_f64().unwrap();
    let check = |a: f64, b: f64| assert!((a - b).abs() <= abs + rel * b.abs(), "{a} != {b}");
    for c in suite.cases {
        let result = iv(&c.controls, &c.y, &c.treatment, &c.instruments, &c.spec).unwrap();
        let ar = anderson_rubin(
            &c.controls,
            &c.y,
            &c.treatment,
            &c.instruments,
            &c.spec,
            c.null,
        )
        .unwrap();
        assert_eq!(result.fit.coefficients.len(), c.beta.len());
        assert_eq!(result.fit.rows, (0..c.y.len()).collect::<Vec<_>>());
        for (i, &b) in c.beta.iter().enumerate() {
            check(result.fit.coefficients[i], b);
            for (j, &v) in c.covariance[i].iter().enumerate() {
                check(result.fit.covariance[i][j], v);
            }
        }
        for (i, &v) in c.residuals.iter().enumerate() {
            check(result.fit.residuals[i], v);
        }
        check(result.partial_r_squared, c.partial);
        for (test, [statistic, p]) in [(result.first_stage, c.first), (ar, c.ar)] {
            assert_eq!(test.df, 2);
            check(test.statistic.unwrap(), statistic);
            let actual = test.p_value.unwrap();
            if p == 0.0 {
                assert_eq!(actual, 0.0);
            } else {
                // Compare raw tail probabilities with the declared relative budget.
                assert!((actual - p).abs() <= rel * p, "{actual} != {p}");
            }
        }
    }
}
