//! Forecast, nowcast and attribution examples. The release histories keep reference periods
//! separate from information cutoffs so a previous vintage can be compared with the current
//! one.

use std::sync::OnceLock;

use crate::{
    Aggregation, ArdlFit, ArdlOrder, ArdlPrediction, ArdlPredictionSpec, ArdlSimulation,
    ArdlSimulationSpec, ArdlSpec, BridgeRule, Combination, CombinationHistory, CombinationMethod,
    CombinationResult, CombinationSpec, ConditionalVarFit, ConditionalVarSpec, DriverSpliceSpec,
    DynamicFactorSpec, ExplanationSpec, FactorAggregation, FactorNowcastSpec, FactorRelease,
    FactorSeries, FiscalPeriod, ForecastComponent, ForecastOutcome, MonthlyRelease, NewsSpec,
    NowcastFit, NowcastSpec, Release, ReleaseRow, ReleasesAsOfSpec, Restriction, Scenario,
    SimulationSpec, ardl, combine_forecasts, conditional_var, nowcast, predict_ardl,
    releases_as_of, simulate_ardl,
};
use finstack_quant_core::Result;

pub(super) fn ardl_spec() -> ArdlSpec {
    ArdlSpec {
        names: vec!["orders".into()],
        orders: vec![ArdlOrder { p: 1, q: 0 }],
        seasonal: false,
        start: None,
    }
}

pub(super) fn ardl_fit() -> Result<ArdlFit> {
    static FIT: OnceLock<Result<ArdlFit>> = OnceLock::new();
    FIT.get_or_init(|| {
        let x: Vec<f64> = (0..12).map(|t| f64::from((t * 3 + 1) % 7)).collect();
        let y: Vec<Option<f64>> = (0..12)
            .map(|t| Some(1.0 + 0.4 * ((t % 5) as f64) + 0.5 * x[t]))
            .collect();
        let periods: Vec<i32> = (0..12).collect();
        ardl(&x, &y, &periods, &ardl_spec())
    })
    .clone()
}

pub(super) fn ardl_prediction_spec() -> ArdlPredictionSpec {
    ArdlPredictionSpec {
        history: vec![(11, 5.0)],
        drivers: vec![(11, vec![3.0]), (12, vec![4.0])],
        end: 12,
    }
}

pub(super) fn ardl_prediction() -> Result<ArdlPrediction> {
    let fit = ardl_fit()?;
    predict_ardl(&fit, &ardl_prediction_spec())
}

pub(super) fn nowcast_spec() -> NowcastSpec {
    let mut releases = Vec::new();
    let mut monthly = Vec::new();
    for p in 0..=8_i32 {
        let m1 = f64::from((3 * p + 2) % 7 + 1);
        monthly.push(MonthlyRelease {
            id: format!("ord-{p}-1"),
            name: "orders".into(),
            period: p,
            month: 1,
            available: p * 90 - 40,
            value: m1,
        });
        releases.push(Release {
            id: format!("q-{p}"),
            entity: "macro".into(),
            name: "output".into(),
            period: p,
            period_end: p * 90,
            available: p * 90 + 10,
            value: 1.5 + 0.3 * m1 + 0.2 * f64::from(p % 4),
        });
    }
    NowcastSpec {
        entity: "macro".into(),
        targets: vec!["output".into()],
        releases,
        monthly,
        rules: vec![BridgeRule {
            target: "output".into(),
            indicator: "orders".into(),
            aggregation: Aggregation::Sum,
            weights: None,
            growth: false,
        }],
        calendar: (0..=8)
            .map(|p| FiscalPeriod {
                period: p,
                period_end: p * 90,
            })
            .collect(),
        first: 8,
        last: 8,
        period_end: 8 * 90,
        cutoff: 8 * 90 - 10,
        previous_cutoff: None,
        window: None,
        min_history: 4,
        min_errors: 2,
        factor: None,
    }
}

pub(super) fn nowcast_fit() -> Result<NowcastFit> {
    nowcast(&nowcast_spec())
}

pub(super) fn conditional_var_spec() -> ConditionalVarSpec {
    let history = (1..=12)
        .map(|t| (t, vec![f64::from((t * 3 + 1) % 7) * 0.01]))
        .collect();
    ConditionalVarSpec {
        names: vec!["orders".into()],
        history,
        initial: None,
        current: 12,
        end: 13,
        max_lags: 1,
        scenarios: vec![Scenario {
            name: "stress".into(),
            restrictions: vec![Restriction {
                driver: "orders".into(),
                horizon: 1,
                unit: "decimal".into(),
                value: -0.01,
                relative: true,
                variance: 0.0,
            }],
        }],
    }
}

pub(super) fn conditional_var_fit() -> Result<ConditionalVarFit> {
    conditional_var(&conditional_var_spec())
}

pub(super) fn driver_splice_spec() -> Result<DriverSpliceSpec> {
    let fit = conditional_var_fit()?;
    let path = fit.paths.into_iter().next().ok_or_else(|| {
        finstack_quant_core::Error::Internal("example VAR has no base path".into())
    })?;
    Ok(DriverSpliceSpec {
        names: vec!["orders".into()],
        drivers: vec![(10, vec![0.03]), (11, vec![0.06])],
        end: path.first + 1,
        path,
    })
}

pub(super) fn releases_as_of_spec() -> ReleasesAsOfSpec {
    let release = |id: &str, available, value| Release {
        id: id.into(),
        entity: "macro".into(),
        name: "output".into(),
        period: 8101,
        period_end: 20269,
        available,
        value,
    };
    ReleasesAsOfSpec {
        releases: vec![
            release("output-first", 20292, 0.010),
            release("output-revised", 20320, 0.012),
        ],
        entity: "macro".into(),
        names: vec!["output".into(), "cost".into()],
        last: 8101,
        cutoff: 20320,
    }
}

pub(super) fn release_row() -> Result<ReleaseRow> {
    releases_as_of(&releases_as_of_spec())?
        .into_iter()
        .next()
        .ok_or_else(|| {
            finstack_quant_core::Error::Internal("example archive has no visible release".into())
        })
}

pub(super) fn combination_spec() -> CombinationSpec {
    CombinationSpec {
        combination: Combination {
            models: vec!["m1".into(), "m2".into()],
            method: CombinationMethod::InverseMse,
            window: 2,
        },
        history: vec![
            CombinationHistory {
                decision: 10,
                actual: Some(3.0),
                forecasts: vec![Some(4.0), Some(5.0)],
            },
            CombinationHistory {
                decision: 20,
                actual: Some(3.0),
                forecasts: vec![Some(4.0), Some(5.0)],
            },
        ],
        current: Some(vec![Some(10.0), Some(6.0)]),
        draws: Some(vec![vec![9.0, 11.0], vec![5.0, 7.0]]),
        probabilities: Some(vec![0.25, 0.5, 0.75]),
    }
}

pub(super) fn combination_result() -> Result<CombinationResult> {
    combine_forecasts(&combination_spec())
}

pub(super) fn ardl_simulation_spec() -> Result<ArdlSimulationSpec> {
    static SPEC: OnceLock<Result<ArdlSimulationSpec>> = OnceLock::new();
    SPEC.get_or_init(|| {
        let fit = ardl_fit()?;
        let path = conditional_var(&ConditionalVarSpec {
            names: vec!["orders".into()],
            history: (0..=11)
                .map(|t| (t, vec![f64::from((t * 3 + 1) % 7)]))
                .collect(),
            initial: None,
            current: 11,
            end: 12,
            max_lags: 1,
            scenarios: vec![],
        })?
        .paths
        .into_iter()
        .next()
        .ok_or_else(|| finstack_quant_core::Error::Internal("missing base path".into()))?;
        Ok(ArdlSimulationSpec {
            fit,
            history: vec![(11, 5.0)],
            drivers: vec![],
            path,
            end: 12,
            macro_innovations: None,
            simulation: SimulationSpec {
                seed: 42,
                replications: 8,
                retain_draws: false,
            },
        })
    })
    .clone()
}

pub(super) fn ardl_simulation() -> Result<ArdlSimulation> {
    simulate_ardl(&ardl_simulation_spec()?)
}

pub(crate) fn dynamic_factor_example() -> DynamicFactorSpec {
    let series = vec![
        FactorSeries {
            name: "orders".into(),
            aggregation: FactorAggregation::Monthly,
        },
        FactorSeries {
            name: "survey".into(),
            aggregation: FactorAggregation::Monthly,
        },
        FactorSeries {
            name: "output".into(),
            aggregation: FactorAggregation::Average,
        },
    ];
    let mut releases = Vec::new();
    for month in 0..18_i32 {
        let signal = [0., 1., 3., 2., 1., -1., -2., -1.][month as usize % 8];
        for (i, s) in series.iter().enumerate() {
            let eligible = s.aggregation == FactorAggregation::Monthly || month.rem_euclid(3) == 2;
            if !eligible || (i == 2 && month == 17) {
                continue;
            }
            let value = match i {
                0 => signal + f64::from(month % 3),
                1 => 2. * signal - f64::from(month % 4),
                _ => 10. + signal + f64::from(month % 5),
            };
            releases.push(FactorRelease {
                id: format!("{}-{month}", s.name),
                name: s.name.clone(),
                month,
                available: 30 * month,
                value,
            });
        }
    }
    DynamicFactorSpec {
        series,
        releases,
        first_month: 0,
        last_month: 17,
        cutoff: 520,
        factors: 1,
        max_iterations: 200,
        tolerance: 1e-4,
    }
}

pub(crate) fn factor_nowcast_example() -> FactorNowcastSpec {
    FactorNowcastSpec {
        model: dynamic_factor_example(),
        target: "output".into(),
        month: 17,
    }
}

pub(crate) fn news_example() -> NewsSpec {
    let mut nowcast = factor_nowcast_example();
    nowcast.model.releases.push(FactorRelease {
        id: "revised-orders".into(),
        name: "orders".into(),
        month: 12,
        available: 505,
        value: 1.5,
    });
    NewsSpec {
        nowcast,
        previous_cutoff: 500,
    }
}

pub(crate) fn explanation_example() -> ExplanationSpec {
    ExplanationSpec {
        target: "FCF".into(),
        period: 4,
        decision: 10,
        components: vec![
            ForecastComponent {
                model: "management".into(),
                weight: 0.8,
                forecast: 10.0,
                projection: None,
                realized: None,
            },
            ForecastComponent {
                model: "challenger".into(),
                weight: 0.2,
                forecast: 6.0,
                projection: None,
                realized: Some(5.0),
            },
        ],
        update: None,
        actual: Some(ForecastOutcome {
            first: 4.0,
            first_day: 20,
            latest: Some(3.0),
            latest_day: Some(30),
        }),
    }
}
