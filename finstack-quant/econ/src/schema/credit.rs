//! Survival and rating migration examples. Quarterly facility histories distinguish default
//! and refinancing from censoring and record when each predictor was known.

use crate::{
    CompetingRisksFit, CompetingRisksSpec, EvaluateMigrationSpec, EvaluateSurvivalSpec, ExitCause,
    FacilityPathSpec, MigrationFit, MigrationOutcome, MigrationRow, MigrationSpec,
    PredictMigrationSpec, PredictSurvivalFit, PredictSurvivalSpec, RiskPopulation,
    SurvivalForecast, SurvivalHistory, SurvivalPoint, SurvivalQuarter, SurvivalSpec,
};
use finstack_quant_core::math::elementary;

fn append_curve_point(curve: &mut Vec<SurvivalPoint>, quarter: u32, hazards: Vec<f64>, stay: f64) {
    let previous = curve.last();
    let risk = previous.map_or(1., |p| p.survival);
    let incidence = hazards
        .iter()
        .enumerate()
        .map(|(i, h)| previous.map_or(0., |p| p.incidence[i]) + risk * h)
        .collect();
    curve.push(SurvivalPoint {
        quarter,
        hazards,
        incidence,
        survival: risk * stay,
    });
}

pub(crate) fn survival_example() -> SurvivalSpec {
    SurvivalSpec {
        population: RiskPopulation::Facility,
        causes: vec![ExitCause::Default, ExitCause::Refinancing],
        as_of: 2,
        histories: [
            (1, Some(ExitCause::Default)),
            (1, Some(ExitCause::Refinancing)),
            (1, None),
            (2, Some(ExitCause::Default)),
            (2, Some(ExitCause::Refinancing)),
            (2, None),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (end, exit))| SurvivalHistory {
            issuer: format!("issuer-{i}"),
            facility: Some("loan".into()),
            entry: 1,
            quarters: (1..=end)
                .map(|period| SurvivalQuarter {
                    period,
                    available: period,
                    known: period - 1,
                    x: vec![],
                    event: if period == end { exit } else { None },
                })
                .collect(),
        })
        .collect(),
    }
}

pub(crate) fn competing_risks_example() -> CompetingRisksSpec {
    CompetingRisksSpec {
        sample: survival_example(),
        names: vec![],
        duration: false,
        maturity_age: None,
        ridge: 0.,
    }
}

pub(crate) fn predict_survival_example() -> PredictSurvivalSpec {
    PredictSurvivalSpec {
        fit: CompetingRisksFit {
            population: RiskPopulation::Borrower,
            causes: vec![ExitCause::Default],
            as_of: 10,
            names: vec!["stress".into()],
            duration: false,
            maturity_age: None,
            ridge: 0.,
            coefficients: vec![vec![-elementary::log(9.0), elementary::log(9.0 / 4.0)]],
            counts: vec![17, 3],
            log_likelihood: -8.254854,
            iterations: 5,
        },
        scenario: "downside".into(),
        names: vec!["stress".into()],
        entry: 1,
        x: vec![vec![0.], vec![1.]],
    }
}

pub(crate) fn evaluate_survival_example() -> EvaluateSurvivalSpec {
    EvaluateSurvivalSpec {
        population: RiskPopulation::Facility,
        cause: ExitCause::Default,
        horizon: 2,
        as_of: 12,
        rows: [
            (1, Some(ExitCause::Default), 0.8),
            (1, Some(ExitCause::Prepayment), 0.4),
            (1, None, 0.5),
            (2, None, 0.2),
            (2, Some(ExitCause::Default), 0.3),
            (2, None, 0.1),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (observed, event, probability))| SurvivalForecast {
            issuer: format!("issuer-{i}"),
            facility: Some("loan".into()),
            origin: 10,
            trained_through: 9,
            probability,
            observed,
            event,
            available: 10 + observed as i32,
        })
        .collect(),
    }
}

pub(crate) fn facility_path_example() -> FacilityPathSpec {
    let mut borrower = PredictSurvivalFit {
        population: RiskPopulation::Borrower,
        causes: vec![ExitCause::Default],
        as_of: 10,
        scenario: "base".into(),
        curve: vec![],
    };
    let mut conditional = PredictSurvivalFit {
        population: RiskPopulation::Facility,
        causes: vec![ExitCause::Refinancing, ExitCause::Prepayment],
        as_of: 10,
        scenario: "base".into(),
        curve: vec![],
    };
    for (q, d) in [(1, 0.1), (2, 0.2), (3, 0.3)] {
        append_curve_point(&mut borrower.curve, q, vec![d], 1. - d);
        append_curve_point(&mut conditional.curve, q, vec![0.25, 0.15], 0.6);
    }
    FacilityPathSpec {
        issuer: "Juniper".into(),
        owner: "Juniper".into(),
        facility: "loan-1".into(),
        start: 10,
        entry: 2,
        maturity_age: 3,
        borrower,
        conditional,
    }
}

pub(crate) fn migration_example() -> MigrationSpec {
    MigrationSpec {
        grades: vec!["A".into(), "B".into()],
        names: vec![],
        as_of: 5,
        ridge: 0.,
        rows: [0, 0, 0, 1, 0, 1, 1, 1]
            .into_iter()
            .enumerate()
            .map(|(i, end)| MigrationRow {
                issuer: format!("Issuer{i}"),
                origin: 4,
                start: i / 4,
                x: vec![],
                end: Some(end),
                available: Some(5),
            })
            .collect(),
    }
}

pub(crate) fn predict_migration_example() -> PredictMigrationSpec {
    PredictMigrationSpec {
        fit: MigrationFit {
            grades: vec!["A".into(), "B".into()],
            names: vec![],
            as_of: 5,
            coefficients: vec![1.3489795003921634],
            cutpoints: vec![0.6744897501960817],
            training_rows: (0..8).collect(),
            defaults: 0,
            unavailable: 0,
            ridge: 0.,
            log_likelihood: -4.498681156950466,
            iterations: 6,
        },
        names: vec![],
        scenario: "base".into(),
        x: vec![vec![], vec![]],
        default_risk: PredictSurvivalFit {
            as_of: 5,
            scenario: "base".into(),
            population: RiskPopulation::Borrower,
            causes: vec![ExitCause::Default],
            curve: vec![
                SurvivalPoint {
                    quarter: 1,
                    hazards: vec![0.1],
                    incidence: vec![0.1],
                    survival: 0.9,
                },
                SurvivalPoint {
                    quarter: 2,
                    hazards: vec![0.2],
                    incidence: vec![0.28],
                    survival: 0.72,
                },
            ],
        },
    }
}

pub(crate) fn evaluate_migration_example() -> EvaluateMigrationSpec {
    EvaluateMigrationSpec {
        grades: vec!["A".into(), "B".into()],
        horizon: 1,
        as_of: 5,
        rows: [[0.6, 0.3, 0.1], [0.4, 0.5, 0.1], [0.2, 0.6, 0.2]]
            .into_iter()
            .enumerate()
            .map(|(i, row)| MigrationOutcome {
                issuer: if i == 2 { "Y" } else { "X" }.into(),
                origin: [3, 4, 4][i],
                start: 0,
                probabilities: row.to_vec(),
                end: Some(i),
                available: Some([4, 5, 5][i]),
            })
            .collect(),
    }
}
