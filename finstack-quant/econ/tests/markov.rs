//! Regime switching checks follow the observation update and next prior, including centered
//! autoregressive dynamics.
//! Hamilton filter controls from complete path enumeration in reference/markov.R.

use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    SimulationSpec, SwitchingForecast, SwitchingParameters, SwitchingSpec, markov_switching,
};

fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() < tolerance,
        "{actual} vs {expected}"
    );
}
fn compare(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        near(a, b, tolerance);
    }
}

fn known() -> SwitchingSpec {
    SwitchingSpec {
        y: vec![0.],
        names: vec![],
        x: vec![],
        periods: None,
        regimes: 2,
        lags: 0,
        switching_variance: false,
        switching_ar: false,
        initial: Some(vec![0.5, 0.5]),
        train_rows: None,
        forecast: None,
        parameters: Some(SwitchingParameters {
            coefficients: vec![vec![0.], vec![1.]],
            ar: vec![],
            variances: vec![0.45511961331341866],
            transition: vec![vec![0.9, 0.1], vec![0.2, 0.8]],
        }),
    }
}

#[test]
fn likelihood_ratio_three_gives_the_prescribed_update_and_next_prior() -> Result<()> {
    let fit = markov_switching(&known())?;
    compare(&fit.predicted[0], &[0.5, 0.5], 1e-11);
    compare(&fit.filtered[0], &[0.75, 0.25], 1e-11);
    compare(&fit.next, &[0.725, 0.275], 1e-11);
    near(fit.log_likelihood, -0.9308061372245149, 1e-11);
    assert_eq!(fit.durations, [Some(10.), Some(5.)]);
    assert_eq!(fit.score_norm, None);
    Ok(())
}

fn centered() -> SwitchingSpec {
    SwitchingSpec {
        y: vec![-0.7, 0.3, 1.2, -0.4, 0.8],
        names: vec!["driver".into()],
        x: vec![0.5, -0.1, 0.7, 1., -0.3],
        periods: Some(vec![25, 26, 27, 28, 29]),
        regimes: 2,
        lags: 2,
        switching_variance: true,
        switching_ar: true,
        initial: Some(vec![0.4, 0.6]),
        train_rows: None,
        forecast: None,
        parameters: Some(SwitchingParameters {
            coefficients: vec![vec![-0.8, 0.2], vec![1.1, -0.4]],
            ar: vec![vec![0.4, -0.1], vec![-0.3, 0.15]],
            variances: vec![0.5, 1.2],
            transition: vec![vec![0.8, 0.2], vec![0.3, 0.7]],
        }),
    }
}

fn first_column(values: &[Vec<f64>]) -> Vec<f64> {
    values.iter().map(|row| row[0]).collect()
}

#[test]
fn centered_ar_two_matches_all_thirty_two_state_sequences() -> Result<()> {
    let fit = markov_switching(&centered())?;
    assert_eq!(fit.periods, [27, 28, 29]);
    assert_eq!(fit.first, 2);
    assert_eq!(fit.histories, 8);
    compare(
        &fit.contributions,
        &[-1.676201433923859, -1.00817929460959, -1.992947614256231],
        1e-11,
    );
    near(fit.log_likelihood, -4.67732834278968, 1e-11);
    compare(
        &first_column(&fit.predicted),
        &[0.55, 0.4011552527545417, 0.5871342837429451],
        1e-11,
    );
    compare(
        &first_column(&fit.filtered),
        &[0.2023105055090833, 0.57426856748589, 0.1243652783863818],
        1e-11,
    );
    compare(
        &first_column(&fit.smoothed),
        &[0.1630477611833215, 0.394997652308566, 0.1243652783863818],
        1e-11,
    );
    Ok(())
}

#[test]
fn three_states_with_forbidden_edge_match_eighty_one_paths() -> Result<()> {
    let mut spec = known();
    spec.regimes = 3;
    spec.y = vec![-1., -0.1, 1., 0.4];
    spec.initial = None;
    spec.parameters = Some(SwitchingParameters {
        coefficients: vec![vec![-1.], vec![0.], vec![1.]],
        ar: vec![],
        variances: vec![0.49],
        transition: vec![vec![0.6, 0.4, 0.], vec![0.2, 0.5, 0.3], vec![0.1, 0.3, 0.6]],
    });
    let fit = markov_switching(&spec)?;
    compare(
        &fit.initial,
        &[0.282051282051282, 0.4102564102564102, 0.3076923076923077],
        1e-11,
    );
    near(fit.log_likelihood, -4.826167223092058, 1e-11);
    compare(
        &fit.smoothed[0],
        &[0.5750711992727641, 0.4122719594844244, 0.01265684124281134],
        1e-11,
    );
    compare(
        &fit.smoothed[1],
        &[0.1140274268803271, 0.7982972601348609, 0.08767531298481172],
        1e-11,
    );
    compare(
        &fit.smoothed[2],
        &[0.008508064436216926, 0.4136545007222816, 0.5778374348415012],
        1e-11,
    );
    compare(
        &fit.smoothed[3],
        &[0.0300527333598929, 0.4885273174068324, 0.4814199492332745],
        1e-11,
    );
    Ok(())
}

fn sample() -> SwitchingSpec {
    SwitchingSpec {
        y: vec![
            -2., -1.4, -1.8, 1.4, 1.9, 2.3, 1.7, -2.3, -1.8, -1.6, 2.3, 1.8, 1.6, -1.9,
        ],
        names: vec![],
        x: vec![],
        periods: None,
        regimes: 2,
        lags: 0,
        switching_variance: false,
        switching_ar: false,
        initial: None,
        train_rows: None,
        parameters: None,
        forecast: None,
    }
}

#[test]
fn em_regression_and_likelihood_refinement_match_full_path_fits() -> Result<()> {
    let mut spec = sample();
    spec.names = vec!["driver".into()];
    spec.x = vec![-1., 0., 1., 1., -1., 0., 1., -1., 0., 1., 1., -1., 0., 1.];
    for (switching, likelihood, variance) in [
        (false, -10.393835697013326, vec![0.07464285687645124]),
        (
            true,
            -10.004364074547842,
            vec![0.05042016808943654, 0.09886554584253618],
        ),
    ] {
        spec.switching_variance = switching;
        let fit = markov_switching(&spec)?;
        assert!(fit.em_iterations > 0);
        assert!(fit.iterations > 0);
        assert!(fit.score_norm.unwrap() < 1e-5);
        near(fit.log_likelihood, likelihood, 1e-6);
        compare(&fit.parameters.variances, &variance, 2e-5);
        compare(
            &fit.parameters.coefficients[0],
            &[-1.8529411759439984, 0.17058823365530207],
            2e-5,
        );
        compare(
            &fit.parameters.coefficients[1],
            &[1.8617647034613156, -0.03235294125151251],
            2e-5,
        );
        near(fit.parameters.transition[0][1], 0.2782645474457626, 2e-5);
        near(fit.parameters.transition[1][0], 0.3295612759925758, 2e-5);
    }
    Ok(())
}

#[test]
fn common_and_switching_ar_models_match_full_path_fits() -> Result<()> {
    let mut spec = sample();
    spec.lags = 1;
    let common = markov_switching(&spec)?;
    near(common.log_likelihood, -10.716119634001029, 1e-6);
    compare(
        &first_column(&common.parameters.coefficients),
        &[-1.8386703257172063, 1.8598684784372983],
        2e-5,
    );
    compare(&common.parameters.ar[0], &[-0.09400067551373745], 2e-5);
    near(common.parameters.transition[0][1], 0.385818317260579, 2e-5);
    near(common.parameters.transition[1][0], 0.3363630721615217, 2e-5);
    compare(&common.parameters.variances, &[0.08239705544332815], 2e-5);
    spec.switching_ar = true;
    spec.switching_variance = true;
    let switching = markov_switching(&spec)?;
    near(switching.log_likelihood, -10.439519867372633, 1e-6);
    compare(
        &first_column(&switching.parameters.coefficients),
        &[-1.8522078943236246, 1.8395194068657963],
        2e-5,
    );
    compare(
        &first_column(&switching.parameters.ar),
        &[-0.1069791362586796, 0.03118393902063764],
        2e-5,
    );
    compare(
        &switching.parameters.variances,
        &[0.05628685086928445, 0.09980673813756273],
        2e-5,
    );
    near(
        switching.parameters.transition[0][1],
        0.41085626538541187,
        2e-5,
    );
    near(
        switching.parameters.transition[1][0],
        0.3376518657733405,
        2e-5,
    );
    assert!(switching.score_norm.unwrap() < 1e-5);
    Ok(())
}

fn prediction(retain_draws: bool) -> SwitchingForecast {
    SwitchingForecast {
        horizon: 2,
        x: vec![0.4, -0.5],
        level: 0.8,
        simulation: SimulationSpec {
            seed: 729,
            replications: 65536,
            retain_draws,
        },
    }
}

#[test]
fn simulated_forecast_matches_exact_gaussian_mixture_and_retention_replays() -> Result<()> {
    let mut spec = centered();
    spec.forecast = Some(prediction(false));
    let summary = markov_switching(&spec)?.forecast.unwrap();
    assert_eq!(summary.periods, [30, 31]);
    assert!(summary.draws.is_none());
    compare(
        &first_column(&summary.probabilities),
        &[0.3621826391931908, 0.4810913195965954],
        1e-11,
    );
    compare(
        &summary.mean,
        &[0.3793109690072677, 0.2325172521047489],
        0.035,
    );
    near(summary.standard_deviation[0], 1.248393250812626, 0.035);
    near(summary.lower[0], -1.1989659278062044, 0.055);
    near(summary.median[0], 0.3148604186834064, 0.055);
    near(summary.upper[0], 2.055764813771044, 0.055);
    spec.forecast = Some(prediction(true));
    let retained = markov_switching(&spec)?.forecast.unwrap();
    assert_eq!(summary.mean, retained.mean);
    assert_eq!(summary.standard_deviation, retained.standard_deviation);
    assert_eq!(summary.lower, retained.lower);
    assert_eq!(summary.median, retained.median);
    assert_eq!(summary.upper, retained.upper);
    let draws = retained.draws.unwrap();
    assert_eq!(draws.len(), 65536);
    assert_eq!(draws[0].len(), 2);
    Ok(())
}

#[test]
fn observed_training_prefix_is_frozen_when_filtering_later_dates() -> Result<()> {
    let mut spec = sample();
    spec.lags = 1;
    spec.train_rows = Some(14);
    let fit = markov_switching(&spec)?;
    spec.y.extend([-1.9, 2.5, 1.3]);
    let updated = markov_switching(&spec)?;
    assert_eq!(fit.parameters, updated.parameters);
    assert_eq!(fit.filtered, updated.filtered[..13]);
    near(updated.log_likelihood, -10.716119634001029, 1e-6);
    Ok(())
}

#[test]
fn handles_structural_zeros_without_introducing_possible_transitions() -> Result<()> {
    let mut spec = known();
    spec.parameters.as_mut().unwrap().transition = vec![vec![1., 0.], vec![0., 1.]];
    spec.initial = None;
    assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
    spec.initial = Some(vec![0., 1.]);
    spec.y = vec![-200., 3., 0.];
    let fit = markov_switching(&spec)?;
    assert_eq!(fit.durations, [None, None]);
    assert_eq!(fit.filtered, vec![vec![0., 1.]; 3]);
    assert_eq!(fit.smoothed, vec![vec![0., 1.]; 3]);
    Ok(())
}

#[test]
fn rejects_invalid_transition_rows_and_regime_dimensions() {
    for row in [
        vec![0., 0.],
        vec![-0.5, 1.5],
        vec![1., 0.1],
        vec![1., f64::NAN],
        vec![1.],
    ] {
        let mut spec = known();
        spec.parameters.as_mut().unwrap().transition[0] = row;
        assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
    }
    let mut spec = centered();
    spec.switching_ar = false;
    assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
    spec = centered();
    spec.periods = Some(vec![10, 11, 12, 14, 15]);
    assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
    spec = sample();
    spec.y = vec![1.; 14];
    assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
    spec = sample();
    spec.regimes = 1;
    assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
}

#[test]
fn preflights_history_explosion_and_draw_buffers() {
    for p in [24, 72] {
        let mut spec = sample();
        spec.y = vec![1.; 100];
        spec.lags = p;
        assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
    }
    let mut spec = centered();
    let mut forecast = prediction(true);
    forecast.simulation.replications = 3_000_000;
    spec.forecast = Some(forecast);
    assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
    let mut forecast = prediction(false);
    forecast.x.pop();
    spec.forecast = Some(forecast);
    assert!(matches!(markov_switching(&spec), Err(Error::Validation(_))));
}

#[test]
fn stationary_prior_excludes_transient_states_even_after_an_extreme_observation() -> Result<()> {
    let mut spec = known();
    spec.initial = None;
    spec.y = vec![-100., -200.];
    spec.parameters.as_mut().unwrap().transition = vec![vec![0.9, 0.1], vec![0., 1.]];
    let fit = markov_switching(&spec)?;
    assert_eq!(fit.initial, vec![0., 1.]);
    assert_eq!(fit.filtered, vec![vec![0., 1.]; 2]);
    assert_eq!(fit.durations, vec![Some(10.), None]);
    Ok(())
}

#[test]
fn overlapping_states_retain_uncertainty_after_likelihood_refinement() -> Result<()> {
    let mut spec = sample();
    spec.y = vec![
        -1.1, -0.3, -0.8, 0.25, 0.9, 1.5, 0.55, -0.75, 0.2, -0.6, 0.15, 1.1, 0.8, -0.4,
    ];
    let fit = markov_switching(&spec)?;
    near(fit.log_likelihood, -14.703101733210037, 1e-6);
    near(fit.parameters.transition[0][1], 0.2659575708843481, 2e-5);
    near(fit.parameters.transition[1][0], 0.4023495567732386, 2e-5);
    compare(
        &first_column(&fit.parameters.coefficients),
        &[-0.4294082207333343, 0.8327027449523011],
        2e-5,
    );
    compare(&fit.parameters.variances, &[0.1963633353399943], 2e-5);
    compare(
        &first_column(&fit.smoothed),
        &[
            0.999913683529,
            0.992138909919,
            0.999147118061,
            0.476047839991,
            0.00824052841,
            0.000099115758,
            0.115548754058,
            0.997527772939,
            0.834025319576,
            0.996296954038,
            0.630709754688,
            0.002952769808,
            0.025212049266,
            0.970431949049,
        ],
        2e-5,
    );
    Ok(())
}
