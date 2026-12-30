//! Shock separation tests check recovery of mixed innovations in original units and
//! identification through variance shifts.
//! Controls, tolerances and independent references in reference/separation.md.
use finstack_quant_econ::{
    MomentWeighting, SeparationCovariance, SeparationMethod as Method, SeparationSpec,
    ShockTestsSpec, VarianceShiftMethod as Shift, VarianceShiftSpec, separate, shock_tests,
    variance_shifts,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

fn product(method: Method) -> SeparationSpec {
    SeparationSpec {
        names: vec!["x".into(), "y".into()],
        innovations: vec![
            -1., -2., -1., 0., -1., 0., -1., 2., 1., -2., 1., 0., 1., 0., 1., 2.,
        ],
        method,
        starts: 1,
        covariance: None,
    }
}

fn asymmetric(method: Method) -> SeparationSpec {
    SeparationSpec {
        innovations: vec![
            -2., 2., -1., 2., -1., 2., -1., 2., 0., 2., 0., 2., 1., 2., 4., 2., -2., 1., -1., 1.,
            -1., 1., -1., 1., 0., 1., 0., 1., 1., 1., 4., 1., -2., 1., -1., 1., -1., 1., -1., 1.,
            0., 1., 0., 1., 1., 1., 4., 1., -2., 1., -1., 1., -1., 1., -1., 1., 0., 1., 0., 1., 1.,
            1., 4., 1., -2., 0., -1., 0., -1., 0., -1., 0., 0., 0., 0., 0., 1., 0., 4., 0., -2.,
            0., -1., 0., -1., 0., -1., 0., 0., 0., 0., 0., 1., 0., 4., 0., -2., -1., -1., -1., -1.,
            -1., -1., -1., 0., -1., 0., -1., 1., -1., 4., -1., -2., -4., -1., -4., -1., -4., -1.,
            -4., 0., -4., 0., -4., 1., -4., 4., -4.,
        ],
        ..product(method)
    }
}

#[test]
fn diagonalization_recovers_mixed_shocks_in_original_units() {
    for method in [Method::Jade, Method::Sobi { lags: vec![4] }] {
        let spec = SeparationSpec {
            innovations: vec![
                -3., -1., -2., 1., -2., 1., -1., 3., 1., -3., 2., -1., 2., -1., 3., 1.,
            ],
            ..product(method)
        };
        let fit = separate(&spec).unwrap();
        close(fit.impact[0][0], 2., 1e-8);
        close(fit.impact[1][0], -1., 1e-8);
        close(fit.impact[0][1], std::f64::consts::FRAC_1_SQRT_2, 1e-8);
        close(fit.impact[1][1], std::f64::consts::SQRT_2, 1e-8);
        close(fit.shocks[0][0], -1., 1e-8);
        close(fit.shocks[0][1], -std::f64::consts::SQRT_2, 1e-8);
        close(fit.objective, 0., 1e-11);
    }
}

#[test]
fn symmetric_fixed_point_and_independence_criteria() {
    let fit = separate(&product(Method::FastIca)).unwrap();
    close(fit.impact[0][0], 1., 1e-8);
    close(fit.impact[1][1], std::f64::consts::SQRT_2, 1e-8);
    close(fit.objective, -5., 1e-11);
    for method in [
        Method::DistanceCovariance,
        Method::Hsic,
        Method::CramerVonMises,
    ] {
        let fit = separate(&product(method)).unwrap();
        close(fit.objective, 0., 1e-11);
    }
    let spec = SeparationSpec {
        starts: 3,
        ..product(Method::Jade)
    };
    let fit = separate(&spec).unwrap();
    assert_eq!(fit.starts.len(), 3);
    assert!(fit.starts[fit.selected].converged);
}

#[test]
fn empirical_product_passes_joint_and_marginal_tests() {
    let spec = ShockTestsSpec {
        names: vec!["a".into(), "b".into()],
        shocks: vec![
            -1., -2., -1., 0., -1., 0., -1., 2., 1., -2., 1., 0., 1., 0., 1., 2.,
        ],
        permutations: 31,
        seed: 97,
        level: 0.05,
    };
    let fit = shock_tests(&spec).unwrap();
    for test in [fit.distance_covariance, fit.hsic, fit.cramer_von_mises] {
        close(test.statistic, 0., 1e-11);
        assert_eq!(test.exceedances, 31);
        close(test.p_value, 1., 1e-12);
    }
    close(fit.normality[0].statistic, 1.3333333333333333, 1e-10);
    close(fit.normality[1].statistic, 0.3333333333333333, 1e-10);
    assert_eq!(fit.gaussian_count, 2);
    assert_eq!(fit.retained, [0, 1]);
    assert!(
        shock_tests(&ShockTestsSpec {
            permutations: 0,
            ..spec
        })
        .is_err()
    );
}

fn regimes() -> VarianceShiftSpec {
    VarianceShiftSpec {
        names: vec!["x".into(), "y".into()],
        innovations: vec![
            -1., -2., -1., 2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1.,
        ],
        method: Shift::External {
            regimes: vec![0, 0, 0, 0, 1, 1, 1, 1],
        },
        tolerance: 1e-6,
    }
}

#[test]
fn known_regimes_distinguish_variance_ratios() {
    let fit = variance_shifts(&regimes()).unwrap();
    assert!(fit.identified);
    close(fit.impact[0][0], 1.5811388300841898, 1e-10);
    close(fit.profiles[0][0], 0.4, 1e-10);
    close(fit.profiles[0][1], 1.6, 1e-10);
    close(fit.profiles[1][0], 1.6, 1e-10);
    close(fit.profiles[1][1], 0.4, 1e-10);
    close(fit.pairs[0].statistic.unwrap(), 3.843624111345611, 1e-9);
    close(fit.pairs[0].p_value.unwrap(), 0.04993547622854413, 1e-9);
    let equal = VarianceShiftSpec {
        innovations: vec![
            -1., -2., -1., 2., 1., -2., 1., 2., -1., -2., -1., 2., 1., -2., 1., 2.,
        ],
        ..regimes()
    };
    let fit = variance_shifts(&equal).unwrap();
    assert!(!fit.identified);
    assert!(!fit.pairs[0].distinct);
}

#[test]
fn logistic_and_prefiltered_variances() {
    for method in [
        Shift::Smooth {
            transition: vec![-1., -1., -1., -1., 1., 1., 1., 1.],
            center: 0.,
            slope: 1.0986122886681098,
        },
        Shift::Profiles {
            weights: vec![
                vec![0.75, 0.25],
                vec![0.75, 0.25],
                vec![0.75, 0.25],
                vec![0.75, 0.25],
                vec![0.25, 0.75],
                vec![0.25, 0.75],
                vec![0.25, 0.75],
                vec![0.25, 0.75],
            ],
        },
    ] {
        let fit = variance_shifts(&VarianceShiftSpec {
            method,
            ..regimes()
        })
        .unwrap();
        close(fit.profiles[0][0], 0.7, 1e-10);
        close(fit.profiles[0][1], 1.3, 1e-10);
        assert!(fit.pairs[0].p_value.is_none());
    }
    let spec = VarianceShiftSpec {
        method: Shift::Volatility {
            paths: vec![
                vec![-1.],
                vec![-1.],
                vec![-1.],
                vec![-1.],
                vec![1.],
                vec![1.],
                vec![1.],
                vec![1.],
            ],
        },
        ..regimes()
    };
    let fit = variance_shifts(&spec).unwrap();
    close(fit.profiles[0][0], 0.6, 1e-10);
    close(fit.profiles[1][0], -0.6, 1e-10);
}

#[test]
fn lewis_lag_product_recovers_persistent_variance() {
    let spec = VarianceShiftSpec {
        innovations: vec![
            -1., -2., -1., 2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1., -1., -2., 1.,
            2., -1., 2., 1., -2., -2., -1., 2., 1., -2., 1., 2., -1.,
        ],
        method: Shift::Lewis { lags: vec![8] },
        ..regimes()
    };
    let fit = variance_shifts(&spec).unwrap();
    assert!(fit.identified);
    close(fit.profiles[0][0], 0.36, 1e-10);
    close(fit.profiles[0][1], 0., 1e-10);
    close(fit.profiles[0][2], -0.36, 1e-10);
}

#[test]
fn efficient_structural_moments_report_sandwich_and_overidentification() {
    let fit = separate(&asymmetric(Method::LanneLuoto {
        weighting: MomentWeighting::TwoStep,
    }))
    .unwrap();
    let gmm = fit.gmm.unwrap();
    assert_eq!(gmm.moments.len(), 5);
    assert_eq!(gmm.weighting, MomentWeighting::TwoStep);
    close(gmm.covariance[0][0], 0.009939675487822779, 1e-7);
    let test = gmm.test.unwrap();
    assert_eq!(test.df, 1);
    close(test.hansen_j, 0., 1e-10);
    close(test.p_value, 1., 1e-10);
    for order in [3, 4] {
        let fit = separate(&asymmetric(Method::HigherMoments {
            order,
            weighting: MomentWeighting::Identity,
        }))
        .unwrap();
        close(fit.objective, 0., 1e-10);
        close(fit.impact[0][0], 1.7320508075688772, 1e-7);
        assert_eq!(fit.moment_order, Some(order));
        assert!(fit.gmm.unwrap().test.is_none());
    }
}

#[test]
fn likelihoods_match_separate_r_scale_optimizations() {
    for (method, impact, objective, variance) in [
        (
            Method::Student {
                degrees: vec![5., 5.],
                estimate: false,
            },
            1.7476515141536437,
            248.51474917870368,
            0.01282236674987882,
        ),
        (
            Method::SkewNormal {
                shapes: vec![2., -2.],
                estimate: false,
            },
            1.562527677346785,
            238.9347802967486,
            0.009380796796685888,
        ),
        (
            Method::NormalMixture {
                probabilities: vec![0.8, 0.8],
                ratios: vec![3., 3.],
                estimate: false,
            },
            1.6610937662073857,
            247.13852066380923,
            0.01263856609858392,
        ),
        (
            Method::PseudoLikelihood,
            1.686943638926706,
            248.6471689963943,
            0.01186459615135511,
        ),
    ] {
        let spec = SeparationSpec {
            covariance: Some(SeparationCovariance::Hessian),
            ..asymmetric(method)
        };
        let fit = separate(&spec).unwrap();
        close(fit.impact[0][0], impact, 2e-6);
        close(fit.impact[1][1], impact, 2e-6);
        close(fit.objective, objective, 2e-6);
        close(fit.covariance.unwrap()[0][0], variance, 2e-6);
    }
}

#[test]
fn singular_samples_invalid_shapes_lags_and_missing_regimes_fail() {
    let spec = SeparationSpec {
        innovations: vec![
            1., 1., 2., 2., 3., 3., 4., 4., 5., 5., 6., 6., 7., 7., 8., 8.,
        ],
        ..product(Method::Jade)
    };
    assert!(separate(&spec).is_err());
    assert!(separate(&product(Method::Sobi { lags: vec![1, 1] })).is_err());
    assert!(
        separate(&product(Method::Student {
            degrees: vec![2., 5.],
            estimate: false
        }))
        .is_err()
    );
    assert!(
        separate(&product(Method::SkewNormal {
            shapes: vec![0., 0.],
            estimate: false
        }))
        .is_err()
    );
    assert!(
        separate(&product(Method::NormalMixture {
            probabilities: vec![0., 0.1],
            ratios: vec![2., 3.],
            estimate: false
        }))
        .is_err()
    );
    assert!(
        separate(&SeparationSpec {
            starts: 0,
            ..product(Method::Jade)
        })
        .is_err()
    );
    assert!(
        variance_shifts(&VarianceShiftSpec {
            method: Shift::External {
                regimes: vec![0, 0, 0, 0, 2, 2, 2, 2]
            },
            ..regimes()
        })
        .is_err()
    );
    assert!(
        variance_shifts(&VarianceShiftSpec {
            method: Shift::Lewis { lags: vec![0] },
            ..regimes()
        })
        .is_err()
    );
}

#[test]
fn estimated_student_shapes_and_pseudo_likelihood_uncertainty() {
    let fit = separate(&asymmetric(Method::Student {
        degrees: vec![5., 5.],
        estimate: true,
    }))
    .unwrap();
    let Method::Student { degrees, .. } = fit.method else {
        panic!("unexpected density");
    };
    close(degrees[0], 3.895832692862498, 2e-5);
    close(degrees[1], 3.895832692862498, 2e-5);
    close(fit.impact[0][0], 1.842816317656714, 2e-6);
    close(fit.objective, 248.3497034448396, 2e-6);
    for (kind, expected) in [
        (SeparationCovariance::OuterProduct, 0.01070639054305081),
        (SeparationCovariance::Sandwich, 0.0144559207795289),
    ] {
        let spec = SeparationSpec {
            covariance: Some(kind),
            ..asymmetric(Method::PseudoLikelihood)
        };
        let fit = separate(&spec).unwrap();
        assert_eq!(fit.covariance_method, Some(kind));
        close(fit.covariance.unwrap()[0][0], expected, 2e-6);
    }
}

#[test]
fn proxy_garch_and_smoothed_markov_weights_are_date_aligned() {
    let spec = VarianceShiftSpec {
        innovations: vec![
            -1., -2., -1., 2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1., -1., -2., -1.,
            2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1.,
        ],
        method: Shift::Garch {
            model: finstack_quant_econ::GarchSpec::default(),
            indicator: vec![
                -1.04, -1.161, -1.093, 0.31, 0.167, 0.747, 0.338, 0.218, 0.162, 0.058, 0.464,
                0.337, 0.919, -0.12, -0.976, -0.239,
            ],
        },
        ..regimes()
    };
    let garch = variance_shifts(&spec).unwrap();
    let drivers = garch.drivers.unwrap();
    close(drivers[0][0], -0.87121773567846, 1e-10);
    close(drivers[15][0], -0.9010563351875092, 1e-5);
    let markov = variance_shifts(&VarianceShiftSpec {
        method: Shift::Markov {
            indicator: vec![
                -3.1, -2.9, -3.2, -2.8, 3.2, 2.9, 3.1, 2.8, -2.8, -3.2, -2.9, -3.1, 2.8, 3.1, 2.9,
                3.2,
            ],
        },
        ..spec
    })
    .unwrap();
    close(markov.profiles[0][0], 0.4, 1e-8);
    close(markov.profiles[0][1], 1.6, 1e-8);
    let states = markov.drivers.unwrap();
    close(states[0][0], 1., 1e-8);
    close(states[15][0], 0., 1e-8);
}

#[test]
fn latent_log_variance_matches_dense_conditioning() {
    let spec = VarianceShiftSpec {
        method: Shift::Stochastic {
            indicator: vec![-1., 1., -1., 1., -2., 2., -2., 2.],
            persistence: 0.7,
            innovation_variance: 0.4,
        },
        ..regimes()
    };
    let fit = variance_shifts(&spec).unwrap();
    let drivers = fit.drivers.unwrap();
    close(drivers[0][0], 0.4563203247240103, 1e-9);
    close(drivers[5][0], 0.9348460368647985, 1e-9);
    close(drivers[7][0], 0.7837831500895893, 1e-9);
    // Profiles are the two eigenvalues of the weighted covariance.
    close(fit.profiles[0][0], 0.08394882678332517, 1e-9);
    close(fit.profiles[1][0], -0.08394882678332527, 1e-9);
    assert!(
        variance_shifts(&VarianceShiftSpec {
            method: Shift::Stochastic {
                indicator: vec![0.; 8],
                persistence: 0.7,
                innovation_variance: 0.4
            },
            ..regimes()
        })
        .is_err()
    );
}

#[test]
fn singular_moment_weight_and_excessive_regime_count_are_rejected() {
    // The first variable only takes +/-1. Its unit variance restriction
    // has zero sampling variance, so an efficient inverse cannot exist.
    let error = separate(&product(Method::LanneLuoto {
        weighting: MomentWeighting::TwoStep,
    }))
    .unwrap_err();
    assert!(matches!(error, finstack_quant_core::Error::Computation(_)));
    let spec = VarianceShiftSpec {
        method: Shift::External {
            regimes: vec![0, 0, 0, 0, 32, 32, 32, 32],
        },
        ..regimes()
    };
    assert!(matches!(
        variance_shifts(&spec),
        Err(finstack_quant_core::Error::Validation(_))
    ));
}
