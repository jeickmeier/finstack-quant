use super::*;
use crate::correlation::error::Error;

#[test]
fn mixing_draws_reject_invalid_uniforms_for_every_sampling_family() {
    let copulas: [Box<dyn Copula>; 3] = [
        Box::new(GaussianCopula::new()),
        Box::new(StudentTCopula::new(5.0).expect("valid df")),
        Box::new(RandomFactorLoadingCopula::new(0.1).expect("valid loading vol")),
    ];
    for copula in copulas {
        for u in [0.0, 1.0, -0.1, 1.1, f64::NAN, f64::INFINITY] {
            assert!(
                copula.sample_mixing(u).is_err(),
                "{}: u={u}",
                copula.model_name()
            );
        }
        assert!(copula.sample_mixing(0.5).expect("valid draw").is_finite());
    }
}

#[test]
fn test_copula_spec_builders() {
    let gaussian = CopulaSpec::gaussian();
    assert!(matches!(gaussian, CopulaSpec::Gaussian));

    let student_t = CopulaSpec::student_t(5.0).expect("valid Student-t df");
    assert!(matches!(
        student_t,
        CopulaSpec::StudentT {
            degrees_of_freedom: df
        } if (df - 5.0).abs() < 1e-10
    ));

    let rfl = CopulaSpec::random_factor_loading(0.15).unwrap();
    assert!(matches!(
        rfl,
        CopulaSpec::RandomFactorLoading {
            loading_volatility: v
        } if (v - 0.15).abs() < 1e-10
    ));
}

#[test]
fn test_student_t_invalid_df_is_rejected() {
    assert!(matches!(
        CopulaSpec::student_t(2.0),
        Err(Error::InvalidStudentTDegreesOfFreedom { .. })
    ));
}

#[test]
fn test_copula_build() {
    let gaussian = CopulaSpec::gaussian();
    assert!(gaussian.is_gaussian());
    let g_copula = gaussian.build().expect("Gaussian copula should build");
    assert_eq!(g_copula.num_factors(), 1);

    let student_t = CopulaSpec::student_t(5.0).expect("valid Student-t df");
    assert!(student_t.is_student_t());
    let t_copula = student_t.build().expect("Student-t copula should build");
    // [Z, W]: Gaussian systematic factor plus the shared mixing variable.
    assert_eq!(t_copula.num_factors(), 2);

    let rfl = CopulaSpec::random_factor_loading(0.1).unwrap();
    assert!(rfl.is_rfl());
    let rfl_copula = rfl.build().expect("RFL copula should build");
    assert_eq!(rfl_copula.num_factors(), 2);

    let mf = CopulaSpec::two_factor_gaussian(0.4).unwrap();
    assert!(mf.is_two_factor_gaussian());
    let mf_copula = mf.build().expect("multi-factor copula should build");
    assert_eq!(mf_copula.num_factors(), 2);
}

#[test]
fn test_deserialized_invalid_student_t_df_is_rejected() {
    // Config file with invalid df <= 2 is rejected at deserialization.
    let err =
        serde_json::from_str::<CopulaSpec>(r#"{"type":"student_t","degrees_of_freedom":1.5}"#)
            .expect_err("invalid Student-t df must be rejected on deserialize");
    assert!(
        err.to_string().contains("degrees of freedom"),
        "unexpected error: {err}"
    );
    // Direct Rust enum construction is still caught by build().
    let direct = CopulaSpec::StudentT {
        degrees_of_freedom: 1.5,
    };
    assert!(matches!(
        direct.build(),
        Err(Error::InvalidStudentTDegreesOfFreedom { .. })
    ));
}

#[test]
fn invalid_rfl_loading_volatility_is_rejected_before_construction() {
    for value in [f64::NAN, f64::INFINITY, -0.1, 0.500_001] {
        let spec = CopulaSpec::RandomFactorLoading {
            loading_volatility: value,
        };
        assert!(matches!(
            spec.build(),
            Err(Error::InvalidLoadingVolatility { .. })
        ));
    }
    let err = serde_json::from_str::<CopulaSpec>(
        r#"{"type":"random_factor_loading","loading_volatility":0.7}"#,
    )
    .expect_err("out-of-range RFL loading_volatility must be rejected on deserialize");
    assert!(
        err.to_string().contains("loading_volatility"),
        "unexpected error: {err}"
    );
}

#[test]
fn checked_copulas_preserve_endpoints_and_require_the_entire_factor_draw() {
    for (spec, extra) in [
        (CopulaSpec::Gaussian, None),
        (CopulaSpec::two_factor_gaussian(0.4).unwrap(), Some(-1.0)),
        (CopulaSpec::student_t(4.0).unwrap(), Some(0.4)),
        (CopulaSpec::random_factor_loading(0.2).unwrap(), Some(0.6)),
    ] {
        let model = spec.build().unwrap();
        for z in [-8.0, 8.0] {
            let mut factors = vec![z];
            factors.extend(extra);
            for pd in [0.0, 1.0] {
                assert_eq!(
                    model.conditional_default_prob(pd, &factors, 0.99).unwrap(),
                    pd
                );
            }
            for bad in [-0.1, 1.1, f64::INFINITY, f64::NAN] {
                assert!(model.conditional_default_prob(bad, &factors, 0.25).is_err());
                assert!(model.conditional_default_prob(0.3, &factors, bad).is_err());
                assert!(model.tail_dependence(bad).is_err());
            }
            assert!(
                model
                    .conditional_default_prob(0.0, &factors[1..], 0.3)
                    .is_err()
            );
            factors[0] = f64::NAN;
            assert!(model.conditional_default_prob(1.0, &factors, 0.3).is_err());
        }
        assert_eq!(model.tail_dependence(1.0).unwrap(), 1.0);
        if spec.is_gaussian() || spec.is_two_factor_gaussian() {
            assert_eq!(model.tail_dependence(1.0_f64.next_down()).unwrap(), 0.0);
        }
    }
    for vol in [-0.1, 0.75, f64::NAN] {
        assert!(CopulaSpec::random_factor_loading(vol).is_err());
    }
    let t = StudentTCopula::new(4.0).unwrap();
    assert!(t.conditional_default_prob(0.5, &[0.0, 0.0], 0.1).is_err());
}

#[test]
fn prepared_marginal_preserves_independence_and_rejects_wrong_family() {
    let spec = CopulaSpec::Gaussian;
    let model = spec.build().unwrap();
    let pd = 1e-25;
    let marginal = spec.prepare_marginal(pd).unwrap();
    assert_eq!(
        model
            .conditional_default_prob_prepared(marginal, &[-8.0], 0.0)
            .unwrap(),
        pd
    );
    let student = StudentTCopula::new(5.0).unwrap();
    assert!(
        student
            .conditional_default_prob_prepared(marginal, &[0.2, 1.0], 0.3)
            .is_err()
    );
    let other = CopulaSpec::student_t(4.0)
        .unwrap()
        .prepare_marginal(0.02)
        .unwrap();
    assert!(
        student
            .conditional_default_prob_prepared(other, &[0.2, 1.0], 0.3)
            .is_err()
    );
}
