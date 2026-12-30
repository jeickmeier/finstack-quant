//! Bayesian VAR checks compare the scalar recursion and structural accounting with direct
//! posterior sampling controls.
//! Independent fixed controls and simulation tolerances in reference/bayesian_var.md.
use finstack_quant_core::Error;
use finstack_quant_econ::{
    BayesianVarCalibration, BayesianVarPrior, BayesianVarSampler, BayesianVarSpec,
    IdentificationMethod, MinnesotaPrior, VarSpec, bayesian_var,
};

fn close(actual: &[f64], expected: &[f64], tol: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&x, &y) in actual.iter().zip(expected) {
        assert!(
            (x - y).abs() <= tol,
            "{x} differs from {y} by more than {tol}"
        );
    }
}

fn scalar() -> BayesianVarSpec {
    BayesianVarSpec {
        model: VarSpec {
            names: vec!["y".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        x: vec![1., 1., 0., 0., 1.],
        prior: BayesianVarPrior::Diffuse,
        calibration: None,
        sampler: BayesianVarSampler::Direct,
        seed: 314,
        chains: 1,
        burn_in: 0,
        thin: 1,
        draws: 8,
        retain_draws: false,
        stable_only: false,
        identification: Some(IdentificationMethod::Cholesky),
    }
}

fn bivariate() -> BayesianVarSpec {
    BayesianVarSpec {
        model: VarSpec {
            names: vec!["a".into(), "b".into()],
            lags: 1,
            intercept: true,
            horizon: 2,
        },
        x: vec![
            2., 1., 1., 3., 3., 4., -1., 1., 1., -2., -1., 0., 2., -1., 0., 3., 2., 1., -1., 2.,
            -2., 1., 2., 2.,
        ],
        prior: BayesianVarPrior::NormalInverseWishart {
            mean: vec![0., 0.4, -0.1, 1., 0.3, -0.2],
            term_covariance: vec![1., 0.2, 0.1, 0.2, 0.5, 0.05, 0.1, 0.05, 0.75],
            scale: vec![3., 0.75, 0.75, 4.],
            df: 7,
        },
        identification: None,
        ..scalar()
    }
}

fn minnesota() -> MinnesotaPrior {
    MinnesotaPrior {
        own_lag: vec![0.75, 0.25],
        scales: vec![1., 2.],
        tightness: 0.4,
        decay: 1.,
        sum_of_coefficients: Some(1.2),
        co_persistence: Some(0.75),
        cross: None,
    }
}

#[test]
fn diffuse_recursion_and_structural_accounting_match_stage_nine_scalar_control() {
    let mut spec = scalar();
    spec.retain_draws = true;
    let fit = bayesian_var(&spec).unwrap();
    let posterior = fit.posterior.unwrap();
    assert_eq!(fit.nobs, 4);
    assert_eq!(fit.accepted, 8);
    assert_eq!(posterior.df, 3);
    assert!(posterior.log_evidence.is_none());
    close(&posterior.coefficients, &[0.5], 2e-12);
    close(&posterior.term_covariance, &[0.5], 2e-12);
    close(&posterior.covariance, &[1.5], 2e-12);
    close(&posterior.forecasts, &[0.5, 0.25], 2e-12);
    let structural = fit.structural.unwrap();
    close(&structural.fevd.mean, &[1., 1.], 2e-12);
    assert_eq!(structural.responses.mean.len(), 3);
    assert_eq!(structural.contributions.mean.len(), 4);
    assert_eq!(fit.draws.len(), 8);
    for draw in fit.draws {
        let history = draw.structural.unwrap().history.unwrap();
        assert_eq!(history.periods, [0, 1, 2, 3]);
        close(&history.reconstructed, &[1., 0., 0., 1.], 2e-10);
    }
}

#[test]
fn exact_direct_and_gibbs_moments_match_sequential_student_predictions() {
    const B: [f64; 6] = [
        0.408507677273616,
        -0.289965451485123,
        0.195238048164425,
        0.878251747256963,
        0.465695487475470,
        0.137629864344819,
    ];
    const SIGMA: [f64; 4] = [
        1.812625099628266,
        0.567699363222979,
        0.567699363222979,
        1.931996645690983,
    ];
    const FORECAST: [f64; 2] = [0.219052870632219, 2.084_902_450_897_54];
    for sampler in [BayesianVarSampler::Direct, BayesianVarSampler::Gibbs] {
        let spec = BayesianVarSpec {
            sampler,
            seed: 5941,
            chains: 2,
            draws: 4096,
            burn_in: 100,
            thin: 2,
            ..bivariate()
        };
        let fit = bayesian_var(&spec).unwrap();
        let posterior = fit.posterior.unwrap();
        assert_eq!(posterior.df, 18);
        close(&posterior.coefficients, &B, 2e-11);
        close(&posterior.covariance, &SIGMA, 2e-11);
        close(
            &posterior.term_covariance,
            &[
                0.119_330_893_470_550_1,
                -0.01160674825635967,
                -0.02941168670001527,
                -0.01160674825635967,
                0.03429860535295833,
                -0.00393827512036766,
                -0.02941168670001527,
                -0.00393827512036766,
                0.02932319968096453,
            ],
            2e-11,
        );
        close(
            &[posterior.log_evidence.unwrap()],
            &[-53.2893935373747],
            2e-11,
        );
        close(&posterior.forecasts[..2], &FORECAST, 2e-11);
        assert_eq!(fit.chain_counts, [4096, 4096]);
        assert!(fit.draws.is_empty());
        close(&fit.coefficients.mean, &B, 0.04);
        close(&fit.covariance.mean, &SIGMA, 0.07);
        close(&fit.predictive.mean[..2], &FORECAST, 0.11);
        close(
            &fit.predictive.sd[..2],
            &[1.461404832820013, 1.508758495488613],
            0.11,
        );
        assert!(fit.diagnostics.ess.iter().all(Option::is_some));
        assert!(fit.diagnostics.mcse.iter().all(Option::is_some));
        assert!(fit.diagnostics.r_hat.iter().all(Option::is_some));
    }
}

#[test]
fn empirical_tightness_conditions_on_both_dummy_blocks() {
    let mut s = bivariate();
    s.model.lags = 2;
    s.prior = BayesianVarPrior::Minnesota(minnesota());
    s.calibration = Some(BayesianVarCalibration::Grid(vec![0.1, 0.4, 0.8, 2.]));
    let fit = bayesian_var(&s).unwrap();
    close(
        &fit.grid_evidence,
        &[
            -54.0582893123072,
            -51.3745405521721,
            -51.5690338268798,
            -54.2124408300631,
        ],
        2e-9,
    );
    assert_eq!(fit.prior, s.prior);
    let p = fit.posterior.unwrap();
    assert_eq!(p.df, 17);
    close(
        &p.coefficients,
        &[
            0.5416798909746321,
            -0.0485562156766119,
            0.0821593890280175,
            0.1364219501875122,
            -0.0721714621184659,
            0.8826994022523457,
            0.2983295861580899,
            0.3267032692916009,
            -0.2419707737507188,
            -0.0212569261319638,
        ],
        2e-9,
    );
    close(
        &p.covariance,
        &[
            2.271581757158618,
            0.365044160216453,
            0.365044160216453,
            1.979071126329141,
        ],
        2e-9,
    );
}

#[test]
fn joint_natural_scale_mode_agrees_with_independent_nelder_mead() {
    let mut s = bivariate();
    s.model.lags = 2;
    s.prior = BayesianVarPrior::Minnesota(minnesota());
    s.calibration = Some(BayesianVarCalibration::Mode { log_sd: 0.5 });
    let fit = bayesian_var(&s).unwrap();
    assert!(fit.mode_iterations.is_some());
    let BayesianVarPrior::Minnesota(p) = fit.prior else {
        unreachable!()
    };
    close(
        &[
            p.tightness,
            p.sum_of_coefficients.unwrap(),
            p.co_persistence.unwrap(),
        ],
        &[0.369336232132905, 0.778849678182947, 0.513201209718160],
        5e-5,
    );
}

#[test]
fn independent_minnesota_gibbs_matches_r_kronecker_posterior() {
    let mut spec = BayesianVarSpec {
        prior: BayesianVarPrior::Minnesota(MinnesotaPrior {
            cross: Some(0.25),
            sum_of_coefficients: None,
            co_persistence: None,
            ..minnesota()
        }),
        draws: 8192,
        burn_in: 256,
        seed: 793,
        ..bivariate()
    };
    assert!(matches!(bayesian_var(&spec), Err(Error::Validation(_))));
    spec.sampler = BayesianVarSampler::Gibbs;
    let fit = bayesian_var(&spec).unwrap();
    assert!(fit.posterior.is_none());
    close(
        &fit.coefficients.mean,
        &[
            0.537467967208188,
            0.000714092103875,
            0.005656846829437,
            0.960432354077900,
            0.161418184090788,
            0.189218371542071,
        ],
        0.055,
    );
    close(
        &fit.covariance.mean,
        &[
            2.706293277153923,
            0.448224319125575,
            0.448224319125575,
            3.086358960726832,
        ],
        0.16,
    );
}

#[test]
fn seeded_chains_replay_after_thinning_and_preserve_multivariate_history() {
    let spec = BayesianVarSpec {
        identification: Some(IdentificationMethod::HorizonShare {
            target: 0,
            start: 1,
            end: 2,
            zero_impact: false,
        }),
        retain_draws: true,
        sampler: BayesianVarSampler::Gibbs,
        chains: 2,
        burn_in: 4,
        thin: 3,
        draws: 4,
        ..bivariate()
    };
    let fit = bayesian_var(&spec).unwrap();
    assert_eq!(fit, bayesian_var(&spec).unwrap());
    assert_eq!(fit.draws[0].iteration, 7);
    assert_eq!(fit.draws[4].chain, 1);
    assert_eq!(fit.draws[7].iteration, 16);
    for draw in fit.draws {
        let history = draw.structural.unwrap().history.unwrap();
        close(
            &history.reconstructed,
            &[
                1., 3., 3., 4., -1., 1., 1., -2., -1., 0., 2., -1., 0., 3., 2., 1., -1., 2., -2.,
                1., 2., 2.,
            ],
            2e-9,
        );
    }
}

#[test]
fn stable_filter_cannot_keep_an_explosive_sample_by_changing_transitions() {
    let spec = BayesianVarSpec {
        x: vec![1., 2., 4., 8., 16., 32., 64., 128., 257.],
        stable_only: true,
        ..scalar()
    };
    assert!(matches!(bayesian_var(&spec), Err(Error::Validation(_))));
}

#[test]
fn failed_priors_and_oversized_or_empty_schedules_are_rejected() {
    for spec in [
        BayesianVarSpec {
            prior: BayesianVarPrior::NormalInverseWishart {
                mean: vec![0.],
                term_covariance: vec![1.],
                scale: vec![1.],
                df: usize::MAX,
            },
            ..scalar()
        },
        BayesianVarSpec {
            draws: 0,
            ..scalar()
        },
        BayesianVarSpec {
            chains: usize::MAX,
            ..scalar()
        },
        BayesianVarSpec {
            thin: 0,
            ..scalar()
        },
        BayesianVarSpec {
            x: vec![1., 2., 4., 8., 16.],
            ..scalar()
        },
        BayesianVarSpec {
            calibration: Some(BayesianVarCalibration::Grid(vec![0.2])),
            ..scalar()
        },
        BayesianVarSpec {
            prior: BayesianVarPrior::Minnesota(MinnesotaPrior {
                sum_of_coefficients: Some(0.),
                ..minnesota()
            }),
            ..bivariate()
        },
        BayesianVarSpec {
            prior: BayesianVarPrior::NormalInverseWishart {
                mean: vec![0.],
                term_covariance: vec![-1.],
                scale: vec![1.],
                df: 5,
            },
            ..scalar()
        },
    ] {
        assert!(matches!(bayesian_var(&spec), Err(Error::Validation(_))));
    }
}

#[test]
fn individual_dummies_use_the_same_scalar_level_without_an_intercept() {
    for (sum_of_coefficients, co_persistence, df, coefficient, variance, innovation) in [
        (
            None,
            None,
            7,
            0.3333333333333333,
            0.3333333333333333,
            0.5333333333333333,
        ),
        (Some(1.), None, 8, 0.5, 0.25, 0.5),
        (None, Some(1.), 8, 0.5, 0.25, 0.5),
        (Some(1.), Some(1.), 9, 0.6, 0.2, 0.45714285714285713),
    ] {
        let spec = BayesianVarSpec {
            prior: BayesianVarPrior::Minnesota(MinnesotaPrior {
                own_lag: vec![0.],
                scales: vec![1.],
                tightness: 1.,
                decay: 1.,
                sum_of_coefficients,
                co_persistence,
                cross: None,
            }),
            identification: None,
            ..scalar()
        };
        let fit = bayesian_var(&spec).unwrap().posterior.unwrap();
        assert_eq!(fit.df, df);
        close(&fit.coefficients, &[coefficient], 2e-12);
        close(&fit.term_covariance, &[variance], 2e-12);
        close(&fit.covariance, &[innovation], 2e-12);
    }
}
