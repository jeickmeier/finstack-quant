//! Diagnostic plots preserve category and observation order and align rolling bands with
//! their terms.
//! Stored estimates only. Independent targets in reference/exhibits.md.
use super::{models::example, spec};
use finstack_quant_core::Result;
use finstack_quant_econ::{
    ArdlBoundsSpec, ArdlSimulationSpec, DrawSummary, ExhibitData, ExhibitInterval, HacKernel,
    RiskForecast, RiskModel, RiskReplaySpec, RollingSpec, ardl_bounds, bayesian_var, censored,
    choice, decompose, dynamic_factor, exhibit, particle_filter, predict_ardl, risk_replay,
    rolling_linear, simulate_ardl, transition_path, tvp_var,
};

#[test]
fn limited_outcomes_preserve_category_and_observation_order() -> Result<()> {
    let probabilities = choice(&example("choice"))?;
    let result = exhibit(&spec(ExhibitData::Choice(Box::new(probabilities))))?;
    assert_eq!(result.panels[0].label, "no");
    assert_eq!(result.panels[1].label, "yes");
    assert_eq!(result.panels[1].series[0].x, [0., 1., 2., 3.]);
    assert!((result.panels[1].series[0].y[3].unwrap() - 0.75).abs() < 1e-9);
    let result = exhibit(&spec(ExhibitData::Censored {
        fit: Box::new(censored(&example("censored"))?),
        unit: "days".into(),
    }))?;
    let s = &result.panels[0].series[0];
    assert_eq!(s.unit, "days");
    assert!(s.y[4].unwrap().abs() < 1e-9);
    Ok(())
}

#[test]
fn rolling_bands_follow_terms_and_original_window_ends() -> Result<()> {
    let fit = rolling_linear(
        &[1., 2., 3., 4., 5., 6., 7., 8.],
        &[1., 4., 3., 8., 9., 8., 10., 13.],
        &RollingSpec {
            names: vec!["market".into()],
            intercept: true,
            level: 0.95,
            window: 4,
            periods: Some(vec![-2, -1, 1, 4, 5, 6, 7, 8]),
            bandwidth: 2,
            kernel: HacKernel::Bartlett,
        },
    )?;
    let result = exhibit(&spec(ExhibitData::Rolling {
        fit: Box::new(fit.clone()),
        units: vec!["points".into(), "ratio".into()],
    }))?;
    let slope = &result.panels[1].series[0];
    assert_eq!(slope.variable, "market");
    assert_eq!(slope.unit, "ratio");
    assert_eq!(slope.x, [4., 5., 6., 7., 8.]);
    assert!((slope.y[0].unwrap() - 2.).abs() < 1e-13);
    assert!((slope.y[4].unwrap() - 1.4).abs() < 1e-13);
    let band = slope.band.as_ref().unwrap();
    assert_eq!(band.kind, ExhibitInterval::Confidence);
    assert_eq!(band.level, Some(0.95));
    assert!(
        exhibit(&spec(ExhibitData::Rolling {
            fit: Box::new(fit),
            units: vec!["points".into()],
        }))
        .is_err()
    );
    Ok(())
}

#[test]
fn forecast_targets_keep_failure_gaps_and_signed_values() -> Result<()> {
    let fit = risk_replay(
        &[1., 1., 1., 1., 1., -1., 1., -2.],
        &RiskReplaySpec {
            periods: vec![20, 21, 22, 23, 24, 25, 26, 27],
            confidence: 0.75,
            window: 5,
            bandwidth: 0,
            expanding: false,
            model: RiskModel::External(vec![
                RiskForecast {
                    period: 27,
                    issued: 26,
                    var: 0.,
                    es: None,
                },
                RiskForecast {
                    period: 25,
                    issued: 24,
                    var: 0.,
                    es: None,
                },
            ]),
        },
    )?;
    let result = exhibit(&spec(ExhibitData::RiskReplay {
        fit: Box::new(fit),
        unit: "CAD".into(),
    }))?;
    let rows = &result.panels[0].series;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].y, [Some(-1.), Some(1.), Some(-2.)]);
    assert_eq!(rows[1].group.as_deref(), Some("var"));
    assert_eq!(rows[1].x, [25., 26., 27.]);
    assert_eq!(rows[1].y, [Some(0.), None, Some(0.)]);
    Ok(())
}

#[test]
fn draw_diagnostics_distinguish_missing_cells_from_unavailable_views() -> Result<()> {
    let input = DrawSummary {
        mean: vec![0., 1.],
        variance: Some(vec![0., 0.5]),
        ess: vec![None, Some(32.)],
        mcse: vec![None, Some(0.125)],
        r_hat: vec![None, None],
        batch_size: 8,
    };
    let names = vec!["constant".into(), "slope".into()];
    let result = exhibit(&spec(ExhibitData::DrawDiagnostics {
        fit: Box::new(input.clone()),
        names: names.clone(),
    }))?;
    assert_eq!(result.panels.len(), 1);
    let s = &result.panels[0].series[0];
    assert_eq!(s.variable, "ess");
    assert_eq!(s.x_labels.as_ref().unwrap(), &["constant", "slope"]);
    assert_eq!(s.y, [None, Some(32.)]);
    let absent = DrawSummary {
        variance: Some(vec![0., 0.]),
        ess: vec![None, None],
        mcse: vec![None, None],
        ..input
    };
    assert!(
        exhibit(&spec(ExhibitData::DrawDiagnostics {
            fit: Box::new(absent),
            names
        }))
        .is_err()
    );
    Ok(())
}

#[test]
fn posterior_forecasts_preserve_predictive_coverage() -> Result<()> {
    for (name, data) in [
        (
            "y",
            ExhibitData::BayesianVar {
                fit: Box::new(bayesian_var(&example("bayesian_var"))?),
                units: vec!["index".into()],
            },
        ),
        (
            "growth",
            ExhibitData::TvpVar {
                fit: Box::new(tvp_var(&example("tvp_var"))?),
                units: vec!["index".into()],
            },
        ),
    ] {
        let mut request = spec(data);
        request.level = Some(0.8);
        let result = exhibit(&request)?;
        let s = &result.panels[0].series[0];
        assert_eq!(s.variable, name);
        assert_eq!(s.x, [1., 2.]);
        let band = s.band.as_ref().unwrap();
        assert_eq!(band.kind, ExhibitInterval::Prediction);
        assert_eq!(band.level, Some(0.8));
        request.level = Some(0.95);
        assert!(exhibit(&request).is_err());
    }
    Ok(())
}

#[test]
fn ardl_calendar_and_signed_impacts_stay_distinct() -> Result<()> {
    let scenario: ArdlSimulationSpec = example("ardl_simulation");
    let prediction = predict_ardl(&scenario.fit, &example("ardl_prediction"))?;
    let simulation = simulate_ardl(&scenario)?;
    let result = exhibit(&spec(ExhibitData::Ardl {
        fit: Box::new(scenario.fit),
        unit: "sales".into(),
    }))?;
    assert_eq!(result.panels[0].x_range, [1., 11.]);
    let result = exhibit(&spec(ExhibitData::ArdlPrediction {
        fit: Box::new(prediction),
        variable: "y".into(),
        unit: "sales".into(),
    }))?;
    assert_eq!(result.panels[0].series[0].x, [12.]);
    assert!(result.panels[0].series[0].band.is_none());
    let result = exhibit(&spec(ExhibitData::ArdlSimulation {
        fit: Box::new(simulation),
        variable: "y".into(),
        unit: "sales".into(),
    }))?;
    let s = &result.panels[0].series[0];
    assert_eq!(s.x, [12.]);
    assert_eq!(s.band.as_ref().unwrap().kind, ExhibitInterval::Prediction);
    let bounds = ArdlBoundsSpec {
        asymmetric: vec!["x".into()],
        ..example("ardl_bounds")
    };
    let result = exhibit(&spec(ExhibitData::ArdlBounds {
        fit: Box::new(ardl_bounds(&bounds)?),
        units: vec!["sales".into(), "sales".into()],
    }))?;
    assert_eq!(result.panels[1].label, "x-");
    let decrease = &result.panels[1].series[0];
    assert_eq!(decrease.x, [0., 1., 2., 3.]);
    assert!((decrease.y[0].unwrap() - 0.4724171226263267).abs() < 1e-10);
    Ok(())
}

#[test]
fn states_use_the_correct_month_stage_and_solution_axes() -> Result<()> {
    let factors = dynamic_factor(&example("dynamic_factor"))?;
    let result = exhibit(&spec(ExhibitData::DynamicFactor(Box::new(factors))))?;
    assert_eq!(result.panels[0].x_range, [0., 17.]);
    assert_eq!(
        result.panels[0].series[0].group.as_deref(),
        Some("filtered")
    );
    assert_eq!(
        result.panels[0].series[1].group.as_deref(),
        Some("smoothed")
    );
    let result = exhibit(&spec(ExhibitData::Particle {
        fit: Box::new(particle_filter(&example("particle"))?),
        unit: "index".into(),
    }))?;
    let parameter = &result.panels[1].series[1];
    assert_eq!(parameter.group.as_deref(), Some("parameter"));
    assert_eq!(parameter.x, [1., 2., 3.]);
    assert_eq!(parameter.y, [Some(1.); 3]);
    let result = exhibit(&spec(ExhibitData::Transition {
        fit: Box::new(transition_path(&example("transition"))?),
        units: vec!["index".into()],
    }))?;
    let levels = &result.panels[0].series[0];
    assert_eq!(levels.x, [0., 1., 2.]);
    assert!((levels.y[0].unwrap() + 1.).abs() < 1e-9);
    assert!((levels.y[2].unwrap() + 0.25).abs() < 1e-9);
    Ok(())
}

#[test]
fn network_change_uses_the_base_sector_axis() -> Result<()> {
    let result = exhibit(&spec(ExhibitData::Decomposition {
        fit: Box::new(decompose(&example("decomposition"))?),
        unit: "CAD".into(),
    }))?;
    let change = &result.panels[0].series[0];
    assert_eq!(change.x_labels.as_ref().unwrap(), &["Industry"]);
    assert_eq!(change.group.as_deref(), Some("change"));
    assert!((change.y[0].unwrap() - 100.).abs() < 1e-10);
    Ok(())
}

#[test]
fn transfer_and_filter_views_keep_phase_gaps_and_density_units() -> Result<()> {
    use finstack_quant_econ::{
        FilterResponseSpec, ResponseFilter, TransferSpec, filter_response, transfer,
    };
    let fit = transfer(&TransferSpec {
        numerator: vec![1., -1.],
        ar: vec![],
        variance: 2.,
        frequency: vec![0., 0.5],
    })?;
    let result = exhibit(&spec(ExhibitData::Transfer {
        fit: Box::new(fit),
        gain_unit: "ratio".into(),
        density_unit: "units² per cycle/sample".into(),
    }))?;
    let density = &result.panels[4].series[0];
    assert_eq!(density.variable, "density");
    assert_eq!(density.unit, "units² per cycle/sample");
    assert!((density.y[1].unwrap() - 8.).abs() < 2e-12);
    assert_eq!(result.panels[3].series[0].y[0], None);
    let filter = filter_response(&FilterResponseSpec {
        filter: ResponseFilter::HamiltonDifference { horizon: 1 },
        frequency: vec![0., 0.5],
    })?;
    let result = exhibit(&spec(ExhibitData::FilterResponse(Box::new(filter))))?;
    assert_eq!(result.panels.len(), 4);
    assert_eq!(result.panels[2].series[0].y, [Some(0.), Some(2.)]);
    assert_eq!(result.panels[3].unit, "radians");
    assert_eq!(result.panels[3].series[0].y, [None, Some(0.)]);
    Ok(())
}
