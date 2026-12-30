//! Time-varying VAR tests check the training law and frozen forecasts under fixed
//! parameters and recursive loadings.
//! Independent Gaussian, quadrature and triangular controls in reference/tvp_var.R.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    TvpDrift, TvpStability, TvpVarSpec, TvpVolatility, VarSpec, tvp_var, var,
};

fn sample() -> TvpVarSpec {
    TvpVarSpec {
        model: VarSpec {
            names: vec!["growth".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        x: vec![1., 0., 2., 1., 3., 1., 2.],
        training: 4,
        coefficients: None,
        volatility: None,
        response_dates: vec![4, 6],
        stability: TvpStability::All,
        seed: 321,
        burn_in: 0,
        thin: 1,
        draws: 4,
        retain_draws: false,
    }
}

fn pair() -> TvpVarSpec {
    TvpVarSpec {
        model: VarSpec {
            names: vec!["orders".into(), "output".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        x: vec![
            1., 2., 3., 1., 1., -1., 2., 0., 0., 2., 0., -1., 3., 1., 0., 0., 0., 0.,
        ],
        training: 8,
        response_dates: vec![8],
        ..sample()
    }
}

fn drifting() -> TvpVarSpec {
    TvpVarSpec {
        coefficients: Some(TvpDrift {
            initial_sd: 0.3,
            innovation_sd: 0.15,
            innovation_df: None,
        }),
        draws: 2048,
        ..sample()
    }
}

fn close(actual: f64, target: f64, tolerance: f64) {
    assert!(
        (actual - target).abs() <= tolerance,
        "{actual} vs {target} within {tolerance}"
    );
}

#[test]
fn fixed_parameters_recover_the_training_law_and_frozen_forecast() -> Result<()> {
    let s = sample();
    let fit = tvp_var(&s)?;
    assert_eq!(fit.n_obs, 3);
    assert_eq!(fit.retained, 4);
    assert_eq!(fit.rejected, 0);
    assert!(fit.draws.is_empty());
    close(fit.training_coefficients[0], 0.4, 1e-12);
    close(fit.training_covariance[0], 1.4, 1e-12);
    close(fit.forecasts[0], 0.8, 1e-12);
    close(fit.forecasts[1], 0.32, 1e-12);
    close(fit.responses[0].irf[0], 1.183215956619923, 1e-12);
    close(fit.responses[1].irf[1], 0.4732863826479693, 1e-12);
    assert_eq!(fit.responses[1].date, 6);
    assert_eq!(fit.responses[1].fevd, [1., 1.]);
    // Both forecasts now start at 1, with the same four training observations.
    let mut aligned = s;
    aligned.x = vec![1., 0., 2., 1., 3., 1.];
    aligned.response_dates.clear();
    let training = var(&[1., 0., 2., 1.], &aligned.model)?;
    let frozen = tvp_var(&aligned)?;
    close(training.forecasts[1], 0.16, 1e-12);
    close(frozen.forecasts[1], 0.16, 1e-12);
    Ok(())
}

#[test]
fn recursive_loadings_recover_original_covariance_and_fevd() -> Result<()> {
    let fit = tvp_var(&pair())?;
    close(fit.loadings[0], 0.2089767346098416, 1e-12);
    close(fit.covariance[1], 0.6066945606694564, 1e-12);
    close(fit.responses[0].irf[2], 0.3560688812494788, 1e-12);
    close(fit.responses[0].irf[4], 0.572672252179686, 1e-12);
    close(fit.responses[0].fevd[6], 0.1422306286885845, 1e-12);
    Ok(())
}

#[test]
fn coefficient_only_smoother_matches_dense_gaussian_conditioning() -> Result<()> {
    let fit = tvp_var(&drifting())?;
    close(fit.coefficients[0], 0.5367261020682719, 0.04);
    close(fit.coefficients[1], 0.5313192970828657, 0.04);
    close(fit.coefficients[2], 0.554_549_747_568_374, 0.04);
    close(
        fit.terminal.variance.unwrap()[0],
        0.08094864190959898,
        0.016,
    );
    assert!(fit.terminal.mcse[0].is_some());
    close(fit.forecasts[0], 1.109_099_495_136_748, 0.08);
    close(fit.forecasts[1], 0.7769481288754928, 0.11);
    close(fit.responses[0].irf[1], 0.6350628883015929, 0.05);
    close(fit.responses[1].irf[1], 0.6561521100624507, 0.05);
    close(fit.covariance[2], 1.4, 1e-12);
    Ok(())
}

#[test]
fn cross_equation_smoothing_uses_full_training_covariance() -> Result<()> {
    let mut s = pair();
    s.x.truncate(16);
    s.x.extend([2., 1.5, -1., 4.]);
    s.coefficients = drifting().coefficients;
    s.draws = 2048;
    let fit = tvp_var(&s)?;
    close(fit.coefficients[0], 0.1804143358337125, 0.05);
    close(fit.coefficients[2], 0.6406246567893437, 0.05);
    close(fit.coefficients[4], 0.1397438612147347, 0.05);
    close(fit.coefficients[5], -0.1859870831684468, 0.05);
    close(fit.coefficients[6], 0.7610318670117843, 0.05);
    close(fit.coefficients[7], 0.1921128123927293, 0.05);
    Ok(())
}

#[test]
fn loading_conditioned_on_first_shock_matches_marginal_quadrature() -> Result<()> {
    let mut s = pair();
    s.x.truncate(16);
    s.x.extend([2., 1.5]);
    s.volatility = Some(TvpVolatility {
        persistence: 0.6,
        sigma: 0.2,
        sigma_df: None,
        loading_drift: Some(TvpDrift {
            initial_sd: 0.25,
            innovation_sd: 0.1,
            innovation_df: None,
        }),
    });
    s.draws = 1024;
    s.burn_in = 32;
    let fit = tvp_var(&s)?;
    close(fit.loadings[0], 0.3284640662656743, 0.055);
    close(fit.log_variance[1], -0.1086544451771682, 0.075);
    Ok(())
}

#[test]
fn stochastic_covariance_only_matches_log_variance_quadrature() -> Result<()> {
    let s = TvpVarSpec {
        volatility: Some(TvpVolatility {
            persistence: 0.,
            sigma: 0.2,
            sigma_df: None,
            loading_drift: None,
        }),
        draws: 2048,
        burn_in: 64,
        ..sample()
    };
    let fit = tvp_var(&s)?;
    close(fit.coefficients[2], 0.4, 1e-12);
    close(fit.log_variance[0], 0.4080351164375011, 0.055);
    close(fit.log_variance[1], 0.3170666250714329, 0.055);
    close(fit.log_variance[2], 0.3531394967909279, 0.055);
    close(fit.covariance[0], 1.5317002835710234, 0.09);
    close(fit.covariance[1], 1.4008159680445513, 0.09);
    Ok(())
}

#[test]
fn simultaneous_drift_and_stochastic_covariance_match_normal_tilt() -> Result<()> {
    let s = TvpVarSpec {
        coefficients: Some(TvpDrift {
            initial_sd: 0.05,
            innovation_sd: 0.025,
            innovation_df: None,
        }),
        volatility: Some(TvpVolatility {
            persistence: 0.6,
            sigma: 0.2,
            sigma_df: None,
            loading_drift: Some(TvpDrift {
                initial_sd: 0.25,
                innovation_sd: 0.1,
                innovation_df: None,
            }),
        }),
        draws: 1024,
        burn_in: 32,
        ..pair()
    };
    let fit = tvp_var(&s)?;
    close(fit.coefficients[0], 0.3430962343096235, 0.012);
    close(fit.loadings[0], 0.2089767346098416, 0.055);
    close(fit.log_variance[0], 1.034552541358921, 0.075);
    close(fit.log_variance[1], -0.140477573739709, 0.075);
    close(fit.covariance[3], 1.204759414225942, 0.14);
    Ok(())
}

#[test]
fn covariance_hyperpriors_recover_unobserved_walk_moments() -> Result<()> {
    let s = TvpVarSpec {
        coefficients: Some(TvpDrift {
            initial_sd: 0.05,
            innovation_sd: 0.2,
            innovation_df: Some(64),
        }),
        volatility: Some(TvpVolatility {
            persistence: 0.6,
            sigma: 0.2,
            sigma_df: None,
            loading_drift: Some(TvpDrift {
                initial_sd: 0.25,
                innovation_sd: 0.1,
                innovation_df: Some(64),
            }),
        }),
        draws: 512,
        burn_in: 16,
        retain_draws: true,
        ..pair()
    };
    let fit = tvp_var(&s)?;
    close(fit.coefficient_steps[0], 0.04, 0.003);
    close(fit.coefficient_steps[1], 0., 0.002);
    close(fit.coefficient_steps[15], 0.04, 0.003);
    close(fit.loading_steps[0][0], 0.01, 0.001);
    assert!(fit.draws.iter().any(|d| d.coefficient_steps[0] > 0.04));
    assert!(fit.draws.iter().any(|d| d.loading_steps[0][0] < 0.01));
    Ok(())
}

#[test]
fn conditional_innovation_scales_agree_with_marginal_quadrature() -> Result<()> {
    let mut s = TvpVarSpec {
        coefficients: Some(TvpDrift {
            initial_sd: 0.3,
            innovation_sd: 0.15,
            innovation_df: Some(64),
        }),
        draws: 1024,
        burn_in: 32,
        retain_draws: true,
        ..sample()
    };
    let fit = tvp_var(&s)?;
    close(fit.coefficient_steps[0], 0.02246991613458712, 0.0015);
    s.coefficients = None;
    s.volatility = Some(TvpVolatility {
        persistence: 0.,
        sigma: 0.2,
        sigma_df: Some(64),
        loading_drift: None,
    });
    let fit = tvp_var(&s)?;
    close(fit.volatility_steps[0], 0.04001620075068726, 0.003);
    assert!(fit.draws.iter().any(|d| d.volatility_steps[0] > 0.04));
    Ok(())
}

#[test]
fn selection_counts_thinned_paths_and_rejects_an_empty_sample() -> Result<()> {
    let s = TvpVarSpec {
        stability: TvpStability::Terminal,
        draws: 1024,
        ..drifting()
    };
    let fit = tvp_var(&s)?;
    assert!((921..=999).contains(&fit.retained));
    close(fit.stable_probability[2], 1., 1e-12);
    let mut explosive = TvpVarSpec {
        x: vec![1., 2., 4., 9., 0., 0., 0.],
        ..sample()
    };
    let kept = tvp_var(&explosive)?;
    close(kept.training_coefficients[0], 2.19047619047619, 1e-12);
    assert_eq!(kept.stable_probability, [0., 0., 0.]);
    explosive.stability = TvpStability::EveryDate;
    assert!(tvp_var(&explosive).is_err());
    Ok(())
}

#[test]
fn retention_preserves_sampling_and_thinning() -> Result<()> {
    let mut s = TvpVarSpec {
        draws: 4,
        thin: 3,
        burn_in: 2,
        retain_draws: true,
        ..drifting()
    };
    let first = tvp_var(&s)?;
    assert_eq!(first.draws.len(), 4);
    assert_eq!(first.draws[0].iteration, 5);
    assert_eq!(first.draws[3].iteration, 14);
    s.retain_draws = false;
    let bounded = tvp_var(&s)?;
    assert!(bounded.draws.is_empty());
    assert_eq!(bounded.coefficients, first.coefficients);
    assert_eq!(bounded.p50, first.p50);
    Ok(())
}

#[test]
fn invalid_training_sampling_and_priors_are_rejected() {
    for bad in [
        TvpVarSpec {
            draws: 0,
            ..sample()
        },
        TvpVarSpec {
            thin: 0,
            ..sample()
        },
        TvpVarSpec {
            training: 2,
            ..sample()
        },
        TvpVarSpec {
            training: 7,
            ..sample()
        },
        TvpVarSpec {
            response_dates: vec![3],
            ..sample()
        },
        TvpVarSpec {
            response_dates: vec![5, 5],
            ..sample()
        },
        TvpVarSpec {
            draws: usize::MAX,
            ..sample()
        },
        TvpVarSpec {
            coefficients: Some(TvpDrift {
                initial_sd: 0.,
                innovation_sd: 0.1,
                innovation_df: None,
            }),
            ..sample()
        },
        TvpVarSpec {
            volatility: Some(TvpVolatility {
                persistence: 1.,
                sigma: 0.2,
                sigma_df: None,
                loading_drift: None,
            }),
            ..sample()
        },
        TvpVarSpec {
            coefficients: Some(TvpDrift {
                initial_sd: 0.25,
                innovation_sd: 0.1,
                innovation_df: Some(5),
            }),
            ..pair()
        },
        TvpVarSpec {
            volatility: Some(TvpVolatility {
                persistence: 0.5,
                sigma: 0.2,
                sigma_df: Some(2),
                loading_drift: None,
            }),
            ..sample()
        },
        TvpVarSpec {
            volatility: Some(TvpVolatility {
                persistence: 0.5,
                sigma: 0.2,
                sigma_df: Some(64),
                loading_drift: None,
            }),
            ..pair()
        },
    ] {
        assert!(tvp_var(&bad).is_err());
    }
}
