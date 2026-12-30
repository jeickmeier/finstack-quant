//! Forecast evaluation, recalibration and signal study examples. The forecast sample
//! includes a first release before the evaluation date and a revision after it.

use crate::{
    CalibrationFeed, CalibrationVintage, EncompassingSpec, EvaluateSignalsSpec,
    EventEvaluationSpec, EventObservation, ForecastActual, ForecastBootstrap,
    ForecastEvaluationSpec, ForecastLoss, ForecastPoint, ForecastSchedule, ModelConfidenceSetSpec,
    RecalibrateSpec, ReleasePolicy, ReturnRelease, SignalExit, SignalExitKind, SignalRelease,
};
use finstack_quant_core::{Error, Result, dates::Date};

pub(crate) fn evaluation_example() -> ForecastEvaluationSpec {
    let schedule = ForecastSchedule {
        id: "review".into(),
        issuer: "issuer".into(),
        target: "revenue".into(),
        unit: "USD".into(),
        slot: "quarter_end".into(),
        scenario: "base".into(),
        cohort: "peers".into(),
        origin: 2,
        origin_end: 20,
        period: 3,
        period_end: 30,
        decision: 20,
        cutoff: 19,
    };
    let point = |model: &str, value| ForecastPoint {
        schedule_id: "review".into(),
        model: model.into(),
        issued: 19,
        value: Some(value),
        ..ForecastPoint::default()
    };
    let release = |id: &str, available, value| ForecastActual {
        id: id.into(),
        issuer: "issuer".into(),
        target: "revenue".into(),
        period: 3,
        available,
        value,
    };
    ForecastEvaluationSpec {
        as_of: 50,
        models: vec!["challenger".into(), "management".into(), "seasonal".into()],
        loss: ForecastLoss::Absolute,
        policy: ReleasePolicy::Latest,
        schedule: vec![schedule],
        bootstrap: None,
        forecasts: vec![
            point("management", 110.),
            point("seasonal", 96.),
            ForecastPoint {
                lower: Some(99.),
                upper: Some(103.),
                p10: Some(99.),
                p50: Some(101.),
                p90: Some(103.),
                ..point("challenger", 101.)
            },
        ],
        actuals: vec![release("first", 40, 100.), release("revision", 60, 999.)],
    }
}

pub(crate) fn event_example() -> Result<EventEvaluationSpec> {
    let day = |ordinal| {
        Date::from_ordinal_date(2025, ordinal)
            .map_err(|_| Error::Internal("invalid January example day".into()))
    };
    let decision = day(1)?;
    let maturity = day(31)?;
    let event = day(11)?;
    let trial = |entity: &str, probability, policy_flag, event_date| EventObservation {
        entity: entity.into(),
        decision,
        maturity,
        trained_through: None,
        segment: "trade".into(),
        vintage: "2025Q1".into(),
        grade: None,
        probability,
        policy_flag,
        event_date,
        override_flag: None,
        override_reason: None,
        outcome_available: None,
        censored: false,
    };
    Ok(EventEvaluationSpec {
        as_of: maturity,
        capacity: 1,
        outcome: "deterioration".into(),
        rows: vec![
            trial("A", 0.8, false, Some(event)),
            trial("B", 0.2, true, None),
        ],
    })
}

pub(crate) fn evaluate_signals_example() -> EvaluateSignalsSpec {
    let mut signals = Vec::new();
    let mut returns = Vec::new();
    for (entity, value, first, second) in [
        ("A", 1., -1., None),
        ("B", 1., -0.3, None),
        ("C", 2., 0.1, Some(-0.02)),
        ("D", 3., 0.03, Some(0.04)),
        ("Index", 0., 0.02, Some(0.01)),
        ("Cash", 0., 0.005, Some(0.005)),
    ] {
        if value > 0. {
            signals.push(SignalRelease {
                entity: entity.into(),
                period: 0,
                available: 0,
                member: true,
                values: vec![Some(value)],
            });
        }
        for (period, value) in [(1, Some(first)), (2, second)] {
            returns.push(ReturnRelease {
                entity: entity.into(),
                period,
                available: period,
                value,
            });
        }
    }
    let exits = [
        ("A", SignalExitKind::Default),
        ("B", SignalExitKind::Delisting),
    ]
    .into_iter()
    .map(|(entity, kind)| SignalExit {
        entity: entity.into(),
        period: 1,
        available: 1,
        kind,
    })
    .collect();
    EvaluateSignalsSpec {
        names: vec!["revision".into()],
        signals,
        returns,
        exits,
        benchmark: "Index".into(),
        cash: "Cash".into(),
        as_of: 2,
        signal: "revision".into(),
        horizons: vec![1, 2],
        delays: vec![0],
        quantiles: 2,
        level: 0.95,
    }
}

pub(crate) fn encompassing_example() -> EncompassingSpec {
    let mut data = ForecastEvaluationSpec {
        as_of: 1200,
        models: vec!["analyst".into(), "trend".into(), "flat".into()],
        loss: ForecastLoss::Absolute,
        policy: ReleasePolicy::First,
        bootstrap: None,
        schedule: Vec::new(),
        forecasts: Vec::new(),
        actuals: Vec::new(),
    };
    for period in 0..12 {
        data.actuals.push(ForecastActual {
            id: format!("a{period}"),
            issuer: "Juniper".into(),
            target: "FCF".into(),
            period,
            available: period * 90 + 20,
            value: 10.0 + f64::from(period),
        });
    }
    let errors = [
        [0., 1., 5.],
        [2., -1., 3.],
        [-1., 2., 6.],
        [0., -1., 4.],
        [1., 2., 7.],
        [-1., 0., 4.],
        [-2., 1., 6.],
        [1., 1., 5.],
        [-1., -1., 4.],
        [0., 2., 6.],
    ];
    for (i, row) in errors.into_iter().enumerate() {
        let origin = i as i32 + 1;
        let id = format!("review-{origin}");
        data.schedule.push(ForecastSchedule {
            id: id.clone(),
            issuer: "Juniper".into(),
            target: "FCF".into(),
            unit: "USD".into(),
            slot: "close".into(),
            scenario: "base".into(),
            cohort: "packaging".into(),
            origin,
            origin_end: origin * 90,
            period: origin + 1,
            period_end: (origin + 1) * 90,
            decision: origin * 90,
            cutoff: origin * 90 - 1,
        });
        for (model, error) in data.models.iter().zip(row) {
            data.forecasts.push(ForecastPoint {
                schedule_id: id.clone(),
                model: model.clone(),
                issued: origin * 90 - 1,
                value: Some(data.actuals[i + 2].value + error),
                steps: Some(2),
                base_period: Some(origin - 1),
                base_id: Some(format!("a{i}")),
                ..ForecastPoint::default()
            });
        }
    }
    EncompassingSpec { evaluation: data }
}

pub(crate) fn recalibrate_example() -> RecalibrateSpec {
    let mut archive = encompassing_example().evaluation;
    archive.as_of = 899;
    archive.models.truncate(1);
    archive.forecasts.retain(|p| p.model == "analyst");
    let vintages = archive
        .schedule
        .iter()
        .map(|s| CalibrationVintage {
            schedule_id: s.id.clone(),
            feeds: vec![CalibrationFeed {
                name: "orders".into(),
                months: [true, true, false],
                lag: 1,
            }],
        })
        .collect();
    RecalibrateSpec {
        archive,
        schedule_id: "review-10".into(),
        vintages,
        window: 8,
        min_errors: 6,
    }
}

pub(crate) fn model_confidence_set_example() -> ModelConfidenceSetSpec {
    let mut evaluation = encompassing_example().evaluation;
    evaluation.bootstrap = Some(ForecastBootstrap {
        seed: 43,
        replications: 199,
        block_length: 2,
    });
    ModelConfidenceSetSpec {
        evaluation,
        level: 0.95,
    }
}
