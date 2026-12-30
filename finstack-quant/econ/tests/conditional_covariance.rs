//! Multivariate volatility tests cover parameter-dependent correlation targets and the
//! resulting covariance forecasts.
//! Frozen controls and provenance in reference/conditional_covariance.md.
use finstack_quant_econ::{
    BekkModel, BekkParameters, BekkSpec, DccSpec, GarchMidasParameters, GarchMidasSpec, GarchSpec,
    MidasRelease, VarianceDriver, VolatilitySpec, bekk, dcc, garch_midas,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

#[derive(serde::Deserialize)]
struct Inputs {
    correlation: Vec<Vec<f64>>,
    innovations: Vec<Vec<f64>>,
    returns: Vec<f64>,
    driver: Vec<f64>,
}

fn inputs() -> Inputs {
    serde_json::from_str(include_str!("data/conditional_covariance.json")).unwrap()
}

fn correlation() -> DccSpec {
    DccSpec {
        names: vec!["x".into(), "y".into()],
        frequency: "daily".into(),
        periods: (1..=200).collect(),
        returns: inputs().correlation,
        marginal: GarchSpec::default(),
        constant: false,
        corrected: true,
        forecast: VolatilitySpec {
            horizon: 1,
            seed: 42,
            simulations: 99,
        },
        evaluation: None,
    }
}

#[test]
fn corrected_dcc_matches_independent_parameter_dependent_target_and_forecast() {
    let fit = dcc(&correlation()).unwrap();
    assert!(fit.corrected);
    close(fit.alpha, 0.46589274159904, 1e-5);
    close(fit.beta, 0.40744257216223, 1e-5);
    close(fit.target[1], 0.35329719230696, 1e-5);
    close(fit.correlation_log_likelihood, 63.98354446272, 1e-5);
    assert_eq!(fit.history.len(), 200);
    assert_eq!(fit.history[0].period, 1);
    close(fit.history[0].correlation[1], 0.35329719230696, 1e-5);
    assert_eq!(fit.forecasts[0].period, 201);
    close(fit.forecasts[0].covariance[0], 0.38174786976784, 1e-5);
    close(fit.forecasts[0].covariance[1], 0.14763658015850, 1e-5);
    close(fit.forecasts[0].covariance[3], 0.33751519214289, 1e-5);
}

#[test]
fn orthogonal_innovations_preserve_the_two_marginal_initializations() {
    let mut spec = correlation();
    spec.constant = true;
    assert!(dcc(&spec).is_err());
    spec.corrected = false;
    spec.periods = (1..=12).collect();
    spec.returns = vec![
        vec![1., 0.],
        vec![0., 2.],
        vec![-1., 0.],
        vec![0., -2.],
        vec![1., 0.],
        vec![0., 2.],
        vec![-1., 0.],
        vec![0., -2.],
        vec![1., 0.],
        vec![0., 2.],
        vec![-1., 0.],
        vec![0., -2.],
    ];
    let fit = dcc(&spec).unwrap();
    assert_eq!(fit.history[0].correlation, [1., 0., 0., 1.]);
    close(fit.history[0].covariance[0], 0.5, 1e-14);
    close(fit.history[0].covariance[3], 2., 1e-14);
    assert_eq!(fit.forecasts[0].correlation, [1., 0., 0., 1.]);
}

fn panel() -> BekkSpec {
    BekkSpec {
        names: vec!["x".into(), "y".into()],
        periods: vec![10, 11],
        innovations: vec![vec![2., -1.], vec![-1., 2.]],
        model: BekkModel::Scalar,
        parameters: Some(BekkParameters {
            factor: vec![vec![0.5, 0.], vec![0., 1.]],
            shock: vec![0.5],
            lag: vec![0.5],
        }),
        initial: Some(vec![vec![1., 0.], vec![0., 2.]]),
        horizon: 2,
    }
}

#[test]
fn bekk_filters_observed_shocks_then_integrates_future_shocks() {
    let mut spec = panel();
    let fit = bekk(&spec).unwrap();
    close(fit.log_likelihood, -7.9153527576314, 1e-12);
    close(
        fit.standardized[0][1],
        -std::f64::consts::FRAC_1_SQRT_2,
        1e-14,
    );
    assert_eq!(fit.covariance[1], [[1.5, -0.5], [-0.5, 1.75]]);
    assert_eq!(fit.forecast_periods, [12, 13]);
    assert_eq!(fit.forecasts[0], [[0.875, -0.625], [-0.625, 2.4375]]);
    assert_eq!(fit.forecasts[1], [[0.6875, -0.3125], [-0.3125, 2.21875]]);
    spec.model = BekkModel::Diagonal;
    let params = spec.parameters.as_mut().unwrap();
    params.shock.push(-0.25);
    params.lag.push(0.75);
    let diagonal = bekk(&spec).unwrap();
    close(diagonal.log_likelihood, -8.284008731833, 1e-12);
    close(diagonal.persistence, 0.625, 1e-14);
    assert_eq!(
        diagonal.forecasts[0],
        [[0.875, 0.34375], [0.34375, 2.48046875]]
    );
    assert_eq!(
        diagonal.forecasts[1],
        [[0.6875, 0.0859375], [0.0859375, 2.55029296875]]
    );
}

#[test]
fn bekk_stationary_fits_match_r_in_direct_parameter_coordinates() {
    let mut spec = BekkSpec {
        innovations: inputs().innovations,
        periods: (1..=200).collect(),
        initial: None,
        parameters: None,
        ..panel()
    };
    let scalar = bekk(&spec).unwrap();
    close(scalar.log_likelihood, -404.86409147384, 1e-6);
    close(scalar.parameters.shock[0], 0.48153497240572, 1e-5);
    close(scalar.parameters.lag[0], 0.46600029110317, 1e-5);
    close(scalar.forecasts[0][0][1], 0.095148083128825, 1e-5);
    spec.model = BekkModel::Diagonal;
    let diagonal = bekk(&spec).unwrap();
    close(diagonal.log_likelihood, -402.07385627659, 1e-6);
    close(diagonal.parameters.shock[0], 0.56488077338388, 1e-5);
    close(diagonal.parameters.lag[1], 0.73393834118492, 1e-5);
    close(diagonal.forecasts[1][0][1], 0.10844099028085, 1e-5);
}

#[test]
fn invalid_bekk_contracts_do_not_trigger_covariance_repairs() {
    let mut spec = panel();
    spec.parameters.as_mut().unwrap().shock[0] = 1.;
    spec.parameters.as_mut().unwrap().lag[0] = 0.;
    assert!(bekk(&spec).is_err());
    for initial in [
        vec![vec![0., 0.], vec![0., 2.]],
        vec![vec![1., 1.], vec![1., 1.]],
        vec![vec![1., 1.], vec![0., 1.]],
        vec![vec![1., 2.], vec![2., 1.]],
    ] {
        assert!(
            bekk(&BekkSpec {
                initial: Some(initial),
                ..panel()
            })
            .is_err()
        );
    }
    let mut spec = panel();
    spec.parameters.as_mut().unwrap().factor[0][1] = 0.01;
    assert!(bekk(&spec).is_err());
    let mut spec = panel();
    spec.innovations[1][0] = 2.;
    assert!(bekk(&spec).is_err());
    assert!(
        bekk(&BekkSpec {
            horizon: usize::MAX,
            ..panel()
        })
        .is_err()
    );
}

fn macro_driver() -> GarchMidasSpec {
    GarchMidasSpec {
        periods: vec![2, 3, 4],
        returns: vec![0.01, 0., -0.02],
        driver: VarianceDriver::Macro {
            releases: vec![
                MidasRelease {
                    period: 0,
                    available: 0,
                    value: -1.,
                },
                MidasRelease {
                    period: 1,
                    available: 1,
                    value: 1.,
                },
                MidasRelease {
                    period: 2,
                    available: 3,
                    value: -1.,
                },
            ],
        },
        lags: 2,
        initial_short: 1.5,
        forecast_period: 5,
        parameters: Some(GarchMidasParameters {
            intercept: -9.210340371976182,
            loading: 1.,
            shape: 1.,
            alpha: 0.2,
            beta: 0.5,
        }),
    }
}

#[test]
fn macro_publications_and_revisions_first_affect_the_next_trading_day() {
    let mut spec = macro_driver();
    let fit = garch_midas(&spec).unwrap();
    assert_eq!(fit.publication_days, [[1, 0], [1, 0], [3, 1]]);
    assert_eq!(fit.lag_values, [[1., -1.], [1., -1.], [-1., 1.]]);
    close(fit.short[1], 1.25, 1e-14);
    close(fit.short[2], 0.925, 1e-14);
    close(fit.forecast_variance, 0.00015625, 1e-16);
    close(fit.log_likelihood, 8.28787590387843, 1e-12);
    if let VarianceDriver::Macro { releases } = &mut spec.driver {
        releases.push(MidasRelease {
            period: 1,
            available: 4,
            value: 3.,
        });
        releases.push(MidasRelease {
            period: 2,
            available: 5,
            value: 7.,
        });
    }
    let revised = garch_midas(&spec).unwrap();
    assert_eq!(revised.lag_values, [[1., -1.], [1., -1.], [-1., 1.]]);
    assert_eq!(revised.forecast_lag_values, [-1., 3.]);
    assert_eq!(revised.forecast_publication_days, [3, 4]);
    close(revised.forecast_long, 0.0002718281828459045, 1e-16);
}

#[test]
fn rolling_return_sums_and_completed_price_blocks_match_r() {
    let mut spec = GarchMidasSpec {
        periods: vec![1, 2, 3, 4, 5, 6],
        returns: vec![1., -1., 2., 0., -2., 3.],
        driver: VarianceDriver::Rolling {
            window: 2,
            closes: None,
        },
        lags: 2,
        initial_short: 1.5,
        forecast_period: 7,
        parameters: Some(GarchMidasParameters {
            intercept: 0.,
            loading: 0.1,
            shape: 2.,
            alpha: 0.2,
            beta: 0.5,
        }),
    };
    let fit = garch_midas(&spec).unwrap();
    assert_eq!(fit.periods, [4, 5, 6]);
    assert_eq!(fit.lag_values, [[5., 2.], [4., 5.], [4., 4.]]);
    close(fit.variance[0], 2.23773704646191, 1e-12);
    close(fit.log_likelihood, -7.22817309908624, 1e-12);
    close(fit.forecast_variance, 5.92154269977145, 1e-12);
    spec.driver = VarianceDriver::Fixed {
        blocks: vec![3, 3, 4, 4, 5, 5],
        closes: Some(vec![100., 200., 100., 100., 100., 200., 200.]),
    };
    let fixed = garch_midas(&spec).unwrap();
    assert_eq!(fixed.periods, [5, 6]);
    assert_eq!(fixed.publication_days, [[4, 2], [4, 2]]);
    close(fixed.lag_values[0][1], 0.960906027836401, 1e-14);
    close(fixed.forecast_lag_values[0], 0.480453013918200, 1e-14);
    // R expands each release over every eligible trading date. The two
    // observations share a slow variance but update the multiplier twice.
    close(fixed.variance[0], 1.548_823_033_144_07, 1e-12);
    close(fixed.variance[1], 1.884176123200849, 1e-12);
    close(fixed.log_likelihood, -6.052984922684576, 1e-12);
    close(fixed.forecast_variance, 3.051852668229238, 1e-12);
}

#[test]
fn joint_midas_likelihood_matches_r_nlminb() {
    let data = inputs();
    let spec = GarchMidasSpec {
        periods: (3..=202).collect(),
        returns: data.returns,
        driver: VarianceDriver::Macro {
            releases: (0..=202)
                .zip(data.driver)
                .map(|(period, value)| MidasRelease {
                    period,
                    available: period,
                    value,
                })
                .collect(),
        },
        lags: 3,
        initial_short: 1.,
        forecast_period: 203,
        parameters: None,
    };
    let fit = garch_midas(&spec).unwrap();
    close(fit.parameters.intercept, -8.99608882947227, 1e-5);
    close(fit.parameters.loading, 0.87531626670641, 1e-5);
    close(fit.parameters.shape, 2.34041778043021, 1e-5);
    close(fit.parameters.alpha, 0.29355629299611, 1e-5);
    close(fit.parameters.beta, 0.50581234779339, 1e-5);
    close(fit.log_likelihood, 628.8867903253, 1e-6);
    close(fit.forecast_variance, 2.9402513799481e-5, 1e-10);
}

#[test]
fn midas_rejects_bad_initialization_and_nonstationary_or_ambiguous_inputs() {
    let mut spec = macro_driver();
    spec.initial_short = 0.;
    assert!(garch_midas(&spec).is_err());
    let mut spec = macro_driver();
    spec.parameters.as_mut().unwrap().alpha = 0.5;
    assert!(garch_midas(&spec).is_err());
    let mut spec = macro_driver();
    spec.returns.fill(1.);
    assert!(garch_midas(&spec).is_err());
    let mut spec = macro_driver();
    if let VarianceDriver::Macro { releases } = &mut spec.driver {
        releases.push(MidasRelease {
            period: 1,
            available: 1,
            value: 9.,
        });
    }
    assert!(garch_midas(&spec).is_err());
    for driver in [
        VarianceDriver::Rolling {
            window: 0,
            closes: None,
        },
        VarianceDriver::Fixed {
            blocks: vec![1, 3, 2],
            closes: None,
        },
        VarianceDriver::Rolling {
            window: 1,
            closes: Some(vec![2., 0., 4., 5.]),
        },
    ] {
        assert!(
            garch_midas(&GarchMidasSpec {
                driver,
                ..macro_driver()
            })
            .is_err()
        );
    }
}
