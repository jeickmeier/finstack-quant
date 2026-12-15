//! Linear GMM checks against direct moment calculations on original samples.

use finstack_quant_core::ErrorKind;
use finstack_quant_econ::{Covariance, GmmSpec, GmmWeighting, IvSpec, gmm, iv};

fn spec(weighting: GmmWeighting) -> GmmSpec {
    GmmSpec {
        names: vec!["d".into()],
        instruments: vec!["z".into()],
        intercept: true,
        weighting,
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 * (1.0 + expected.abs()),
        "{actual} != {expected}"
    );
}

#[test]
fn exactly_identified_mean_is_invariant_to_weight_and_has_no_j_test() {
    for weighting in [
        GmmWeighting::Identity,
        GmmWeighting::TwoStage,
        GmmWeighting::TwoStep,
    ] {
        let design = GmmSpec {
            names: vec![],
            instruments: vec![],
            intercept: true,
            weighting,
        };
        let fit = gmm(&[], &[1., 2., 6.], &[], &design).unwrap();
        assert_eq!(fit.names, ["intercept"]);
        assert_eq!(fit.instruments, ["intercept"]);
        assert_eq!((fit.n_obs, fit.rank, fit.df), (3, 1, 0));
        close(fit.coefficients[0], 3.);
        close(fit.covariance[0][0], 14. / 9.);
        close(fit.objective, 0.);
        assert_eq!((fit.hansen_j, fit.p_value), (None, None));
        assert!(fit.unavailable.is_some());
    }
}

const X: [f64; 8] = [2., 3., 5., 7., -2., 1., 4., 3.];
const Z: [f64; 16] = [
    1., 4., 1., 0., 3., -2., 5., 3., -3., 2., 0., 1., 4., 3., 2., 2.,
];
const Y: [f64; 8] = [5., 9., 17., 19., -6., 6., 11., 7.];

fn overidentified(weighting: GmmWeighting) -> GmmSpec {
    let mut s = spec(weighting);
    s.instruments.push("w".into());
    s
}

#[test]
fn overidentified_weights_and_hansen_j_match_independent_r_calculation() {
    // Base R reference. Set D = crossprod(Z, X)/N, then
    // H = solve(t(D) %*% W %*% D) %*% t(D) %*% W and beta = H %*% crossprod(Z,y)/N.
    // For two-step weighting W = solve(crossprod(Z * e_2sls)/N).
    // Use H %*% crossprod(Z * e_final) %*% t(H) / N^2 for the final sandwich.
    let identity = gmm(&X, &Y, &Z, &overidentified(GmmWeighting::Identity)).unwrap();
    close(identity.coefficients[0], -1.114542089182783);
    close(identity.coefficients[1], 3.021727812229607);
    close(identity.objective, 1.1431979923034594);
    close(identity.covariance[1][1], 0.09240337852102476);
    assert_eq!(identity.hansen_j, None);
    assert_eq!(identity.p_value, None);
    assert!(identity.unavailable.is_some());

    let fit = gmm(&X, &Y, &Z, &overidentified(GmmWeighting::TwoStep)).unwrap();
    assert_eq!((fit.n_obs, fit.rank, fit.df), (8, 2, 1));
    assert_eq!(fit.names, ["intercept", "d"]);
    assert_eq!(fit.instruments, ["intercept", "z", "w"]);
    close(fit.coefficients[0], 0.253063191609208);
    close(fit.coefficients[1], 2.6979899876283264);
    close(fit.covariance[0][0], 0.6063877217004565);
    close(fit.covariance[0][1], -0.11217657313301854);
    close(fit.covariance[1][0], fit.covariance[0][1]);
    close(fit.covariance[1][1], 0.02531595922040057);
    close(fit.std_errors[1].powi(2), fit.covariance[1][1]);
    close(fit.objective, 0.3991717280710599);
    close(fit.hansen_j.unwrap(), 3.193373824568479);
    close(fit.p_value.unwrap(), 0.07393727039149414);
    assert!(fit.unavailable.is_none());
    // Scaling either instrument preserves the efficient fit and the statistic.
    let rescaled: Vec<_> = Z
        .chunks_exact(2)
        .flat_map(|r| [1e-5 * r[0], -1e4 * r[1]])
        .collect();
    let same = gmm(&X, &Y, &rescaled, &overidentified(GmmWeighting::TwoStep)).unwrap();
    close(same.coefficients[1], fit.coefficients[1]);
    close(same.hansen_j.unwrap(), fit.hansen_j.unwrap());
}

#[test]
fn two_step_rejects_unsupported_moment_directions_before_scaling() {
    // The singleton's own indicator appears in both designs. Its 2SLS
    // residual is exactly zero. Moving the indicator into the span of two
    // otherwise nonzero columns leaves the same singular moment covariance.
    let x: Vec<_> = X
        .iter()
        .enumerate()
        .flat_map(|(i, x)| [*x, f64::from(i == 0)])
        .collect();
    let mut design = overidentified(GmmWeighting::TwoStep);
    design.names.push("flag".into());
    design.instruments.push("flag".into());
    for mix in [0., 1.] {
        let z: Vec<_> = Z
            .chunks_exact(2)
            .enumerate()
            .flat_map(|(i, row)| [row[0], row[1], mix * row[0] + f64::from(i == 0)])
            .collect();
        for shift in [0., 1_000., 10_000.] {
            let y = Y.map(|v| v + shift);
            design.weighting = GmmWeighting::TwoStage;
            let initial = gmm(&x, &y, &z, &design).unwrap();
            close(initial.residuals[0], 0.);
            design.weighting = GmmWeighting::TwoStep;
            let err = gmm(&x, &y, &z, &design).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Validation);
            assert!(err.to_string().contains("weighting"));
        }
    }
}

#[test]
fn small_but_resolved_weighted_column_retains_its_own_uncertainty() {
    // Disjoint group indicators make the moment covariance diagonal.
    // The second group has real residual variation eight orders smaller.
    let design = GmmSpec {
        names: vec!["a".into(), "b".into()],
        instruments: vec!["a".into(), "b".into()],
        intercept: false,
        weighting: GmmWeighting::TwoStep,
    };
    let x = [1., 0., 1., 0., 0., 1., 0., 1.];
    let y = [1., 3., 1e-8, 3e-8];
    let fit = gmm(&x, &y, &x, &design).unwrap();
    close(fit.coefficients[0], 2.);
    close(fit.coefficients[1] * 1e8, 2.);
    close(fit.std_errors[1] * 1e8, 1. / 2.0_f64.sqrt());
    assert_eq!((fit.hansen_j, fit.p_value), (None, None));
}

#[test]
fn response_translation_only_changes_the_intercept() {
    for weighting in [
        GmmWeighting::TwoStep,
        GmmWeighting::TwoStage,
        GmmWeighting::Identity,
    ] {
        let design = overidentified(weighting);
        let base = gmm(&X, &Y, &Z, &design).unwrap();
        for shift in [1_000., 10_000., 1e12] {
            let translated = gmm(&X, &Y.map(|v| v + shift), &Z, &design).unwrap();
            let intercept_error = translated.coefficients[0] - (base.coefficients[0] + shift);
            assert!(intercept_error.abs() <= 2. * f64::EPSILON * shift);
            close(translated.coefficients[1], base.coefficients[1]);
            close(translated.objective, base.objective);
            for (a, b) in translated.residuals.iter().zip(&base.residuals) {
                close(*a, *b);
            }
            if let Some(j) = base.hansen_j {
                close(translated.hansen_j.unwrap(), j);
                close(translated.p_value.unwrap(), base.p_value.unwrap());
            } else {
                assert!(translated.hansen_j.is_none());
            }
        }
    }
}

#[test]
fn two_stage_equals_iv_after_removing_the_hc1_multiplier() {
    let model = overidentified(GmmWeighting::TwoStage);
    let fit = gmm(&X, &Y, &Z, &model).unwrap();
    close(fit.objective, 1.4038362544359746);
    close(fit.coefficients[1], 2.8238959904304095);
    assert_eq!(fit.hansen_j, None);
    let comparison = iv(
        &[],
        &Y,
        &X,
        &Z,
        &IvSpec {
            controls: vec![],
            treatment: "d".into(),
            instruments: model.instruments,
            intercept: true,
            level: 0.95,
            covariance: Covariance::Hc1,
            panel: None,
        },
    )
    .unwrap()
    .fit;
    for j in 0..2 {
        close(fit.coefficients[j], comparison.coefficients[j]);
        for k in 0..2 {
            close(
                fit.covariance[j][k],
                comparison.covariance[j][k] * 6.0 / 8.0,
            );
        }
    }
    for (actual, expected) in fit.residuals.iter().zip(comparison.residuals) {
        close(*actual, expected);
    }
}

#[test]
fn underidentification_and_singular_weighting_fail_without_diagonal_repair() {
    let mut design = spec(GmmWeighting::TwoStep);
    let x = [1., -1., 1., -1.];
    let y = [2., 6., 3., 4.];
    let z = [1., 1., -1., -1.];
    assert_eq!(
        gmm(&x, &y, &z, &design).unwrap_err().kind(),
        ErrorKind::Validation
    );
    assert!(gmm(&x, &x, &x, &design).is_err());
    assert!(gmm(&x, &y, &[1.; 4], &design).is_err());
    assert!(gmm(&x, &y, &[f64::NAN; 4], &design).is_err());
    assert!(gmm(&x, &y[1..], &z, &design).is_err());
    // Both signs of x are represented but all error variation occurs at x=1.
    assert!(gmm(&x, &[2., 5., 4., 5.], &x, &design).is_err());
    design.instruments.clear();
    assert!(gmm(&x, &y, &[], &design).is_err());
    design.intercept = false;
    design.instruments.push("z".into());
    let fit = gmm(&x, &y, &x, &design).unwrap();
    close(fit.coefficients[0], -1.25);
}

#[test]
fn coefficient_must_be_representable_in_original_units() {
    let mut design = spec(GmmWeighting::Identity);
    design.intercept = false;
    for exponent in [-600, 600] {
        let x = 2.0_f64.powi(exponent);
        let y = 2.0_f64.powi(-exponent);
        let error = gmm(&[x, -x], &[y, -y], &[1., -1.], &design).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Computation);
    }
}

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
        "../golden/gmm.json"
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
