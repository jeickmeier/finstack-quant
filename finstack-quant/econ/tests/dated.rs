//! Base R controls in reference/dated_systems.R. Period zero is 2000Q1.
use finstack_quant_econ as econ;

#[test]
fn quarterly_systems_at_the_same_origin() {
    for (levels, linked, system, direct, actual) in [
        (CYCLE, false, 1.259_595_515_590_526, 1.6794650275710512, 1.),
        (LINKED, true, 18.960863116141898, 18.086037586833292, 19.),
    ] {
        let names = vec!["output".to_owned(), "orders".to_owned()];
        let mut model = econ::VarSpec {
            names: names.clone(),
            lags: 2,
            intercept: true,
            horizon: 2,
        };
        let flat = levels.as_flattened();
        let data: Vec<_> = levels.iter().map(|row| row.to_vec()).collect();
        let order = econ::select_lags(flat, &model).unwrap();
        assert_eq!((order.bic, order.n_obs), (2, 22));
        model.lags = order.bic;
        let (history, prediction) = if linked {
            let fit = econ::svec(&econ::SvecSpec {
                system: econ::VecmSystemSpec {
                    levels: data.clone(),
                    names: names.clone(),
                    lags: model.lags,
                    horizon: model.horizon,
                    case: econ::JohansenCase::Constant,
                    rank: econ::VecmRank::Fixed { rank: 1 },
                    normalization: vec!["output".into()],
                    alpha_basis: None,
                    beta_basis: None,
                },
                method: econ::SvecMethod::GonzaloNg,
            })
            .unwrap();
            assert_eq!(fit.permanent, 1);
            (fit.history, fit.system.forecasts.unwrap()[1][0])
        } else {
            let reduced = econ::var_analysis(&econ::VarAnalysisSpec {
                x: flat.to_vec(),
                model: model.clone(),
                diagnostic_lags: 3,
                bootstrap: None,
                conditions: None,
            })
            .unwrap();
            assert_eq!(reduced.retained_rows, (2..24).collect::<Vec<_>>());
            let fit = econ::shocks(&econ::ShockSpec {
                spec: model,
                source: econ::ShockSource::Estimated {
                    values: flat.to_vec(),
                    periods: Some((76..100).collect()),
                },
                method: econ::IdentificationMethod::Cholesky,
                scales: vec![],
                events: vec![],
                bands: vec![],
                inference: None,
                cumulative: false,
            })
            .unwrap();
            let history = fit.history.unwrap();
            assert_eq!(history.periods, (78..100).collect::<Vec<_>>());
            (history, reduced.fit.forecasts[2])
        };
        assert_eq!(history.reconstructed.len(), 44);
        for (recovered, original) in history.reconstructed.iter().zip(&flat[4..]) {
            assert!((recovered - original).abs() < 1e-9);
        }
        let lp = econ::structural_projection(&econ::StructuralProjectionSpec {
            data,
            names,
            lags: order.bic,
            max_horizon: 1,
            bandwidth: 1,
            level: 0.95,
            shocks: None,
            scenario: None,
        })
        .unwrap();
        assert_eq!(lp.names, ["output", "orders"]);
        let projection = lp.forecasts[1].as_ref().unwrap()[0];
        assert!((projection - direct).abs() < 1e-9);
        assert!((prediction - system).abs() < 1e-9);
        let evaluation = econ::ForecastEvaluationSpec {
            as_of: 20285,
            models: vec!["system".into(), "direct".into()],
            loss: econ::ForecastLoss::Squared,
            policy: econ::ReleasePolicy::First,
            bootstrap: None,
            schedule: vec![econ::ForecastSchedule {
                id: "2025Q2".into(),
                issuer: "A".into(),
                target: "output".into(),
                unit: "index".into(),
                scenario: "base".into(),
                cohort: "all".into(),
                slot: "close".into(),
                origin: 99,
                period: 101,
                origin_end: 20088,
                period_end: 20269,
                decision: 20088,
                cutoff: 20087,
            }],
            actuals: vec![econ::ForecastActual {
                id: "outturn".into(),
                issuer: "A".into(),
                target: "output".into(),
                period: 101,
                available: 20285,
                value: actual,
            }],
            forecasts: [("system", prediction), ("direct", projection)]
                .into_iter()
                .map(|(model, value)| econ::ForecastPoint {
                    schedule_id: "2025Q2".into(),
                    model: model.into(),
                    issued: 20087,
                    value: Some(value),
                    ..Default::default()
                })
                .collect(),
        };
        let fit = econ::forecast_accuracy(&econ::AccuracySpec {
            evaluation,
            season: 4,
            nested: vec![],
        })
        .unwrap();
        assert_eq!(fit.evaluation.matched, 1);
        assert_eq!(fit.groups[0].metrics.len(), 2);
    }
}
const CYCLE: [[f64; 2]; 24] = [
    [1.0, 2.0],
    [2.0, 0.0],
    [3.0, -1.0],
    [2.0, 1.0],
    [0.0, 3.0],
    [-1.0, 1.0],
    [-2.0, 0.0],
    [-1.0, 1.0],
    [1.0, -2.0],
    [3.0, -1.0],
    [2.0, 2.0],
    [0.0, 3.0],
    [1.0, 2.0],
    [-1.0, 1.0],
    [-3.0, -1.0],
    [-2.0, -3.0],
    [1.0, -1.0],
    [2.0, 1.0],
    [3.0, 3.0],
    [0.0, 2.0],
    [-2.0, 0.0],
    [-1.0, 1.0],
    [0.0, -2.0],
    [2.0, -1.0],
];
const LINKED: [[f64; 2]; 24] = [
    [1.0, 3.0],
    [3.0, 2.0],
    [2.0, 4.0],
    [2.0, 2.0],
    [5.0, 3.0],
    [7.0, 6.0],
    [6.0, 7.0],
    [8.0, 7.0],
    [6.0, 6.0],
    [5.0, 4.0],
    [7.0, 5.0],
    [9.0, 8.0],
    [11.0, 10.0],
    [10.0, 11.0],
    [8.0, 8.0],
    [9.0, 7.0],
    [12.0, 11.0],
    [11.0, 12.0],
    [14.0, 12.0],
    [15.0, 14.0],
    [13.0, 14.0],
    [16.0, 14.0],
    [16.0, 17.0],
    [18.0, 17.0],
];
