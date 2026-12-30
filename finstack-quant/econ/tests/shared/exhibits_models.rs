//! Model exhibit checks keep bootstrap bounds in quantile order and align fitted values
//! with responses.
//! Direct views of estimated models. Independent targets in reference/exhibits.md.
use super::spec;
use finstack_quant_core::Result;
use finstack_quant_econ::{
    BootstrapSpec, ExhibitData, ExhibitInterval, ExhibitLinearView, ExhibitSpec, ExhibitStateView,
    GarchModel, GarchSpec, QuantileSpec, RegimeSpec, bvar, conditional_var, count_regression,
    exhibit, fixed_effects, garch, hp, iv, kalman, linear_states, logit, markov_switching, pca,
    quantile, regime, robust, sarima, schema::ARTIFACTS, seasonal_adjustment, static_factors,
    volatility_forecast,
};
use serde::de::DeserializeOwned;

pub(super) fn example<S: DeserializeOwned>(name: &str) -> S {
    let suffix = format!("/{name}_spec.schema.json");
    let mut schema = ARTIFACTS
        .iter()
        .find(|a| a.relative_path.ends_with(&suffix))
        .unwrap()
        .generate()
        .unwrap();
    serde_json::from_value(schema["examples"][0].take()).unwrap()
}

#[test]
fn quantile_term_paths_keep_quantile_major_bootstrap_bounds() -> Result<()> {
    let fit = quantile(
        &[0., 1., 0., 1., 0., 1., 0., 1., 0., 1.],
        &[0., 2., 1., 4., 2., 8., 3., 15., 4., 19.],
        &QuantileSpec {
            names: vec!["dose".into()],
            intercept: true,
            quantiles: vec![0.25, 0.75],
            bootstrap: Some(BootstrapSpec {
                seed: 11,
                replications: 24,
                level: 0.9,
                clusters: Some(vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4]),
            }),
        },
    )?;
    let request = ExhibitSpec {
        variables: Some(vec!["dose".into()]),
        level: Some(0.9),
        ..spec(ExhibitData::Quantile {
            fit: Box::new(fit),
            units: vec!["mg".into(), "mg/dose".into()],
        })
    };
    let figure = exhibit(&request)?;
    let s = &figure.panels[0].series[0];
    assert_eq!(s.x, [0.25, 0.75]);
    assert_eq!(s.unit, "mg/dose");
    assert!((s.y[1].unwrap() - 12.).abs() < 1e-10);
    let b = s.band.as_ref().unwrap();
    assert_eq!(b.kind, ExhibitInterval::Confidence);
    assert!((b.lower[1].unwrap() - 3.45).abs() < 1e-10);
    assert!((b.upper[0].unwrap() - 12.).abs() < 1e-10);
    assert!(
        exhibit(&ExhibitSpec {
            level: Some(0.95),
            ..request
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn fitted_outcomes_preserve_response_scale_and_row_order() -> Result<()> {
    let binary = logit(
        &[0., 0., 0., 0., 1., 1., 1., 1.],
        &[1., 0., 0., 0., 0., 1., 1., 1.],
        &example("logit"),
    )?;
    let figure = exhibit(&spec(ExhibitData::Logit(Box::new(binary))))?;
    let path = &figure.panels[0].series[0];
    assert_eq!(path.x, [0., 1., 2., 3., 4., 5., 6., 7.]);
    assert!((path.y[0].unwrap() - 0.25).abs() < 1e-9);
    assert!((path.y[7].unwrap() - 0.75).abs() < 1e-9);
    let counts = count_regression(&example("count"))?;
    let figure = exhibit(&spec(ExhibitData::Count(Box::new(counts))))?;
    assert_eq!(figure.panels[0].unit, "count");
    assert!((figure.panels[0].series[0].y[2].unwrap() - 2.).abs() < 1e-9);
    let huber = robust(
        &[0., 0., 1., 1., 2., 2.],
        &[1., 3., 3., 5., 5., 7.],
        &example("robust"),
    )?;
    let figure = exhibit(&spec(ExhibitData::Robust {
        fit: Box::new(huber),
        unit: "USD".into(),
    }))?;
    assert_eq!(figure.panels[0].label, "fitted");
    assert!((figure.panels[0].series[0].y[4].unwrap() - 6.).abs() < 1e-9);
    assert_eq!(figure.panels[2].unit, "ratio");
    Ok(())
}

#[test]
fn iv_and_absorbed_estimates_retain_model_and_term_names() -> Result<()> {
    let panel = fixed_effects(
        &[0., 1., 0., 1., 0., 1., 0., 1.],
        &[0., 1., 2., 5., 7., 8., 3., 6.],
        &example("fe"),
    )?;
    let fit = exhibit(&spec(ExhibitData::FixedEffects {
        fit: Box::new(panel),
        unit: "mg".into(),
        view: ExhibitLinearView::Coefficients,
    }))?;
    assert_eq!(fit.model, "fixed_effects");
    let s = &fit.panels[0].series[0];
    assert_eq!(s.x_labels.as_ref().unwrap(), &["dose"]);
    assert!((s.y[0].unwrap() - 2.).abs() < 1e-10);
    let two_stage = iv(
        &[],
        &[0., 2., 2., 4., 4., 6., 6., 8.],
        &[0., 0., 1., 1., 1., 1., 2., 2.],
        &[0., 0., 0., 0., 1., 1., 1., 1.],
        &example("iv"),
    )?;
    let fit = exhibit(&spec(ExhibitData::Iv {
        fit: Box::new(two_stage),
        unit: "mg".into(),
        view: ExhibitLinearView::Coefficients,
    }))?;
    assert_eq!(fit.model, "iv");
    let s = &fit.panels[0].series[0];
    assert_eq!(s.x_labels.as_ref().unwrap(), &["intercept", "dose"]);
    assert!((s.y[1].unwrap() - 4.).abs() < 1e-10);
    Ok(())
}

#[test]
fn decompositions_keep_units_categories_and_historical_dates() -> Result<()> {
    let filter = hp(&serde_json::from_str(
        r#"{"periods":[-1,0,1],"y":[1,3,5],"lambda":1600,"iterations":1}"#,
    )
    .unwrap())?;
    let fit = exhibit(&ExhibitSpec {
        groups: Some(vec!["cycle".into()]),
        ..spec(ExhibitData::Hp {
            fit: Box::new(filter),
            variable: "output".into(),
            unit: "USD".into(),
        })
    })?;
    let cycle = &fit.panels[0].series[0];
    assert_eq!(cycle.x, [-1., 0., 1.]);
    assert!(cycle.y[0].unwrap().abs() < 1e-10);
    let seasonal = seasonal_adjustment(&example("seasonal"))?;
    let fit = exhibit(&spec(ExhibitData::Seasonal {
        fit: Box::new(seasonal),
        unit: "USD".into(),
    }))?;
    assert_eq!(fit.panels.len(), 6);
    assert_eq!(fit.panels[0].label, "original");
    assert!((fit.panels[0].series[0].y[2].unwrap() - 17.).abs() < 1e-10);
    let components = pca(&[-1., -2., 0., 0., 1., 2.], &example("pca"))?;
    let fit = exhibit(&spec(ExhibitData::Pca(Box::new(components))))?;
    assert!((fit.panels[0].series[0].y[0].unwrap() - 1.).abs() < 1e-10);
    let factors = static_factors(&example("static_factor"))?;
    let fit = exhibit(&spec(ExhibitData::StaticFactor {
        fit: Box::new(factors),
        units: vec!["kg".into(), "USD".into()],
    }))?;
    assert_eq!(fit.panels[1].unit, "USD");
    assert!((fit.panels[1].series[0].y[0].unwrap() + 2.).abs() < 1e-10);
    assert!(fit.panels[1].series[1].y[2].unwrap().abs() < 1e-10);
    Ok(())
}

#[test]
fn posterior_bands_are_predictive_and_scenarios_have_calendar_axes() -> Result<()> {
    let posterior = bvar(&example("bvar"))?;
    let request = ExhibitSpec {
        variables: Some(vec!["inflation".into()]),
        level: Some(0.8),
        ..spec(ExhibitData::Bvar {
            fit: Box::new(posterior),
            units: vec!["percent".into(), "bp".into()],
        })
    };
    let fit = exhibit(&request)?;
    let s = &fit.panels[0].series[0];
    assert_eq!(s.x, [1., 2.]);
    assert_eq!(s.unit, "bp");
    let b = s.band.as_ref().unwrap();
    assert_eq!(b.kind, ExhibitInterval::Prediction);
    assert_eq!(b.level, Some(0.8));
    assert!(
        exhibit(&ExhibitSpec {
            level: Some(0.9),
            ..request
        })
        .is_err()
    );
    let forecasts = conditional_var(&example("conditional_var"))?;
    let fit = exhibit(&spec(ExhibitData::ConditionalVar {
        fit: Box::new(forecasts),
        units: vec!["decimal".into()],
    }))?;
    // The quarterly path includes the last released decision quarter,
    // as well as the lead-one target. Its level is a given input.
    assert_eq!(fit.panels[0].series[0].x, [12., 13.]);
    assert_eq!(fit.panels[0].series[0].y[0], Some(0.02));
    assert_eq!(fit.panels[0].series[0].group.as_deref(), Some("base"));
    assert_eq!(fit.panels[0].series[1].group.as_deref(), Some("stress"));
    let seasonal = sarima(&example("sarima"))?;
    let request = spec(ExhibitData::Sarima {
        fit: Box::new(seasonal),
        unit: "USD".into(),
        variable: "output".into(),
    });
    let fit = exhibit(&request)?;
    assert!((fit.panels[0].series[0].y[1].unwrap() - 1.).abs() < 1e-10);
    assert!(
        exhibit(&ExhibitSpec {
            level: Some(0.95),
            ..request
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn conditional_means_use_the_requested_information_set() -> Result<()> {
    let kalman_fit = kalman(&[Some(12.), None], &example("kalman"))?;
    let data = |view| ExhibitData::Kalman {
        fit: Box::new(kalman_fit.clone()),
        names: vec!["trend".into()],
        units: vec!["USD".into()],
        view,
    };
    let fit = exhibit(&spec(data(ExhibitStateView::Predicted)))?;
    assert_eq!(fit.panels[0].series[0].x, [0., 1.]);
    assert_eq!(fit.panels[0].series[0].y[0], Some(10.));
    let fit = exhibit(&spec(data(ExhibitStateView::Filtered)))?;
    assert!((fit.panels[0].series[0].y[0].unwrap() - 11.).abs() < 1e-10);
    let fit = exhibit(&spec(data(ExhibitStateView::Forecast)))?;
    assert_eq!(fit.panels[0].series[0].x, [1., 2.]);
    assert!((fit.panels[0].series[0].y[1].unwrap() - 11.).abs() < 1e-10);
    let linear = linear_states(&example("linear_state"))?;
    let fit = exhibit(&spec(ExhibitData::LinearState {
        fit: Box::new(linear),
        names: vec!["trend".into()],
        units: vec!["USD".into()],
        view: ExhibitStateView::Smoothed,
    }))?;
    assert!((fit.panels[0].series[0].y[1].unwrap() - 1.).abs() < 1e-10);
    Ok(())
}

#[test]
fn markov_probabilities_preserve_state_order_and_conditioning() -> Result<()> {
    let known = markov_switching(&example("switching"))?;
    let fit = exhibit(&spec(ExhibitData::Switching(Box::new(known))))?;
    assert_eq!(fit.panels[0].label, "state 1");
    let s = &fit.panels[0].series[1];
    assert_eq!(s.group.as_deref(), Some("filtered"));
    assert!((s.y[0].unwrap() - 0.75).abs() < 1e-11);
    let estimated = regime(&RegimeSpec {
        names: vec![],
        x: vec![],
        lags: 0,
        train_rows: 24,
        y: vec![
            -1., 0., 1., 0., -1., 1., 10., -11., 8., -9., 10., -6., 1., -1., 0., 1., -1., 0., 8.,
            -11., 11., -9., 8., -9.,
        ],
    })?;
    let fit = exhibit(&ExhibitSpec {
        groups: Some(vec!["smoothed".into(), "filtered".into()]),
        ..spec(ExhibitData::Regime(Box::new(estimated)))
    })?;
    let states = &fit.panels[0].series;
    assert!((states[0].y[5].unwrap() - 0.80536788098555).abs() < 2e-6);
    assert!((states[1].y[5].unwrap() - 0.96222512822465).abs() < 2e-6);
    Ok(())
}

#[test]
fn gjr_forecasts_keep_variances_separate_from_volatility() -> Result<()> {
    let model = garch(
        &[
            0.003, -0.002, 0.009, 0.009, -0.008, -0.002, 0.002, 0., 0.005, 0.009, -0.007, 0.,
            -0.007, -0.005, -0.007, 0.001, 0.007, 0.008, -0.008, -0.003, -0.003, 0.008, -0.005,
            0.007,
        ],
        &GarchSpec {
            model: GarchModel::GjrGarch,
            ..GarchSpec::default()
        },
    )?;
    let forecasts = volatility_forecast(&model, &example("volatility"))?;
    let fit = exhibit(&spec(ExhibitData::Garch {
        fit: Box::new(model),
        variance_unit: "decimal²".into(),
    }))?;
    assert_eq!(fit.panels[0].unit, "decimal²");
    assert_eq!(fit.panels[0].x_range, [0., 23.]);
    assert_eq!(fit.panels[1].label, "standardized_residuals");
    let request = spec(ExhibitData::VolatilityForecast {
        fit: Box::new(forecasts),
        unit: "decimal".into(),
        variance_unit: "decimal²".into(),
    });
    let fit = exhibit(&request)?;
    assert_eq!(fit.panels[0].x_range, [1., 2.]);
    assert!((fit.panels[0].series[0].y[0].unwrap() - 5.069066681934672e-5).abs() < 1e-10);
    assert_eq!(fit.panels[1].unit, "decimal");
    assert!(
        exhibit(&ExhibitSpec {
            shared_y: true,
            ..request
        })
        .is_err()
    );
    Ok(())
}
