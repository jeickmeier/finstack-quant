//! Fit-local covariance callbacks with independent R stats references in reference/custom.md.
use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{CovarianceOutput, CustomCovarianceSpec, custom_covariance};

fn weighted() -> CustomCovarianceSpec {
    CustomCovarianceSpec {
        names: vec!["x".into()],
        intercept: true,
        x: vec![vec![0.], vec![1.], vec![2.], vec![3.]],
        y: vec![1., 2., 1., 4.],
        weights: Some(vec![1., 2., 3., 4.]),
        groups: vec![
            vec![
                "9007199254740993".into(),
                "9007199254740993".into(),
                "9007199254740994".into(),
                "9007199254740994".into(),
            ],
            vec!["a".into(), "b".into(), "a".into(), "b".into()],
        ],
    }
}

fn compare(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&value, &reference) in actual.iter().zip(expected) {
        assert!((value - reference).abs() < 1e-12, "{value} vs {reference}");
    }
}

#[test]
fn weighted_influence_rows_match_r_lm_and_preserve_string_groups() -> Result<()> {
    let spec = weighted();
    let fit = custom_covariance(&spec, |input| {
        assert_eq!(input.names, ["intercept", "x"]);
        assert_eq!((input.n_obs, input.rank, input.residual_df), (4, 2, 2));
        assert_eq!(input.groups, spec.groups);
        compare(&input.weights, &[1., 2., 3., 4.]);
        assert_eq!(input.scores.len(), 4);
        compare(&input.scores[0], &[0.30, -0.12]);
        compare(&input.scores[1], &[0.36, -0.12]);
        compare(&input.scores[2], &[-0.42, 0.]);
        compare(&input.scores[3], &[-0.24, 0.24]);
        assert_eq!(input.score_bounds.len(), 4);
        Ok(CovarianceOutput {
            names: input.names.clone(),
            matrix: vec![vec![0.4536, -0.1368], vec![-0.1368, 0.0864]],
        })
    })?;
    compare(&fit.coefficients, &[0.4, 1.]);
    compare(&fit.residuals, &[0.6, 0.6, -1.4, 0.6]);
    compare(&fit.std_errors, &[0.6734983296193093, 0.2939387691339814]);
    Ok(())
}

#[test]
fn covariance_axes_and_positive_semidefiniteness_are_enforced() -> Result<()> {
    let spec = weighted();
    for matrix in [
        vec![vec![1., 0.]],
        vec![vec![1., 0.], vec![0.]],
        vec![vec![1., 0.], vec![0., f64::NAN]],
        vec![vec![1., 0.], vec![0.1, 1.]],
        vec![vec![1., 2.], vec![2., 1.]],
    ] {
        assert!(
            custom_covariance(&spec, |input| Ok(CovarianceOutput {
                names: input.names.clone(),
                matrix
            }))
            .is_err()
        );
    }
    let wrong = custom_covariance(&spec, |_| {
        Ok(CovarianceOutput {
            names: vec!["x".into(), "intercept".into()],
            matrix: vec![vec![1., 0.], vec![0., 1.]],
        })
    });
    assert!(matches!(wrong, Err(Error::Validation(_))));
    let fit = custom_covariance(&spec, |input| {
        Ok(CovarianceOutput {
            names: input.names.clone(),
            matrix: vec![vec![1., 1.], vec![1., 1.]],
        })
    })?;
    compare(&fit.std_errors, &[1., 1.]);
    Ok(())
}

#[test]
fn rejects_invalid_designs_before_invocation_and_preserves_callback_errors() {
    for spec in [
        CustomCovarianceSpec {
            groups: vec![vec!["".into(); 4]],
            ..weighted()
        },
        CustomCovarianceSpec {
            groups: vec![vec!["a".into(); 3]],
            ..weighted()
        },
        CustomCovarianceSpec {
            weights: Some(vec![1., 0., 1., 1.]),
            ..weighted()
        },
        CustomCovarianceSpec {
            x: vec![vec![1.]; 4],
            ..weighted()
        },
    ] {
        let mut invoked = false;
        let result = custom_covariance(&spec, |_| {
            invoked = true;
            Err(Error::Computation("unexpected invocation".into()))
        });
        assert!(result.is_err());
        assert!(!invoked);
    }
    let result = custom_covariance(&weighted(), |_| {
        Err(Error::Computation("callback message".into()))
    });
    assert!(matches!(result,Err(Error::Computation(text)) if text=="callback message"));
}
