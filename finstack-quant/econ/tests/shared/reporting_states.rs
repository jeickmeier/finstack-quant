//! State report tests retain masked dates on the time axis while excluding their values
//! from the likelihood.
//! Independent scalar, matrix, SVD and statsmodels controls in reference/reporting_states.md.
use super::close;
use finstack_quant_econ::{
    KalmanSpec, LinearStateSpec, PcaSpec, RegimeSpec, ReportBand, ReportModel, ReportOptions,
    ReportSpec, StateInitialization, pca, regime, report,
};

fn request(model: ReportModel) -> ReportSpec {
    ReportSpec {
        model,
        options: None,
        scope: None,
    }
}

fn level() -> KalmanSpec {
    KalmanSpec {
        initial_mean: vec![0.],
        initial_covariance: vec![1.],
        transition: vec![1.],
        state_offset: vec![0.],
        process_covariance: vec![0.25],
        observation: vec![1.],
        observation_offset: vec![0.],
        measurement_covariance: vec![3.],
        horizon: 1,
    }
}

#[test]
fn masked_dates_advance_time_without_entering_the_likelihood() {
    let linear = LinearStateSpec {
        system: level(),
        y: vec![4., -1e30],
        observed: vec![true, false],
        initialization: StateInitialization::Explicit,
        cross: None,
        observation_path: None,
        regularization: 0.,
    };
    for model in [
        ReportModel::Kalman {
            spec: Box::new(level()),
            y: vec![Some(4.), None],
            names: vec!["y".into()],
            states: vec!["level".into()],
        },
        ReportModel::LinearState {
            spec: Box::new(linear.clone()),
            names: vec!["y".into()],
            states: vec!["level".into()],
        },
    ] {
        let out = report(&request(model)).unwrap();
        out.validate().unwrap();
        assert_eq!(out.terms, ["intercept", "level"]);
        assert_eq!(out.rows, [0, 1]);
        assert_eq!(out.n_obs, 2);
        assert_eq!(out.coefficient_band, ReportBand::Unavailable);
        assert_eq!(out.prediction_band, ReportBand::Prediction);
        assert!(out.coefficients[1].std_error.is_none());
        close(out.coefficients[1].estimate, 1.);
        close(out.log_likelihood.unwrap(), -3.612085713764618);
        assert!(out.aic.is_none());
        let f = &out.predictions[0];
        close(f.estimate.unwrap(), 1.);
        close(f.std_error.unwrap(), 2.0615528128088303);
        close(f.lower.unwrap(), -1.0501274463509815);
        close(f.upper.unwrap(), 3.0501274463509818);
        if out.model == "linear_state" {
            close(out.fitted.unwrap()[1], 1.);
        }
    }
    let path = LinearStateSpec {
        observation_path: Some(vec![1., 2., 3.]),
        ..linear
    };
    let model = ReportModel::LinearState {
        spec: Box::new(path),
        names: vec!["y".into()],
        states: vec!["level".into()],
    };
    assert!(report(&request(model)).is_err());
}

#[test]
fn simultaneous_predictions_cover_every_measurement_and_horizon() {
    let mut spec = request(ReportModel::Kalman {
        spec: Box::new(KalmanSpec {
            observation: vec![1., 2.],
            observation_offset: vec![1., -2.],
            measurement_covariance: vec![3., 0., 0., 4.],
            process_covariance: vec![1.],
            horizon: 2,
            ..level()
        }),
        y: vec![None, None],
        names: vec!["a".into(), "b".into()],
        states: vec!["x".into()],
    });
    spec.scope = Some(ReportOptions {
        level: Some(0.95),
        simultaneous: Some(true),
        terms: Some(vec!["x".into(), "intercept".into()]),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    out.validate().unwrap();
    assert_eq!(out.terms, ["x", "intercept"]);
    close(out.coefficients[2].estimate, 2.);
    close(out.coefficients[3].estimate, -2.);
    assert_eq!(out.predictions.len(), 4);
    assert_eq!(out.predictions[1].equation, "b");
    assert_eq!(out.predictions[2].step, 2);
    close(out.predictions[0].lower.unwrap(), -4.585039228559427);
    close(out.predictions[3].upper.unwrap(), 7.990821897649495);
    if let ReportModel::Kalman { states, .. } = &mut spec.model {
        states.clear();
    }
    assert!(report(&spec).is_err());
}

#[test]
fn switching_likelihood_and_criteria_exclude_holdout() {
    let fit = regime(&RegimeSpec {
        names: vec![],
        x: vec![],
        lags: 0,
        train_rows: 24,
        y: vec![
            -1., 0., 1., 0., -1., 1., 10., -11., 8., -9., 10., -6., 1., -1., 0., 1., -1., 0., 8.,
            -11., 11., -9., 8., -9., 3.5, -4.,
        ],
    })
    .unwrap();
    for probability in fit.smoothed.iter().flatten() {
        assert!((0.0..=1.0).contains(probability));
    }
    let mut spec = request(ReportModel::Regime {
        fit: Box::new(fit),
        response: "y".into(),
    });
    let out = report(&spec).unwrap();
    out.validate().unwrap();
    assert_eq!(out.equations, ["y [state 1]", "y [state 2]"]);
    assert_eq!(out.n_obs, 24);
    assert_eq!(out.rows.last(), Some(&23));
    assert_eq!(out.coefficient_band, ReportBand::Unavailable);
    assert!((out.coefficients[0].estimate + 0.0242718125795162).abs() < 2e-6);
    assert!((out.coefficients[1].estimate - 0.0217479631024831).abs() < 2e-5);
    assert!((out.log_likelihood.unwrap() + 67.37583738139641).abs() < 1e-8);
    assert!((out.aic.unwrap() - 146.75167476279282).abs() < 2e-8);
    assert!((out.bic.unwrap() - 153.81999774488048).abs() < 2e-8);
    if let ReportModel::Regime { fit, .. } = &mut spec.model {
        fit.coefficients[0].clear();
    }
    assert!(report(&spec).is_err());
}

#[test]
fn principal_axes_report_scores_and_original_unit_reconstruction() {
    let fit = pca(
        &[-1., -2., 0., 0., 1., 2.],
        &PcaSpec {
            names: vec!["a".into(), "b".into()],
            standardize: false,
            components: Some(1),
            threshold: None,
        },
    )
    .unwrap();
    let mut spec = request(ReportModel::Pca { fit: Box::new(fit) });
    let out = report(&spec).unwrap();
    out.validate().unwrap();
    assert_eq!(out.terms, ["PC1"]);
    assert_eq!(out.equations, ["a", "b"]);
    close(out.coefficients[0].estimate, 0.4472135954999579);
    close(out.coefficients[1].estimate, 0.8944271909999159);
    close(out.design.unwrap()[0], -2.23606797749979);
    close(out.fitted.unwrap()[1], -2.);
    close(out.residuals.unwrap()[1], 0.);
    assert!(out.log_likelihood.is_none());
    spec.options = Some(ReportOptions {
        simultaneous: Some(true),
        ..Default::default()
    });
    assert!(report(&spec).is_err());
}
