//! Conditional variance tests follow the state recursion from initialization through
//! replacement news and multi-step forecasts.
//! Offline R and arch controls in tests/reference/conditional_variance.md.
use finstack_quant_econ::{
    ConditionalVarianceSpec, GarchModel, GarchSpec, VarianceEstimation, VarianceLaw as Law,
    VarianceModel as Model, VolatilityDistribution, conditional_variance,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn spec(model: Model) -> ConditionalVarianceSpec {
    ConditionalVarianceSpec {
        y: vec![-2., 1., -1., 0.5],
        periods: Some(vec![1, 3, 5, 6]),
        mean: 0.,
        initial_variance: 2.,
        omega: 0.2,
        model,
        distribution: Law::Normal,
        estimation: None,
        horizon: 2,
        news: vec![],
        seed: 42,
        paths: 8192,
    }
}

fn close(value: f64, reference: f64, tolerance: f64) {
    assert!(
        (value - reference).abs() < tolerance,
        "{value} differs from {reference}"
    );
}

#[test]
fn hand_two_step_recursion_and_replacement_news() {
    let input = ConditionalVarianceSpec {
        y: vec![3.],
        periods: None,
        news: vec![0., 3., -3.],
        ..spec(Model::Garch {
            alpha: vec![0.1],
            beta: vec![0.7],
        })
    };
    let result = conditional_variance(&input).unwrap();
    assert_eq!(result.periods, [0]);
    assert_eq!(result.variance, [2.]);
    close(result.forecasts[0].unwrap(), 2.5, 1e-12);
    close(result.forecasts[1].unwrap(), 2.2, 1e-12);
    for (value, target) in result.news_impact.into_iter().zip([1.6, 2.5, 2.5]) {
        close(value, target, 1e-12);
    }
    assert!(result.inference.is_none());
}

fn egarch() -> Model {
    Model::Egarch {
        alpha: vec![0.22],
        gamma: vec![-0.05],
        beta: vec![0.45],
    }
}

#[test]
fn states_and_forecasts_match_independent_recursions_and_quadrature() {
    for (model, expected, next, second) in [
        (
            Model::Arch {
                alpha: vec![0.1, 0.2],
            },
            [2., 1., 1.1, 0.5],
            0.425,
            None,
        ),
        (
            Model::Garch {
                alpha: vec![0.05, 0.1],
                beta: vec![0.2, 0.3],
            },
            [2., 1.6, 1.57, 1.144],
            1.0123,
            Some(0.821275),
        ),
        (
            Model::Gjr {
                alpha: vec![0.1],
                gamma: vec![0.15],
                beta: vec![0.6],
            },
            [2., 2.4, 1.74, 1.494],
            1.1214,
            Some(1.069085),
        ),
        (
            Model::Igarch { alpha: 0.1 },
            [2., 2.4, 2.46, 2.514],
            2.4876,
            Some(2.6876),
        ),
        (
            Model::Component {
                alpha: 0.08,
                beta: 0.55,
                rho: 0.9,
                phi: 0.1,
                initial_component: 1.5,
            },
            [2., 2.225, 1.85375, 1.6603625],
            1.424669375,
            Some(1.50271754375),
        ),
        (
            Model::Figarch {
                phi: 0.2,
                beta: 0.3,
                d: 0.4,
                truncation: 3,
            },
            [2., 1.903714285714286, 1.263714285714286, 1.031714285714286],
            0.5697142857142856,
            None,
        ),
        (
            egarch(),
            [2., 2.050778115596576, 1.594204235780177, 1.565453267003885],
            1.341891463737175,
            Some(1.409198040163559),
        ),
        (
            Model::Fiegarch {
                alpha: 0.22,
                gamma: -0.05,
                beta: 0.45,
                d: 0.25,
                truncation: 3,
            },
            [2., 1.874270073915474, 1.481291675025493, 1.422639014894755],
            1.182833177947842,
            Some(1.194124486001269),
        ),
    ] {
        let input = spec(model);
        let fit = conditional_variance(&input).unwrap();
        assert_eq!(fit.periods, [1, 3, 5, 6]);
        for (actual, target) in fit.variance.into_iter().zip(expected) {
            close(actual, target, 1e-9);
        }
        close(fit.forecasts[0].unwrap(), next, 1e-9);
        if let Some(reference) = second {
            close(fit.forecasts[1].unwrap(), reference, 1e-9);
        }
        if matches!(input.model, Model::Component { .. }) {
            for (actual, target) in fit
                .component
                .unwrap()
                .into_iter()
                .zip([1.5, 1.75, 1.6525, 1.601875])
            {
                close(actual, target, 1e-9);
            }
        }
        assert_eq!(fit.simulated_paths, 0);
    }
}

#[test]
fn power_forecast_replays_and_student_exponential_variance_diverges() {
    let input = spec(Model::Aparch {
        alpha: vec![0.1],
        gamma: vec![0.2],
        beta: vec![0.6],
        delta: 1.5,
    });
    let fit = conditional_variance(&input).unwrap();
    assert_eq!(fit.simulated_paths, 8192);
    for (actual, target) in
        fit.variance
            .into_iter()
            .zip([2., 1.841616974379811, 1.303725142513238, 1.085555130658161])
    {
        close(actual, target, 1e-9);
    }
    close(fit.forecasts[0].unwrap(), 0.8221472297514788, 1e-9);
    close(fit.forecasts[1].unwrap(), 0.7364021407412927, 0.02);
    assert_eq!(
        fit.forecasts,
        conditional_variance(&input).unwrap().forecasts
    );
    let student = conditional_variance(&ConditionalVarianceSpec {
        distribution: Law::StudentT { nu: 6. },
        horizon: 3,
        ..spec(egarch())
    })
    .unwrap();
    assert!(student.forecasts[0].is_some());
    assert_eq!(&student.forecasts[1..], &[None, None]);
    assert!(
        student
            .warnings
            .iter()
            .any(|message| message.contains("Infinite expected"))
    );
}

fn arch() -> Model {
    Model::Arch { alpha: vec![0.1] }
}

#[test]
fn unit_variance_innovation_densities_include_initial_state() {
    for (distribution, expected) in [
        (Law::Normal, -6.479608773556399),
        (Law::StudentT { nu: 6. }, -7.33995440040939),
        (Law::GeneralizedError { shape: 1.5 }, -7.025193156732912),
    ] {
        let fit = conditional_variance(&ConditionalVarianceSpec {
            distribution,
            ..spec(arch())
        })
        .unwrap();
        close(fit.log_likelihood, expected, 1e-9);
    }
}

#[derive(Deserialize)]
struct Observations {
    y: Vec<f64>,
    fits: Vec<Reference>,
}
#[derive(Deserialize)]
struct Reference {
    spec: GarchSpec,
    coefficients: [f64; 6],
    log_likelihood: f64,
    variance: [f64; 4],
}
fn returns() -> Vec<f64> {
    serde_json::from_str(include_str!("data/volatility_returns.json")).unwrap()
}
fn sample() -> Observations {
    load_suite_from_str::<Observations>(include_str!("golden/volatility.json"))
        .unwrap()
        .cases
        .into_iter()
        .next()
        .unwrap()
}

#[test]
fn arch_inference_matches_analytic_scores_hessian_and_auxiliary_regression() {
    let input = ConditionalVarianceSpec {
        y: returns(),
        periods: None,
        initial_variance: 0.4169157219649986,
        estimation: Some(VarianceEstimation {
            estimate_mean: false,
            estimate_shape: false,
        }),
        ..spec(arch())
    };
    let fit = conditional_variance(&input).unwrap();
    close(fit.omega, 0.3947152445539695, 1e-6);
    let Model::Arch { alpha } = fit.model else {
        unreachable!()
    };
    close(alpha[0], 0.09642227548778161, 1e-6);
    close(fit.log_likelihood, -400.0512901426841, 1e-6);
    let info = fit.inference.unwrap();
    assert_eq!(info.names, ["omega", "alpha_1"]);
    close(info.hessian_covariance[0][0], 0.001354359856207463, 1e-6);
    close(info.hessian_covariance[0][1], -0.001432617358005827, 1e-6);
    close(info.hessian_covariance[1][1], 0.004642638414323167, 1e-6);
    close(info.robust_covariance[0][0], 0.001850720026550623, 1e-6);
    close(info.robust_covariance[1][0], -0.001703081081385933, 1e-6);
    close(info.robust_covariance[1][1], 0.005687747941374213, 1e-6);
    close(info.stability[0], 0.106619957981813, 1e-4);
    close(info.stability[1], 0.0468195725446021, 1e-4);
    close(info.joint_stability.unwrap(), 0.2005026248094388, 1e-4);
    close(fit.sign_bias.unwrap().statistic, 6.139574200190709, 1e-4);
}

#[test]
fn jointly_estimated_models_match_arch_and_scipy() {
    let observations = sample();
    assert_eq!(observations.fits.len(), 4);
    for reference in observations.fits {
        let model = if reference.spec.model == GarchModel::Egarch {
            Model::Egarch {
                alpha: vec![0.2],
                gamma: vec![-0.1],
                beta: vec![0.7],
            }
        } else {
            Model::Garch {
                alpha: vec![0.2],
                beta: vec![0.7],
            }
        };
        let student = reference.spec.distribution == VolatilityDistribution::StudentT;
        let fit = conditional_variance(&ConditionalVarianceSpec {
            y: observations.y.clone(),
            periods: None,
            initial_variance: 0.4169157219649986,
            omega: 0.1,
            distribution: if student {
                Law::StudentT { nu: 6. }
            } else {
                Law::Normal
            },
            estimation: Some(VarianceEstimation {
                estimate_mean: true,
                estimate_shape: student,
            }),
            ..spec(model)
        })
        .unwrap();
        assert!(fit.iterations > 0);
        close(fit.log_likelihood, reference.log_likelihood, 1e-6);
        let [omega, a, b, g, m, nu] = reference.coefficients;
        close(fit.omega, omega, 1e-4);
        close(fit.mean, m, 1e-4);
        match fit.model {
            Model::Garch { alpha, beta } => {
                close(alpha[0], a, 1e-4);
                close(beta[0], b, 1e-4);
            }
            Model::Egarch { alpha, gamma, beta } => {
                close(alpha[0], a, 1e-4);
                close(beta[0], b, 1e-4);
                close(gamma[0], g, 1e-4);
            }
            _ => unreachable!(),
        }
        if student {
            let Law::StudentT { nu: shape } = fit.distribution else {
                unreachable!()
            };
            close(shape, nu, 1e-3);
        }
        for (index, reference) in [0, 1, 2, 399].into_iter().zip(reference.variance) {
            close(fit.variance[index], reference, 1e-4);
        }
    }
}

#[test]
fn rejects_invalid_initialization_unidentified_variance_and_impossible_moments() {
    for input in [
        ConditionalVarianceSpec {
            initial_variance: 0.,
            ..spec(arch())
        },
        ConditionalVarianceSpec {
            periods: Some(vec![2, 1, 3, 4]),
            ..spec(arch())
        },
        ConditionalVarianceSpec {
            distribution: Law::StudentT { nu: 2. },
            ..spec(arch())
        },
        ConditionalVarianceSpec {
            distribution: Law::GeneralizedError { shape: 0. },
            ..spec(arch())
        },
        ConditionalVarianceSpec {
            horizon: usize::MAX,
            ..spec(arch())
        },
        ConditionalVarianceSpec {
            distribution: Law::StudentT { nu: 3. },
            ..spec(Model::Aparch {
                alpha: vec![0.1],
                beta: vec![0.4],
                gamma: vec![0.],
                delta: 3.,
            })
        },
        spec(Model::Garch {
            alpha: vec![0.1],
            beta: vec![0.9],
        }),
        spec(Model::Gjr {
            alpha: vec![0.1],
            beta: vec![0.4],
            gamma: vec![-0.15],
        }),
        spec(Model::Egarch {
            alpha: vec![0.1],
            beta: vec![0.6, 0.5],
            gamma: vec![0.],
        }),
        spec(Model::Figarch {
            d: 0.8,
            phi: 0.15,
            beta: 0.25,
            truncation: 3,
        }),
        spec(Model::Fiegarch {
            alpha: 0.1,
            beta: 0.3,
            gamma: -0.2,
            d: 0.5,
            truncation: 2,
        }),
        ConditionalVarianceSpec {
            y: vec![1.; 24],
            periods: None,
            estimation: Some(VarianceEstimation {
                estimate_mean: true,
                estimate_shape: false,
            }),
            ..spec(arch())
        },
        ConditionalVarianceSpec {
            y: [-1., 1.].repeat(12),
            periods: None,
            estimation: Some(VarianceEstimation {
                estimate_mean: false,
                estimate_shape: false,
            }),
            ..spec(arch())
        },
    ] {
        assert!(conditional_variance(&input).is_err(), "{input:?}");
    }
}

fn r_fit(
    input: &ConditionalVarianceSpec,
    objective: f64,
) -> finstack_quant_econ::ConditionalVarianceFit {
    let output =
        conditional_variance(input).unwrap_or_else(|error| panic!("{:?}: {error}", input.model));
    assert!(
        output.inference.is_some(),
        "{:?} {:?}",
        output.model,
        output.warnings
    );
    close(output.log_likelihood, objective, 1e-6);
    output
}

#[test]
fn r_generalized_error_shape_maximizes_joint_likelihood() {
    let fit = r_fit(
        &ConditionalVarianceSpec {
            y: returns(),
            periods: None,
            mean: 0.13,
            initial_variance: 0.4169157219649986,
            distribution: Law::GeneralizedError { shape: 1.5 },
            estimation: Some(VarianceEstimation {
                estimate_mean: false,
                estimate_shape: true,
            }),
            ..spec(arch())
        },
        -387.8197150991241,
    );
    let Law::GeneralizedError { shape } = fit.distribution else {
        unreachable!()
    };
    close(shape, 1.54981439308057, 1e-4);
    close(fit.omega, 0.3776923257708632, 1e-6);
    let Model::Arch { alpha } = fit.model else {
        unreachable!()
    };
    close(alpha[0], 0.09461688474975227, 1e-6);
}

#[test]
fn r_asymmetric_and_fractional_parameter_fits() {
    let input = ConditionalVarianceSpec {
        y: returns(),
        periods: None,
        mean: 0.13,
        initial_variance: 0.4169157219649986,
        omega: 0.08,
        estimation: Some(VarianceEstimation {
            estimate_mean: false,
            estimate_shape: false,
        }),
        ..spec(Model::Gjr {
            alpha: vec![0.05],
            gamma: vec![0.1],
            beta: vec![0.7],
        })
    };
    let gjr = r_fit(&input, -387.3122043155275);
    let Model::Gjr { alpha, beta, gamma } = gjr.model else {
        unreachable!()
    };
    close(gjr.omega, 0.06339894351785606, 1e-4);
    close(alpha[0], 0.04046545518889018, 1e-4);
    close(gamma[0], 0.10011246064041712, 1e-4);
    close(beta[0], 0.7587536959996112, 1e-4);
    let aparch = r_fit(
        &ConditionalVarianceSpec {
            model: Model::Aparch {
                alpha: vec![0.1],
                gamma: vec![0.1],
                beta: vec![0.7],
                delta: 1.5,
            },
            ..input.clone()
        },
        -386.8321388433506,
    );
    let Model::Aparch {
        alpha,
        beta,
        gamma,
        delta,
    } = aparch.model
    else {
        unreachable!()
    };
    close(aparch.omega, 0.035856140276325, 1e-4);
    close(alpha[0], 0.05479762281581811, 1e-4);
    close(gamma[0], 0.27857898799606107, 1e-4);
    close(beta[0], 0.733777766811679, 1e-4);
    close(delta, 3.269792689131294, 1e-4);
    let figarch = r_fit(
        &ConditionalVarianceSpec {
            model: Model::Figarch {
                phi: 0.2,
                d: 0.4,
                beta: 0.3,
                truncation: 14,
            },
            ..input.clone()
        },
        -389.4078475810247,
    );
    let Model::Figarch { phi, d, beta, .. } = figarch.model else {
        unreachable!()
    };
    close(figarch.omega, 0.2279807640558662, 1e-4);
    close(phi, 0.1534996808973357, 1e-4);
    close(d, 0.1350113414035292, 1e-4);
    close(beta, 0.2082713458130065, 1e-4);
    let fiegarch = r_fit(
        &ConditionalVarianceSpec {
            omega: -0.9,
            model: Model::Fiegarch {
                alpha: 0.1,
                gamma: -0.05,
                d: 0.2,
                beta: 0.5,
                truncation: 14,
            },
            ..input
        },
        -388.706019969546,
    );
    let Model::Fiegarch {
        alpha,
        gamma,
        d,
        beta,
        ..
    } = fiegarch.model
    else {
        unreachable!()
    };
    close(fiegarch.omega, -0.8893146917197234, 1e-4);
    close(alpha, 0.14205647657739265, 1e-4);
    close(gamma, -0.05839792584273298, 1e-4);
    close(d, 0.12719639394717155, 1e-4);
    close(beta, 0.7844104598863436, 1e-4);
}

#[test]
fn r_permanent_and_transitory_variance_fits() {
    let input = ConditionalVarianceSpec {
        y: include_str!("data/conditional_variance_returns.txt")
            .lines()
            .map(|x| x.parse().unwrap())
            .collect(),
        periods: None,
        initial_variance: 1.,
        omega: 0.01,
        estimation: Some(VarianceEstimation {
            estimate_mean: false,
            estimate_shape: false,
        }),
        ..spec(Model::Igarch { alpha: 0.1 })
    };
    let integrated = r_fit(&input, -472.3936273592506);
    let Model::Igarch { alpha } = integrated.model else {
        unreachable!()
    };
    close(integrated.omega, 0.04951600477452322, 1e-4);
    close(alpha, 0.29481342272973, 1e-4);
    let component = r_fit(
        &ConditionalVarianceSpec {
            omega: 0.015,
            model: Model::Component {
                alpha: 0.2,
                beta: 0.3,
                rho: 0.985,
                phi: 0.08,
                initial_component: 1.,
            },
            ..input
        },
        -461.7836673343911,
    );
    let Model::Component {
        alpha,
        beta,
        rho,
        phi,
        ..
    } = component.model
    else {
        unreachable!()
    };
    close(component.omega, 0.01475304954303759, 1e-4);
    close(alpha, 0.24692642956901464, 1e-4);
    close(beta, 0.2528273251601781, 1e-4);
    close(rho, 0.9765505488329416, 1e-4);
    close(phi, 0.03685436826075211, 1e-4);
}

#[test]
fn laplace_correction_respects_the_exponential_moment_boundary() {
    let input = ConditionalVarianceSpec {
        distribution: Law::GeneralizedError { shape: 1. },
        ..spec(egarch())
    };
    let finite = conditional_variance(&input).unwrap();
    close(finite.forecasts[0].unwrap(), 1.385887457156357, 1e-9);
    close(finite.forecasts[1].unwrap(), 1.436385753158778, 1e-9);
    assert_eq!(finite.simulated_paths, 0);
    let divergent = conditional_variance(&ConditionalVarianceSpec {
        model: Model::Egarch {
            alpha: vec![1.5],
            gamma: vec![0.],
            beta: vec![0.45],
        },
        ..input
    })
    .unwrap();
    assert_eq!(divergent.forecasts[1], None);
}

#[test]
fn too_few_fractional_weights_do_not_identify_the_order() {
    for model in [
        Model::Figarch {
            phi: 0.2,
            d: 0.4,
            beta: 0.3,
            truncation: 2,
        },
        Model::Fiegarch {
            alpha: 0.1,
            gamma: -0.05,
            d: 0.2,
            beta: 0.5,
            truncation: 1,
        },
    ] {
        let input = ConditionalVarianceSpec {
            y: returns(),
            periods: None,
            estimation: Some(VarianceEstimation {
                estimate_mean: false,
                estimate_shape: false,
            }),
            ..spec(model)
        };
        assert!(conditional_variance(&input).is_err());
    }
}
