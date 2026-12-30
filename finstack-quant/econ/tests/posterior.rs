//! Posterior state simulation tests check joint paths, conditional Gaussian moments and
//! reported Monte Carlo uncertainty.
//! Fixed controls from reference/posterior.md and its offline base-R calculations.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    KalmanSpec, LinearStateSpec, SamplingSpec, SimulationSmootherSpec, StateInitialization,
    StochasticVolatilitySpec, VolatilityPrior, simulation_smoother, stochastic_volatility,
};

fn close(actual: f64, target: f64, tolerance: f64) {
    assert!(
        (actual - target).abs() <= tolerance,
        "{actual} differs from {target} by more than {tolerance}"
    );
}

fn scalar() -> SimulationSmootherSpec {
    SimulationSmootherSpec {
        model: LinearStateSpec {
            system: KalmanSpec {
                initial_mean: vec![0.],
                initial_covariance: vec![1.],
                transition: vec![1.],
                state_offset: vec![0.],
                process_covariance: vec![0.1],
                observation: vec![1.],
                observation_offset: vec![0.],
                measurement_covariance: vec![1.],
                horizon: 0,
            },
            y: vec![2.],
            observed: vec![true],
            initialization: StateInitialization::Explicit,
            cross: None,
            observation_path: None,
            regularization: 0.,
        },
        sampling: SamplingSpec {
            chains: 3,
            burn_in: 0,
            thin: 1,
            draws: 2048,
            seed: 47,
            retain: false,
        },
    }
}

#[test]
fn simulation_draws_recover_the_normal_posterior_and_monte_carlo_error() -> Result<()> {
    let fit = simulation_smoother(&scalar())?;
    assert_eq!(fit.chains.len(), 3);
    assert_eq!(fit.chains[2].stream, 4);
    assert_eq!(fit.chains[2].retained, 2048);
    assert!(fit.paths.is_none());
    close(fit.conditional_mean[0], 1., 1e-12);
    close(fit.conditional_covariance[0], 0.5, 1e-12);
    close(fit.summary.mean[0], 1., 0.065);
    close(fit.summary.variance.unwrap()[0], 0.5, 0.07);
    assert!((3000.0..=6144.).contains(&fit.summary.ess[0].unwrap()));
    assert!((0.007..0.016).contains(&fit.summary.mcse[0].unwrap()));
    assert!((0.999..1.01).contains(&fit.summary.r_hat[0].unwrap()));
    assert_eq!(fit.summary.batch_size, 45);
    Ok(())
}

#[test]
fn joint_paths_honor_nonzero_offsets_and_same_date_noise_correlation() -> Result<()> {
    let spec = SimulationSmootherSpec {
        model: LinearStateSpec {
            system: KalmanSpec {
                initial_mean: vec![1.5],
                initial_covariance: vec![0.8],
                transition: vec![0.6],
                state_offset: vec![0.25],
                process_covariance: vec![0.3],
                observation: vec![1.],
                observation_offset: vec![-0.5],
                measurement_covariance: vec![0.5],
                horizon: 1,
            },
            y: vec![1.2, -1.5],
            observed: vec![true, true],
            initialization: StateInitialization::Explicit,
            cross: Some(vec![0.18]),
            observation_path: Some(vec![1., -0.75, 1.]),
            regularization: 0.1,
        },
        sampling: SamplingSpec {
            chains: 2,
            burn_in: 0,
            thin: 1,
            draws: 2048,
            seed: 923,
            retain: false,
        },
    };
    let fit = simulation_smoother(&spec)?;
    close(fit.conditional_mean[0], 1.621102998511377, 1e-11);
    close(fit.conditional_mean[1], 1.262635570993124, 1e-11);
    close(fit.conditional_covariance[0], 0.3349826327355214, 1e-11);
    close(fit.conditional_covariance[1], 0.2198057701850145, 1e-11);
    close(fit.summary.mean[0], 1.621102998511377, 0.065);
    close(fit.summary.mean[1], 1.262635570993124, 0.06);
    close(
        fit.summary.variance.as_ref().unwrap()[0],
        0.3349826327355214,
        0.05,
    );
    close(fit.summary.variance.unwrap()[1], 0.2198057701850145, 0.04);
    close(fit.lag_covariance.unwrap()[0], 0.081661586446445, 0.03);
    Ok(())
}

#[test]
fn exact_observation_survives_cancelling_loadings_on_every_simulated_path() -> Result<()> {
    // Coordinates one and three are identical under the rank-two prior.
    // The noiseless observation therefore pins the second coordinate to
    // zero. The same contrast sets the next date's first coordinate to
    // zero even though the next observation is missing. Both constraints
    // are exact, independent of the simulated innovations.
    let spec = SimulationSmootherSpec {
        model: LinearStateSpec {
            system: KalmanSpec {
                initial_mean: vec![0.; 3],
                initial_covariance: vec![1., 0., 1., 0., 1., 0., 1., 0., 1.],
                transition: vec![1e20, 1., -1e20, 0., 0., 0., 0., 0., 0.],
                state_offset: vec![0.; 3],
                process_covariance: vec![0.; 9],
                observation: vec![1e20, 1., -1e20],
                observation_offset: vec![0.],
                measurement_covariance: vec![0.],
                horizon: 0,
            },
            y: vec![0., 0.],
            observed: vec![true, false],
            initialization: StateInitialization::Explicit,
            cross: None,
            observation_path: None,
            regularization: 0.,
        },
        sampling: SamplingSpec {
            chains: 1,
            burn_in: 0,
            thin: 1,
            draws: 4,
            seed: 47,
            retain: true,
        },
    };
    let paths = simulation_smoother(&spec)?.paths.unwrap();
    assert_eq!(paths.len(), 4);
    for path in paths {
        assert_eq!([path[1], path[3]], [0., 0.]);
    }
    Ok(())
}

#[test]
fn stationary_deterministic_state_crosses_missing_dates_and_storage_is_optional() -> Result<()> {
    let mut spec = scalar();
    spec.sampling = SamplingSpec {
        chains: 2,
        burn_in: 3,
        thin: 2,
        draws: 5,
        seed: 193,
        retain: false,
    };
    spec.model.system.transition = vec![0.5];
    spec.model.system.process_covariance = vec![0.];
    spec.model.system.state_offset = vec![1.];
    spec.model.initialization = StateInitialization::Stationary;
    spec.model.y = vec![2., 57., 2.];
    spec.model.observed = vec![true, false, true];
    let streamed = simulation_smoother(&spec)?;
    spec.sampling.retain = true;
    let kept = simulation_smoother(&spec)?;
    assert_eq!(streamed.summary, kept.summary);
    assert_eq!(streamed.chains, kept.chains);
    assert_eq!(kept.chains[1].iterations, 13);
    assert_eq!(kept.summary.mean, [2., 2., 2.]);
    assert_eq!(kept.summary.ess, [None, None, None]);
    assert_eq!(kept.paths.unwrap(), vec![vec![2., 2., 2.]; 10]);
    Ok(())
}

#[test]
fn improper_unbounded_and_malformed_smoothers_are_rejected() {
    let mut spec = scalar();
    spec.sampling.draws = 0;
    assert!(simulation_smoother(&spec).is_err());
    spec.sampling.draws = usize::MAX;
    spec.sampling.retain = true;
    assert!(simulation_smoother(&spec).is_err());
    spec.sampling.draws = 1;
    spec.model.initialization = StateInitialization::Diffuse { states: vec![0] };
    spec.model.observed = vec![false];
    assert!(simulation_smoother(&spec).is_err());
    spec.model.observed = vec![true];
    spec.model.initialization = StateInitialization::Explicit;
    spec.model.cross = Some(vec![1.]);
    assert!(simulation_smoother(&spec).is_err());
    spec.model.cross = None;
    spec.model.observed.clear();
    assert!(simulation_smoother(&spec).is_err());
}

fn student() -> StochasticVolatilitySpec {
    StochasticVolatilitySpec {
        y: vec![0.7],
        prior: VolatilityPrior {
            mean: -0.3,
            persistence: 0.45,
            sigma: 0.45,
            leverage: -0.5,
            nu: Some(8.),
            widths: vec![0.; 5],
        },
        horizon: 1,
        sampling: SamplingSpec {
            chains: 3,
            burn_in: 200,
            thin: 1,
            draws: 1600,
            seed: 59,
            retain: false,
        },
    }
}

#[test]
fn student_leverage_matches_quadrature_including_the_next_variance() -> Result<()> {
    let fit = stochastic_volatility(&student())?;
    assert_eq!(
        fit.parameters,
        ["mean", "persistence", "sigma", "leverage", "nu"]
    );
    assert_eq!(fit.estimates.mean, [-0.3, 0.45, 0.45, -0.5, 8.]);
    close(fit.log_variance.mean[0], -0.3037944981532987, 0.075);
    close(fit.variance.mean[0], 0.8282324778071612, 0.08);
    close(fit.residuals[0], 0.8384673452549356, 0.06);
    let pred = fit.predictive.unwrap();
    close(pred.mean[0], 0., 0.09);
    close(pred.variance.unwrap()[0], 0.6691290218877965, 0.17);
    assert!(fit.residual_acf.is_none());
    assert!(fit.squared_acf.is_none());
    Ok(())
}

#[test]
fn zero_observation_has_exact_gaussian_tilt_despite_the_mixture_offset() -> Result<()> {
    let spec = StochasticVolatilitySpec {
        y: vec![0.],
        prior: VolatilityPrior {
            mean: 0.,
            persistence: 0.,
            sigma: 0.7,
            leverage: 0.,
            nu: None,
            widths: vec![0.35, 0., 0., 0.],
        },
        horizon: 1,
        sampling: SamplingSpec {
            chains: 3,
            burn_in: 300,
            thin: 1,
            draws: 1800,
            seed: 317,
            retain: false,
        },
    };
    let fit = stochastic_volatility(&spec)?;
    close(fit.estimates.mean[0], -0.06125, 0.095);
    close(fit.estimates.variance.unwrap()[0], 0.1225, 0.045);
    close(fit.log_variance.mean[0], -0.30625, 0.14);
    close(fit.log_variance.variance.unwrap()[0], 0.6125, 0.14);
    close(fit.variance.mean[0], 1., 0.14);
    close(
        fit.predictive.unwrap().variance.unwrap()[0],
        1.2776213132048866,
        0.25,
    );
    assert!(fit.chains[0].parameter_rejections[0] > 0);
    assert_eq!(fit.residuals, [0.]);
    Ok(())
}

#[test]
fn predictive_stream_and_storage_do_not_change_retained_parameters_or_states() -> Result<()> {
    let mut spec = student();
    spec.y = vec![0.1, -0.4, 0., 0.95, -0.8];
    spec.sampling = SamplingSpec {
        chains: 2,
        burn_in: 8,
        thin: 2,
        draws: 24,
        seed: 19,
        retain: false,
    };
    spec.prior.widths = vec![0.4, 0.25, 0.25, 0.2, 0.3];
    spec.horizon = 3;
    let streamed = stochastic_volatility(&spec)?;
    assert!(streamed.draws.is_none());
    assert!(streamed.residual_acf.is_some());
    assert!(streamed.squared_acf.is_some());
    assert_eq!(streamed.chains[1].iterations, 56);
    spec.sampling.retain = true;
    let retained = stochastic_volatility(&spec)?;
    assert_eq!(streamed.chains, retained.chains);
    assert_eq!(streamed.estimates, retained.estimates);
    assert_eq!(streamed.log_variance, retained.log_variance);
    assert_eq!(streamed.variance, retained.variance);
    assert_eq!(streamed.predictive, retained.predictive);
    let rows = retained.draws.unwrap();
    assert_eq!(rows.len(), 48);
    assert_eq!(rows[0].len(), 13);
    spec.horizon = 0;
    let no_forecast = stochastic_volatility(&spec)?;
    assert_eq!(streamed.estimates, no_forecast.estimates);
    assert_eq!(streamed.log_variance, no_forecast.log_variance);
    assert!(no_forecast.predictive.is_none());
    Ok(())
}

#[test]
fn volatility_rejects_boundary_parameters_invalid_priors_and_large_requests() {
    let mut spec = student();
    spec.prior.leverage = 1.;
    assert!(stochastic_volatility(&spec).is_err());
    spec.prior.leverage = 0.;
    spec.prior.persistence = -1.;
    assert!(stochastic_volatility(&spec).is_err());
    spec.prior.persistence = 0.;
    spec.prior.nu = Some(2.);
    assert!(stochastic_volatility(&spec).is_err());
    spec.prior.nu = None;
    assert!(stochastic_volatility(&spec).is_err());
    spec.prior.widths = vec![0.; 4];
    spec.sampling.thin = 0;
    assert!(stochastic_volatility(&spec).is_err());
    spec.sampling.thin = 1;
    spec.horizon = usize::MAX;
    assert!(stochastic_volatility(&spec).is_err());
}

#[test]
fn posterior_volatility_drives_structural_variance_identification() -> Result<()> {
    use finstack_quant_econ::{VarianceShiftMethod, VarianceShiftSpec, variance_shifts};
    let spec = StochasticVolatilitySpec {
        y: vec![0., 0., 0., 0., 2., -2., 2., -2.],
        prior: VolatilityPrior {
            mean: 0.,
            persistence: 0.,
            sigma: 0.7,
            leverage: 0.,
            nu: None,
            widths: vec![0.; 4],
        },
        horizon: 0,
        sampling: SamplingSpec {
            chains: 2,
            burn_in: 200,
            thin: 1,
            draws: 1200,
            seed: 965,
            retain: false,
        },
    };
    let posterior = stochastic_volatility(&spec)?;
    close(posterior.log_variance.mean[0], -0.245, 0.18);
    close(posterior.log_variance.mean[7], 0.464413433213104, 0.16);
    let fit = variance_shifts(&VarianceShiftSpec {
        names: vec!["activity".into(), "spread".into()],
        innovations: vec![
            -1., -2., -1., 2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1.,
        ],
        method: VarianceShiftMethod::Volatility {
            paths: posterior
                .log_variance
                .mean
                .into_iter()
                .map(|x| vec![x])
                .collect(),
        },
        tolerance: 1e-6,
    })?;
    assert!(fit.identified);
    assert_eq!(fit.moments, ["log_variance_0"]);
    close(fit.profiles[0][0], 0.2128240299639312, 0.055);
    close(fit.profiles[1][0], -0.2128240299639312, 0.055);
    Ok(())
}

#[test]
fn diffuse_level_uses_the_likelihood_alone_and_accepts_exact_measurements() -> Result<()> {
    let mut spec = scalar();
    spec.model.initialization = StateInitialization::Diffuse { states: vec![0] };
    let fit = simulation_smoother(&spec)?;
    close(fit.conditional_mean[0], 2., 1e-12);
    close(fit.conditional_covariance[0], 1., 1e-12);
    close(fit.summary.mean[0], 2., 0.09);
    close(fit.summary.variance.unwrap()[0], 1., 0.13);
    spec.model.system.measurement_covariance = vec![0.];
    spec.sampling = SamplingSpec {
        chains: 1,
        burn_in: 0,
        thin: 1,
        draws: 4,
        seed: 11,
        retain: true,
    };
    let exact = simulation_smoother(&spec)?;
    close(exact.conditional_covariance[0], 0., 1e-12);
    for path in exact.paths.unwrap() {
        close(path[0], 2., 1e-12);
    }
    Ok(())
}

fn diffuse_regression() -> SimulationSmootherSpec {
    SimulationSmootherSpec {
        model: LinearStateSpec {
            system: KalmanSpec {
                initial_mean: vec![7., 0.25],
                initial_covariance: vec![9., 0.2, 0.2, 0.5],
                transition: vec![1., 0., 0., 1.],
                state_offset: vec![0., 0.],
                process_covariance: vec![0.; 4],
                observation: vec![1., 0.],
                observation_offset: vec![-0.3],
                measurement_covariance: vec![0.4],
                horizon: 0,
            },
            y: vec![1.2, 88., 3.8, 6.],
            observed: vec![true, false, true, true],
            initialization: StateInitialization::Diffuse { states: vec![0] },
            observation_path: Some(vec![1., 0., 1., 1., 1., 2., 1., 3.]),
            cross: None,
            regularization: 0.,
        },
        sampling: SamplingSpec {
            chains: 2,
            burn_in: 0,
            thin: 1,
            draws: 2048,
            seed: 951,
            retain: false,
        },
    }
}

#[test]
fn flat_intercept_and_finite_slope_match_static_gaussian_regression() -> Result<()> {
    let fit = simulation_smoother(&diffuse_regression())?;
    close(fit.conditional_mean[0], 1.690243902439025, 1e-11);
    close(fit.conditional_mean[7], 1.365853658536585, 1e-11);
    close(fit.conditional_covariance[0], 0.3365853658536586, 1e-11);
    close(fit.conditional_covariance[1], -0.12195121951219515, 1e-11);
    close(fit.conditional_covariance[3], 0.07317073170731708, 1e-11);
    close(fit.summary.mean[2], 1.690243902439025, 0.065);
    close(fit.summary.mean[5], 1.365853658536585, 0.032);
    let variance = fit.summary.variance.unwrap();
    close(variance[0], 0.3365853658536586, 0.055);
    close(variance[7], 0.07317073170731708, 0.013);
    close(fit.lag_covariance.unwrap()[1], -0.12195121951219515, 0.024);
    Ok(())
}

#[test]
fn diffuse_trend_with_correlated_shocks_matches_joint_precision_projection() -> Result<()> {
    let mut spec = diffuse_regression();
    spec.model.initialization = StateInitialization::Diffuse { states: vec![0, 1] };
    spec.model.system.transition = vec![1., 1., 0., 1.];
    spec.model.system.process_covariance = vec![0.1, 0., 0., 0.03];
    spec.model.system.observation_offset = vec![0.];
    spec.model.system.measurement_covariance = vec![0.5];
    spec.model.cross = Some(vec![0.02, -0.01]);
    spec.model.observation_path = None;
    spec.model.y = vec![2., 99., 4., 5.25];
    let fit = simulation_smoother(&spec)?;
    close(fit.conditional_mean[0], 1.968456375838924, 1e-10);
    close(fit.conditional_mean[3], 1.071476510067115, 1e-10);
    close(fit.conditional_mean[6], 5.182885906040267, 1e-10);
    close(fit.conditional_covariance[0], 0.4703489932885908, 1e-10);
    close(fit.conditional_covariance[1], -0.1790738255033559, 1e-10);
    close(fit.conditional_covariance[11], 0.15261744966442972, 1e-10);
    close(fit.summary.mean[0], 1.968456375838924, 0.08);
    close(fit.summary.mean[6], 5.182885906040267, 0.07);
    close(fit.summary.variance.unwrap()[3], 0.1402550335570471, 0.024);
    let lag = fit.lag_covariance.unwrap();
    close(lag[0], 0.2662281879194631, 0.05);
    close(lag[1], -0.05193288590604037, 0.026);
    close(lag[2], -0.1678120805369129, 0.035);
    close(lag[9], 0.15100671140939612, 0.033);
    Ok(())
}

#[test]
fn enough_measurements_do_not_resolve_an_unobserved_flat_slope() {
    let mut spec = diffuse_regression();
    spec.model.initialization = StateInitialization::Diffuse { states: vec![0, 1] };
    spec.model.observation_path = None;
    let error = simulation_smoother(&spec).unwrap_err();
    assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
    assert!(error.to_string().contains("not identified"));
}
