//! Exhibit tests preserve labelled axes, gaps and limits and reject malformed interval
//! bands.
//! Controls and provenance in reference/exhibits.md.
#[path = "exhibits_diagnostics.rs"]
mod diagnostics;
#[path = "exhibits_models.rs"]
mod models;
use finstack_quant_core::Result;
use finstack_quant_econ::{
    DidSpec, ExhibitAnnotation, ExhibitBand, ExhibitData, ExhibitFit, ExhibitGrouping,
    ExhibitInterval, ExhibitNetworkView, ExhibitPanel, ExhibitSeries, ExhibitShockView,
    ExhibitSpec, IdentificationMethod, IoSpec, NetworkSpec, ShockHistory, ShockSource, ShockSpec,
    SpectrumSpec, VarSpec, did, exhibit, network_equilibrium, shocks, spectrum,
};

fn spec(data: ExhibitData) -> ExhibitSpec {
    ExhibitSpec {
        title: "Demand <supply> & policy".into(),
        source: "Synthetic study, 2026".into(),
        x_label: "Horizon".into(),
        x_unit: "quarters".into(),
        data,
        variables: None,
        shocks: None,
        groups: None,
        panels: ExhibitGrouping::Variable,
        shared_x: false,
        shared_y: false,
        level: None,
        annotations: vec![],
    }
}

fn output() -> ExhibitSeries {
    ExhibitSeries {
        variable: "Output".into(),
        unit: "percent".into(),
        shock: Some("Demand".into()),
        group: None,
        x: vec![0., 1., 2., 3.],
        x_labels: None,
        y: vec![Some(-2.), Some(-1.), None, Some(0.25)],
        band: Some(ExhibitBand {
            kind: ExhibitInterval::Confidence,
            level: Some(0.9),
            lower: vec![Some(-3.), Some(-2.), None, Some(-0.25)],
            upper: vec![Some(-1.), Some(0.), None, Some(0.75)],
        }),
    }
}

fn prices() -> ExhibitSeries {
    ExhibitSeries {
        variable: "Prices".into(),
        unit: "percent".into(),
        shock: Some("Demand".into()),
        group: None,
        x: vec![0., 1., 2., 3.],
        x_labels: None,
        y: vec![Some(1.), Some(0.5), Some(0.25), Some(0.125)],
        band: Some(ExhibitBand {
            kind: ExhibitInterval::Confidence,
            level: Some(0.9),
            lower: vec![Some(0.75), Some(0.25), Some(0.), Some(0.)],
            upper: vec![Some(1.25), Some(0.75), Some(0.5), Some(0.25)],
        }),
    }
}

#[test]
fn labelled_axes_keep_gaps_limits_and_plain_text() -> Result<()> {
    let fit = exhibit(&ExhibitSpec {
        variables: Some(vec!["Prices".into(), "Output".into()]),
        shocks: Some(vec!["Demand".into()]),
        shared_x: true,
        shared_y: true,
        level: Some(0.9),
        annotations: vec![ExhibitAnnotation {
            variable: Some("Output".into()),
            x: 1.,
            text: "Policy <A> & B".into(),
        }],
        ..spec(ExhibitData::Series(vec![output(), prices()]))
    })?;
    assert_eq!(fit.title, "Demand <supply> & policy");
    assert_eq!(fit.source, "Synthetic study, 2026");
    assert_eq!(fit.panels.len(), 2);
    assert_eq!(fit.panels[0].label, "Prices");
    assert_eq!(fit.panels[1].label, "Output");
    assert!(fit.panels[0].annotations.is_empty());
    assert_eq!(fit.panels[1].annotations[0].text, "Policy <A> & B");
    assert_eq!(
        fit.panels[1].series[0].y,
        [Some(-2.), Some(-1.), None, Some(0.25)]
    );
    let b = fit.panels[1].series[0].band.as_ref().unwrap();
    assert_eq!(b.level, Some(0.9));
    assert_eq!(b.lower, [Some(-3.), Some(-2.), None, Some(-0.25)]);
    assert_eq!(b.upper, [Some(-1.), Some(0.), None, Some(0.75)]);
    for panel in &fit.panels {
        assert_eq!(panel.x_range, [0., 3.]);
        assert_eq!(panel.y_range, [-3., 1.25]);
        assert_eq!(panel.unit, "percent");
    }
    fit.validate()
}

#[test]
fn unsupported_selections_and_malformed_intervals_fail() {
    let mut s = spec(ExhibitData::Series(vec![output(), prices()]));
    for names in [
        vec![],
        vec!["Prices".into(), "Prices".into()],
        vec!["Output".into(), "Unknown".into()],
    ] {
        assert!(
            exhibit(&ExhibitSpec {
                variables: Some(names),
                ..s.clone()
            })
            .is_err()
        );
    }
    assert!(
        exhibit(&ExhibitSpec {
            groups: Some(vec!["Other".into()]),
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        exhibit(&ExhibitSpec {
            level: Some(0.95),
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        exhibit(&ExhibitSpec {
            panels: ExhibitGrouping::Group,
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        exhibit(&ExhibitSpec {
            annotations: vec![ExhibitAnnotation {
                variable: None,
                x: -1.,
                text: "Invalid".into()
            }],
            ..s.clone()
        })
        .is_err()
    );
    for lower in [
        vec![None; 4],
        vec![Some(0.), Some(-2.), None, Some(-0.25)],
        vec![Some(-3.), Some(-2.), Some(1.), Some(-0.25)],
        vec![Some(-3.)],
        vec![Some(f64::NAN), Some(-2.), None, Some(-0.25)],
    ] {
        let mut v = output();
        v.band.as_mut().unwrap().lower = lower;
        assert!(exhibit(&spec(ExhibitData::Series(vec![v]))).is_err());
    }
    for x in [
        vec![0., 1., 1., 2.],
        vec![0., 1., 2., f64::INFINITY],
        vec![0., 1.],
    ] {
        assert!(
            exhibit(&spec(ExhibitData::Series(vec![ExhibitSeries {
                x,
                ..output()
            }])))
            .is_err()
        );
    }
    s.data = ExhibitData::Series(vec![
        output(),
        ExhibitSeries {
            unit: "CAD".into(),
            ..prices()
        },
    ]);
    assert!(
        exhibit(&ExhibitSpec {
            shared_y: true,
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        exhibit(&ExhibitSpec {
            panels: ExhibitGrouping::Overlay,
            ..s
        })
        .is_err()
    );
    assert!(exhibit(&spec(ExhibitData::Series(vec![output(), output()]))).is_err());
}

#[test]
fn reject_clipped_reimported_extent() {
    let fit = ExhibitFit {
        title: "T".into(),
        source: "2026".into(),
        model: "series".into(),
        view: "series".into(),
        x_label: "Time".into(),
        x_unit: "years".into(),
        shared_x: false,
        shared_y: false,
        panels: vec![ExhibitPanel {
            label: "Output".into(),
            unit: "percent".into(),
            x_range: [0., 3.],
            y_range: [-2., 0.25],
            series: vec![output()],
            annotations: vec![],
        }],
    };
    assert!(fit.validate().is_err());
}

fn fixed() -> ShockSpec {
    ShockSpec {
        spec: VarSpec {
            names: vec!["output".into(), "prices".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        source: ShockSource::Fixed {
            coefficients: vec![0.4, 0.2, 0., 0.5],
            covariance: vec![4., 2., 2., 2.],
            history: Some(ShockHistory {
                initial: vec![1., 2.],
                periods: vec![10, 11],
                innovations: vec![2., 1., 0., 1.],
                deterministic: None,
            }),
        },
        method: IdentificationMethod::Cholesky,
        scales: vec![],
        cumulative: false,
        bands: vec![],
        events: vec![],
        inference: None,
    }
}

#[test]
fn impulses_shares_and_history_follow_model_axes() -> Result<()> {
    let fit = shocks(&fixed())?;
    let data = |view| ExhibitData::Shocks {
        fit: Box::new(fit.clone()),
        units: vec!["percent".into(), "percent".into()],
        view,
    };
    let result = exhibit(&ExhibitSpec {
        shocks: Some(vec!["prices".into(), "output".into()]),
        variables: Some(vec!["output".into()]),
        panels: ExhibitGrouping::Shock,
        ..spec(data(ExhibitShockView::Response))
    })?;
    assert_eq!(result.model, "shocks");
    assert_eq!(result.view, "response");
    assert_eq!(result.panels[0].label, "prices");
    assert_eq!(result.panels[1].label, "output");
    let path = &result.panels[0].series[0];
    assert_eq!(path.x, [0., 1., 2.]);
    assert_eq!(path.y[0], Some(0.));
    assert!((path.y[1].unwrap() - 0.2).abs() < 1e-11);
    assert!((path.y[2].unwrap() - 0.18).abs() < 1e-11);
    // The source entries are independently checked against 2, 1 and 0.5
    // in tests/shocks.rs. The exhibit must preserve their exact binary64 values.
    assert_eq!(
        result.panels[1].series[0].y,
        [
            Some(fit.responses[0]),
            Some(fit.responses[4]),
            Some(fit.responses[8])
        ]
    );
    let shares = exhibit(&spec(data(ExhibitShockView::Fevd)))?;
    assert_eq!(shares.panels[0].series[1].x, [1., 2.]);
    assert_eq!(shares.panels[0].unit, "fraction");
    assert!((shares.panels[0].series[1].y[1].unwrap() - 0.007936507936507936).abs() < 1e-11);
    let history = exhibit(&ExhibitSpec {
        groups: Some(vec!["observations".into(), "initial".into()]),
        panels: ExhibitGrouping::Group,
        ..spec(data(ExhibitShockView::History))
    })?;
    assert_eq!(history.panels[0].label, "observations");
    assert_eq!(history.panels[0].series[0].x, [10., 11.]);
    assert!((history.panels[0].series[0].y[1].unwrap() - 1.52).abs() < 1e-11);
    assert!((history.panels[1].series[0].y[1].unwrap() - 0.52).abs() < 1e-11);
    assert!(
        exhibit(&spec(ExhibitData::Shocks {
            fit: Box::new(fit),
            units: vec![],
            view: ExhibitShockView::Response
        }))
        .is_err()
    );
    Ok(())
}

#[test]
fn event_study_keeps_signed_time_and_estimated_band() -> Result<()> {
    let fit = did(
        &[3., 9., 2., 4., 1., 4., 3., 4.],
        &[false, true, false, true, false, false, false, false],
        &DidSpec {
            entities: vec![0, 0, 1, 1, 2, 2, 3, 3],
            periods: vec![5, 6, 5, 6, 5, 6, 5, 6],
            level: 0.95,
        },
    )?;
    let result = exhibit(&spec(ExhibitData::Did {
        fit: Box::new(fit),
        variable: "Income".into(),
        unit: "CAD".into(),
    }))?;
    let p = &result.panels[0].series[0];
    assert_eq!(p.x, [-1., 0.]);
    assert_eq!(p.y, [Some(0.), Some(2.)]);
    let b = p.band.as_ref().unwrap();
    assert_eq!(b.level, Some(0.95));
    assert_eq!(b.lower[0], Some(0.));
    assert!((b.lower[1].unwrap() + 1.0989751615228083).abs() < 1e-8);
    assert!((b.upper[1].unwrap() - 5.098975161522808).abs() < 1e-8);
    Ok(())
}

#[test]
fn frequency_bins_and_sector_labels_are_distinct_axes() -> Result<()> {
    let spectrum = spectrum(&SpectrumSpec {
        y: vec![1., -1., 1., -1.],
        periods: None,
        other: None,
        demean: false,
        taper: 0.,
        segment_length: None,
        overlap: 0,
        smooth: 0,
    })?;
    let f = exhibit(&spec(ExhibitData::Spectrum {
        fit: Box::new(spectrum),
        power_unit: "squared units".into(),
        other_power_unit: None,
        cross_unit: None,
        gain_unit: None,
    }))?;
    assert_eq!(f.panels[0].series[0].x, [0., 0.25, 0.5]);
    assert!((f.panels[0].series[0].y[2].unwrap() - 1.).abs() < 1e-12);
    let network = network_equilibrium(&NetworkSpec {
        table: IoSpec {
            sectors: vec!["A".into()],
            transactions: vec![vec![0.]],
            final_demand: vec![100.],
            ..Default::default()
        },
        ..Default::default()
    })?;
    use ExhibitNetworkView::*;
    for (view, label, unit, value) in [
        (Sales, "A", "CAD", 100.),
        (Quantities, "A", "CAD", 100.),
        (Markups, "A", "ratio", 1.),
        (HouseholdShares, "A", "fraction", 1.),
        (Wages, "primary", "ratio", 1.),
        (FactorPayments, "primary", "CAD", 100.),
        (Endowments, "primary", "CAD", 100.),
    ] {
        let result = exhibit(&spec(ExhibitData::Network {
            fit: Box::new(network.clone()),
            unit: "CAD".into(),
            view,
        }))?;
        let s = &result.panels[0].series[0];
        assert_eq!(s.x_labels.as_ref().unwrap(), &[label]);
        assert_eq!(s.unit, unit);
        assert!((s.y[0].unwrap() - value).abs() < 1e-8);
    }
    Ok(())
}

#[test]
fn dated_policy_permutation_carries_both_signed_endpoints() -> Result<()> {
    use finstack_quant_econ::{CounterfactualSpec, ShockInterval, counterfactual};
    let fit = counterfactual(&CounterfactualSpec {
        decision: 0,
        vintage: 0,
        dates: vec![2, 1],
        outcomes: vec!["x".into()],
        instruments: vec!["rate".into()],
        units: vec!["pp".into()],
        baseline: vec![2., 1.],
        responses: vec![vec![1.], vec![1.]],
        interval: Some(ShockInterval {
            lower: vec![vec![0.75], vec![0.5]],
            upper: vec![vec![2.], vec![1.5]],
        }),
        ..Default::default()
    })?;
    let shifts = exhibit(&spec(ExhibitData::PolicyShifts(Box::new(fit.clone()))))?;
    let rate = &shifts.panels[0].series[0];
    assert_eq!(rate.variable, "rate");
    assert_eq!(rate.unit, "pp");
    assert_eq!(rate.x, [0.]);
    assert!((rate.y[0].unwrap() + 1.5).abs() < 2e-9);
    let result = exhibit(&spec(ExhibitData::Policy {
        fit: Box::new(fit),
        units: vec!["CAD".into()],
    }))?;
    let p = &result.panels[0].series[0];
    assert_eq!(p.x, [1., 2.]);
    assert!((p.y[0].unwrap() + 0.5).abs() < 2e-9);
    assert!((p.y[1].unwrap() - 0.5).abs() < 2e-9);
    let band = p.band.as_ref().unwrap();
    assert_eq!(band.kind, ExhibitInterval::Sensitivity);
    assert_eq!(band.level, None);
    assert!((band.lower[0].unwrap() + 1.25).abs() < 2e-9);
    assert!((band.lower[1].unwrap() + 1.).abs() < 2e-9);
    assert!((band.upper[0].unwrap() - 0.25).abs() < 2e-9);
    assert!((band.upper[1].unwrap() - 0.875).abs() < 2e-9);
    Ok(())
}

#[test]
fn linear_diagnostic_uses_retained_positions_and_unrounded_residuals() -> Result<()> {
    use finstack_quant_econ::{Covariance, ExhibitLinearView, LinearSpec, linear};
    let fit = linear(
        &[-1., 0., 1.],
        &[0., 0., 3.],
        &LinearSpec {
            names: vec!["distance".into()],
            intercept: true,
            covariance: Covariance::Classical,
            level: 0.95,
            weights: None,
            periods: None,
            clusters: None,
            other_clusters: None,
        },
    )?;
    let result = exhibit(&spec(ExhibitData::Linear {
        fit: Box::new(fit),
        unit: "CAD".into(),
        view: ExhibitLinearView::Residuals,
    }))?;
    let p = &result.panels[0].series[0];
    assert_eq!(p.x, [0., 1., 2.]);
    assert!((p.y[0].unwrap() - 0.5).abs() < 1e-12);
    assert!((p.y[1].unwrap() + 1.).abs() < 1e-12);
    assert!((p.y[2].unwrap() - 0.5).abs() < 1e-12);
    Ok(())
}

#[test]
fn revision_uses_original_zero_based_rows_and_group_names() -> Result<()> {
    use finstack_quant_econ::{SarimaOrder, SeasonalRevision, SeasonalTransform};
    let earlier = SeasonalRevision {
        start: 12,
        transform: SeasonalTransform::Additive,
        order: SarimaOrder {
            p: 0,
            d: 1,
            q: 1,
            seasonal_p: 0,
            seasonal_d: 1,
            seasonal_q: 1,
        },
        previous: vec![1., 2., 3., 4.],
        difference: vec![-0.25, 0.5, 0., 1.],
    };
    let result = exhibit(&ExhibitSpec {
        groups: Some(vec!["difference".into()]),
        ..spec(ExhibitData::Revision {
            fit: Box::new(earlier),
            variable: "Output".into(),
            unit: "CAD".into(),
        })
    })?;
    assert_eq!(result.panels[0].series.len(), 1);
    let s = &result.panels[0].series[0];
    assert_eq!(s.group.as_deref(), Some("difference"));
    assert_eq!(s.x, [12., 13., 14., 15.]);
    assert_eq!(s.y, [Some(-0.25), Some(0.5), Some(0.), Some(1.)]);
    Ok(())
}

#[test]
fn forecast_axes_begin_with_first_future_period() -> Result<()> {
    use finstack_quant_econ::{ArimaSpec, ExhibitDynamicView, arima, var};
    let fit = var(
        &[
            10., 19., 11., 20., 10., 21., 11., 19., 9., 20., 9., 19., 11., 21., 9., 21., 10., 19.,
        ],
        &VarSpec {
            names: vec!["growth".into(), "rate".into()],
            lags: 1,
            intercept: true,
            horizon: 2,
        },
    )?;
    let result = exhibit(&spec(ExhibitData::Var {
        fit: Box::new(fit),
        units: vec!["percent".into(), "pp".into()],
        view: ExhibitDynamicView::Forecast,
    }))?;
    let rates = &result.panels[1].series[0];
    assert!(rates.shock.is_none());
    assert_eq!(rates.x, [1., 2.]);
    assert!((rates.y[0].unwrap() - 20.333333333333332).abs() < 1e-11);
    assert!((rates.y[1].unwrap() - 19.97222222222222).abs() < 1e-11);

    let noise = arima(
        &[2., 1., 4., 1., 2., 2.],
        &ArimaSpec {
            p: 0,
            d: 0,
            q: 0,
            intercept: true,
            select_p: false,
            horizon: 2,
        },
    )?;
    let result = exhibit(&spec(ExhibitData::Arima {
        fit: Box::new(noise),
        variable: "demand".into(),
        unit: "MW".into(),
    }))?;
    let demand = &result.panels[0].series[0];
    assert_eq!(demand.x, [1., 2.]);
    assert!((demand.y[1].unwrap() - 2.).abs() < 1e-12);
    Ok(())
}

#[test]
fn named_innovation_is_independent_of_outcome_label() -> Result<()> {
    use finstack_quant_econ::{DynamicsSpec, ExhibitDynamicView, PolicySpec, dynamics};
    let model=serde_json::from_str(r#"{"variables":[{"name":"x","initial":0}],"shocks":["e"],"equations":[{"label":"law","residual":[{"current":"x"},{"lag":"x"},{"constant":0.8},"mul","sub",{"shock":"e"},{"constant":0.3},"mul","sub"]}]}"#).unwrap();
    let fit = dynamics(&DynamicsSpec {
        policy: PolicySpec::new(model),
        initial: Some(vec![1.]),
        dates: Some(vec![2020, 2021, 2022]),
        innovations: vec![vec![1.], vec![0.], vec![0.]],
        horizon: 3,
    })?;
    let result = exhibit(&ExhibitSpec {
        shocks: Some(vec!["e".into()]),
        ..spec(ExhibitData::Dynamics {
            fit: Box::new(fit),
            units: vec!["percent".into()],
            view: ExhibitDynamicView::Response,
        })
    })?;
    let path = &result.panels[0].series[0];
    assert_eq!(path.variable, "x");
    assert_eq!(path.shock.as_deref(), Some("e"));
    assert_eq!(path.x, [0., 1., 2.]);
    assert!((path.y[0].unwrap() - 0.3).abs() < 1e-11);
    assert!((path.y[2].unwrap() - 0.192).abs() < 1e-11);
    Ok(())
}

#[test]
fn signed_lags_and_unsupported_projection_band() -> Result<()> {
    use finstack_quant_econ::{CorrelogramSpec, HacKernel, correlogram, local_projection};
    let fit = correlogram(
        &[1., 0., 0., 0.],
        &CorrelogramSpec {
            periods: None,
            other: Some(vec![0., 1., 0., 0.]),
            max_lag: 1,
            fit_df: 0,
            bandwidth: 0,
            kernel: HacKernel::Bartlett,
            demean: false,
        },
    )?;
    let result = exhibit(&spec(ExhibitData::Correlogram(Box::new(fit))))?;
    assert_eq!(result.panels[2].series[0].x, [-1., 0., 1.]);
    assert_eq!(result.panels[2].series[0].y, [Some(1.), Some(0.), Some(0.)]);
    let request = serde_json::from_str(
        r#"{
        "spec":{"horizons":[0],"lags":0,"cumulative":false,"level":0.95,"bandwidth":0,
        "identification":"randomized instrument"},
        "rows":[
        {"period":-7,"outcome":1,"shock":1,"controls":[]},
        {"period":-6,"outcome":2,"shock":1,"controls":[]},
        {"period":-5,"outcome":3,"shock":1,"controls":[]},
        {"period":-4,"outcome":2,"shock":1,"controls":[]},
        {"period":-3,"outcome":1,"shock":0,"controls":[]},
        {"period":-2,"outcome":-1,"shock":0,"controls":[]},
        {"period":-1,"outcome":0,"shock":0,"controls":[]},
        {"period":0,"outcome":0,"shock":0,"controls":[]}]
    }"#,
    )
    .unwrap();
    let fitted = local_projection(&request)?;
    let data = |simultaneous| ExhibitData::Projection {
        fit: Box::new(fitted.clone()),
        variable: "Output".into(),
        unit: "percent".into(),
        shock: "treatment".into(),
        simultaneous,
    };
    let result = exhibit(&spec(data(false)))?;
    assert!((result.panels[0].series[0].y[0].unwrap() - 2.).abs() < 2e-9);
    assert!(exhibit(&spec(data(true))).is_err());
    Ok(())
}
