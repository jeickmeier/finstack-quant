//! Resistant estimation checks compare location and scale roots and reject unidentified
//! scale.
//! Fixed reference values from reference/resistant.R. See reference/resistant.md.
use finstack_quant_econ::{
    BootstrapSpec, QuantileInference, QuantileInferenceSpec, QuantileSolver, ResistantMethod,
    ResistantSpec, quantile_inference, resistant,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

fn location(method: ResistantMethod) -> ResistantSpec {
    ResistantSpec {
        x: vec![],
        y: vec![-4., -3., -2., -1., 1., 2., 3., 4., 100.],
        names: vec![],
        intercept: true,
        method,
        tolerance: 1e-9,
        max_iterations: 500,
    }
}

#[test]
fn location_scores_match_independent_mad_and_scale_roots() {
    for (method, b, s, se, w) in [
        (
            ResistantMethod::Huber,
            0.664047013283972,
            3.94972201209804,
            1.19732127698993,
            0.0534788860079922,
        ),
        (
            ResistantMethod::Bisquare,
            0.,
            4.447806655516806,
            1.020018868773952,
            0.,
        ),
        (
            ResistantMethod::FastS {
                seed: 7,
                starts: 32,
            },
            0.,
            3.935762947162478,
            4.624162670557912,
            0.,
        ),
        (
            ResistantMethod::Mm {
                seed: 7,
                starts: 32,
            },
            0.,
            3.935762947162478,
            1.035950968685551,
            0.,
        ),
    ] {
        let fit = resistant(&location(method)).unwrap();
        close(fit.coefficients[0], b, 1e-6);
        close(fit.scale, s, 1e-6);
        close(fit.std_errors[0], se, 1e-6);
        close(fit.weights[8], w, 1e-6);
        assert!(fit.iterations > 0);
        if matches!(
            method,
            ResistantMethod::FastS { .. } | ResistantMethod::Mm { .. }
        ) {
            assert!(fit.usable_starts > 0);
            assert_eq!(fit, resistant(&location(method)).unwrap());
        }
    }
}

#[test]
fn resistant_rejects_zero_scale_unconverged_and_empty_starts() {
    for method in [
        ResistantMethod::Huber,
        ResistantMethod::Bisquare,
        ResistantMethod::FastS {
            seed: 7,
            starts: 12,
        },
        ResistantMethod::Mm {
            seed: 7,
            starts: 12,
        },
    ] {
        let mut spec = location(method);
        spec.y = vec![2.; 9];
        assert!(resistant(&spec).is_err());
    }
    let mut spec = location(ResistantMethod::Bisquare);
    spec.max_iterations = 1;
    assert!(resistant(&spec).is_err());
    assert!(resistant(&location(ResistantMethod::FastS { seed: 7, starts: 0 })).is_err());
}

const IRLS: QuantileSolver = QuantileSolver::Irls {
    max_iterations: 500,
    tolerance: 1e-9,
};

fn median(solver: QuantileSolver) -> QuantileInferenceSpec {
    QuantileInferenceSpec {
        x: vec![],
        y: vec![0., 1., 3., 5., 100.],
        names: vec![],
        intercept: true,
        quantiles: vec![0.5],
        solver,
        inference: QuantileInference::Powell { bandwidth: 2. },
    }
}

#[test]
fn check_loss_handles_intercept_median_and_flat_optimum() {
    for solver in [QuantileSolver::InteriorPoint, IRLS] {
        let mut spec = median(solver);
        let fit = quantile_inference(&spec).unwrap();
        close(fit.coefficients[0][0], 3., 1e-6);
        close(fit.objectives[0], 52., 1e-6);
        close(fit.std_errors[0][0], 2.2086774503841435, 1e-6);
        spec.y = vec![0., 1., 4., 5.];
        let flat = quantile_inference(&spec).unwrap();
        close(flat.objectives[0], 4., 1e-6);
        assert!(flat.objective_gaps[0] < 1e-6);
        assert!(flat.feasibility[0] < 1e-6);
    }
}

#[test]
fn powell_sandwich_matches_two_independent_group_locations() {
    for solver in [QuantileSolver::InteriorPoint, IRLS] {
        let mut spec = median(solver);
        spec.names = vec!["group".into()];
        spec.x = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
        spec.y = vec![0., 1., 3., 5., 100., 2., 3., 6., 9., 10.];
        spec.quantiles = vec![0.25, 0.5, 0.75];
        let fit = quantile_inference(&spec).unwrap();
        assert_eq!(fit.names, ["intercept", "group"]);
        assert_eq!(fit.quantiles, [0.25, 0.5, 0.75]);
        assert_eq!(fit.covariance.len(), 3);
        for (j, intercept, slope, loss, se, cov) in [
            (0, 1., 2., 31.75, 2.863566332681749, -3.421081141116265),
            (1, 3., 3., 59., 3.660_681_501_193_1, -4.878_256_079_835_4),
            (2, 5., 4., 78.75, 3.488154787876175, -7.388292823631343),
        ] {
            close(fit.coefficients[j][0], intercept, 1e-6);
            close(fit.coefficients[j][1], slope, 1e-6);
            close(fit.objectives[j], loss, 1e-6);
            close(fit.std_errors[j][1], se, 1e-6);
            close(fit.covariance[j][0][1], cov, 1e-6);
            assert!(fit.objective_gaps[j] < 1e-6);
            assert!(fit.feasibility[j] < 1e-6);
        }
    }
}

#[test]
fn hall_sheather_iid_spacing_matches_r_and_rejects_unsupported_bands() {
    let mut spec = median(QuantileSolver::InteriorPoint);
    spec.inference = QuantileInference::HallSheather;
    spec.y = vec![
        -10., -9., -8., -7., -6., -5., -4., -3., -2., -1., 0., 1., 2., 3., 4., 5., 6., 7., 8., 9.,
        10.,
    ];
    let fit = quantile_inference(&spec).unwrap();
    close(fit.bandwidths[0], 0.3521514054364378, 1e-10);
    close(fit.std_errors[0][0], 2.1821789023599236, 1e-10);
    spec.quantiles = vec![0.01];
    assert!(quantile_inference(&spec).is_err());
    spec.quantiles = vec![0.5];
    spec.y = vec![1.; 21];
    assert!(quantile_inference(&spec).is_err());
}

#[test]
fn seeded_pairs_replay_all_quantiles_and_report_failures() {
    for solver in [QuantileSolver::InteriorPoint, IRLS] {
        let mut spec = median(solver);
        spec.quantiles = vec![0.25, 0.5, 0.75];
        spec.inference = QuantileInference::Pairs {
            settings: BootstrapSpec {
                seed: 2,
                replications: 20,
                level: 0.9,
                clusters: None,
            },
        };
        let result = quantile_inference(&spec).unwrap();
        assert_eq!(result, quantile_inference(&spec).unwrap());
        assert!(result.covariance.is_empty());
        let boot = result.bootstrap.unwrap();
        assert_eq!(boot.replications, 20);
        assert_eq!(boot.std_errors.unwrap().len(), 3);
    }
}

#[test]
fn invalid_bandwidth_and_exhausted_irls_fail_closed() {
    let mut spec = median(QuantileSolver::Irls {
        max_iterations: 1,
        tolerance: 1e-9,
    });
    assert!(quantile_inference(&spec).is_err());
    spec.solver = QuantileSolver::InteriorPoint;
    spec.inference = QuantileInference::Powell { bandwidth: 0. };
    assert!(quantile_inference(&spec).is_err());
}

#[test]
fn irls_matches_saved_quantreg_fits_with_and_without_intercept() {
    #[derive(serde::Deserialize)]
    struct Case {
        spec: finstack_quant_econ::QuantileSpec,
        x: Vec<f64>,
        y: Vec<f64>,
        coefficients: Vec<Vec<f64>>,
        objectives: Vec<f64>,
    }
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Case>(include_str!(
        "golden/quantile.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let spec = QuantileInferenceSpec {
            x: case.x,
            y: case.y,
            names: case.spec.names,
            intercept: case.spec.intercept,
            quantiles: case.spec.quantiles,
            solver: QuantileSolver::Irls {
                max_iterations: 10_000,
                tolerance: 1e-10,
            },
            inference: QuantileInference::Powell { bandwidth: 1. },
        };
        let result = quantile_inference(&spec).unwrap();
        assert_eq!(result.coefficients.len(), 3);
        for (actual, expected) in result.coefficients.iter().zip(case.coefficients) {
            assert_eq!(actual.len(), expected.len());
            for (&a, b) in actual.iter().zip(expected) {
                close(a, b, 1e-6);
            }
        }
        for (&a, b) in result.objectives.iter().zip(case.objectives) {
            close(a, b, 1e-6);
        }
    }
}

#[test]
fn mm_elemental_search_handles_singular_subsets_and_retains_joint_scale() {
    let mut spec = location(ResistantMethod::Mm {
        seed: 2,
        starts: 64,
    });
    spec.names = vec!["group".into()];
    spec.x = vec![
        0., 0., 0., 0., 0., 0., 0., 0., 0., 1., 1., 1., 1., 1., 1., 1., 1., 1.,
    ];
    spec.y = vec![
        -4., -3., -2., -1., 1., 2., 3., 4., 100., -2., -1., 0., 1., 3., 4., 5., 6., 102.,
    ];
    let fit = resistant(&spec).unwrap();
    assert!(fit.usable_starts > 0 && fit.usable_starts < 64);
    assert_eq!(fit.names, ["intercept", "group"]);
    assert_eq!(fit.n_obs, 18);
    close(fit.coefficients[0], 0., 1e-6);
    close(fit.coefficients[1], 2., 1e-6);
    close(fit.scale, 3.935762947162478, 1e-6);
    close(fit.std_errors[1], 1.465055909868651, 1e-6);
    close(fit.covariance[1][0], -1.073194409520531, 1e-6);
}

#[test]
fn reject_excessive_requested_work_before_iteration() {
    assert!(
        resistant(&location(ResistantMethod::Mm {
            seed: 1,
            starts: usize::MAX
        }))
        .is_err()
    );
    assert!(
        quantile_inference(&median(QuantileSolver::Irls {
            max_iterations: usize::MAX,
            tolerance: 1e-8
        }))
        .is_err()
    );
}

#[test]
fn mm_rescores_the_s_start_before_testing_convergence() {
    let mut spec = location(ResistantMethod::FastS {
        seed: 7,
        starts: 32,
    });
    spec.y = vec![-4., -3., -2., -1., 1., 2., 3., 4., 7., 100.];
    let s = resistant(&spec).unwrap();
    close(s.coefficients[0], 0., 1e-6);
    close(s.scale, 4.392057807782927, 1e-6);
    close(s.weights[8], 0., 1e-6);
    spec.method = ResistantMethod::Mm {
        seed: 7,
        starts: 32,
    };
    let mm = resistant(&spec).unwrap();
    close(mm.coefficients[0], 0.7220239700649, 1e-6);
    close(mm.scale, 4.392057807782927, 1e-6);
    close(mm.weights[8], 0.822493138670138, 1e-6);
    close(mm.std_errors[0], 1.197623731232887, 1e-6);
}

#[test]
fn identical_clusters_give_point_intervals_for_every_paired_draw() {
    for solver in [QuantileSolver::InteriorPoint, IRLS] {
        let mut spec = median(solver);
        spec.y = vec![0., 1., 3., 5., 100., 0., 1., 3., 5., 100.];
        spec.quantiles = vec![0.25, 0.5, 0.75];
        spec.inference = QuantileInference::Pairs {
            settings: BootstrapSpec {
                seed: 11,
                replications: 8,
                level: 0.9,
                clusters: Some(vec![1, 1, 1, 1, 1, 2, 2, 2, 2, 2]),
            },
        };
        let result = quantile_inference(&spec).unwrap();
        let summary = result.bootstrap.unwrap();
        assert_eq!(summary.cluster_count, Some(2));
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.warnings.len(), 1);
        let lower = summary.lower.unwrap();
        let upper = summary.upper.unwrap();
        let se = summary.std_errors.unwrap();
        for (i, value) in [(0, 1.), (1, 3.), (2, 5.)] {
            close(lower[i], value, 1e-6);
            close(upper[i], value, 1e-6);
            close(se[i], 0., 1e-10);
        }
        spec.y = vec![3.; 10];
        let constant = quantile_inference(&spec).unwrap();
        assert_eq!(constant.iterations, [0, 0, 0]);
        assert_eq!(constant.bootstrap.unwrap().failed, 0);
    }
}
